//! The buddy's voice. Its lines are our own, spoken once by the Windows speech engine and then
//! bent into a creature's: pitched, roughened, with hisses and throat gulps around them. Without
//! a speech voice the hisses and gulps are all there is. Nothing is recorded or sampled.
use crate::{data, proc, songs};
use std::collections::hash_map::RandomState;
use std::f64::consts::PI;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;

const RATE: u32 = 22050;
/// The loudest sample of every sound, about 5 dB under full scale.
const PEAK: f64 = 18000.0;
/// Changes with the lines or their treatment, so old files are not played again.
const FOLDER: &str = "voice-3";

#[derive(Clone, Copy, PartialEq)]
pub enum Cue {
    Click,
    Grab,
    Land,
    Idle,
}

struct Line {
    mode: usize,
    cue: Cue,
    /// Spelled the way the speech engine says it best.
    words: &'static str,
    /// Seconds of "sss" before and after the words.
    hiss: (f64, f64),
    /// Throat gulps before the words.
    gulps: usize,
}

const fn line(mode: usize, cue: Cue, words: &'static str, hiss: (f64, f64), gulps: usize) -> Line {
    Line { mode, cue, words, hiss, gulps }
}

/// 0 is Sméagol, 1 is Gollum.
const LINES: [Line; 16] = [
    line(0, Cue::Click, "Yes, lord?", (0.0, 0.25), 0),
    line(0, Cue::Click, "Nice lord! We listens.", (0.0, 0.0), 0),
    line(0, Cue::Grab, "Oh! Careful, that's production!", (0.0, 0.0), 0),
    line(0, Cue::Grab, "Are we deploying, lord?", (0.0, 0.0), 0),
    line(0, Cue::Land, "Saved. We remembered to save.", (0.3, 0.0), 0),
    line(0, Cue::Land, "Thank you for the approve, nice lord.", (0.0, 0.0), 0),
    line(0, Cue::Idle, "My nice little features. Not bugs.", (0.0, 0.45), 0),
    line(0, Cue::Idle, "We waits for the build. We is good.", (0.35, 0.0), 0),
    line(1, Cue::Click, "Commit! Commit!", (0.0, 0.3), 1),
    line(1, Cue::Click, "Another ticket, is it?", (0.35, 0.0), 0),
    line(1, Cue::Grab, "Let go of our branch!", (0.3, 0.0), 0),
    line(1, Cue::Grab, "Nasty force push! No!", (0.0, 0.3), 0),
    line(1, Cue::Land, "Rollback! It hurts us.", (0.0, 0.0), 1),
    line(1, Cue::Land, "Flaky. Very flaky tests.", (0.0, 0.4), 0),
    line(1, Cue::Idle, "My pull request... yesss.", (0.0, 0.0), 2),
    line(1, Cue::Idle, "We hates Friday deploys.", (0.45, 0.35), 0),
];

fn file(dir: &Path, index: usize) -> PathBuf {
    let line = &LINES[index];
    let cue = match line.cue {
        Cue::Click => "click",
        Cue::Grab => "grab",
        Cue::Land => "land",
        Cue::Idle => "idle",
    };
    // The lines of a pair sit next to each other.
    dir.join(format!("{}-{cue}-{}.wav", ["smeagol", "gollum"][line.mode], index % 2 + 1))
}

pub fn dir() -> PathBuf {
    data::dir().join(FOLDER)
}

/// A number that differs from call to call.
pub fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(sound: *const u16, module: *const u8, flags: u32) -> i32;
}

/// From a file, and no default beep when it can't be played.
const SND_FILE: u32 = 0x0002_0000 | 0x0002;
const SND_ASYNC: u32 = 0x0001;

fn play_file(path: &Path, flags: u32) -> bool {
    let name: Vec<u16> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    unsafe { PlaySoundW(name.as_ptr(), std::ptr::null(), SND_FILE | flags) != 0 }
}

/// Says one of the lines for `cue`, and returns at once. A sound still playing is cut off.
pub fn play(mode: usize, cue: Cue) {
    let lines: Vec<usize> = (0..LINES.len()).filter(|i| LINES[*i].mode == mode && LINES[*i].cue == cue).collect();
    play_file(&file(&dir(), lines[random() as usize % lines.len()]), SND_ASYNC);
}

/// Makes the sounds unless they are there, off the caller's thread.
pub fn prepare() {
    std::thread::spawn(|| {
        if !dir().join("spoken").exists() {
            // Without speech the hisses and gulps stay, and the next start tries again.
            let _ = build(&dir());
        }
    });
}

/// Writes every sound into `dir`: first without words, so there is something to play at once,
/// then with them.
fn build(dir: &Path) -> Result<(), String> {
    let at = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(at)?;
    for (i, entry) in LINES.iter().enumerate() {
        let path = file(dir, i);
        if !path.exists() {
            data::write_atomic(&path, songs::wav(&shape(entry, &[]), PEAK)).map_err(at)?;
        }
    }
    let raw = dir.join(format!("raw-{}", std::process::id()));
    std::fs::create_dir_all(&raw).map_err(at)?;
    let done = speak(&raw).and_then(|()| {
        for (i, entry) in LINES.iter().enumerate() {
            let spoken = samples(&std::fs::read(raw.join(format!("{i}.wav"))).map_err(at)?);
            if spoken.is_empty() {
                return Err(format!("speech: nothing for {:?}", entry.words));
            }
            data::write_atomic(&file(dir, i), songs::wav(&shape(entry, &spoken), PEAK)).map_err(at)?;
        }
        std::fs::write(dir.join("spoken"), "").map_err(at)
    });
    let _ = std::fs::remove_dir_all(raw);
    done
}

/// Has the Windows speech engine say each line into `dir`/<number>.wav.
fn speak(dir: &Path) -> Result<(), String> {
    let script = "$ErrorActionPreference = 'Stop'
        Add-Type -AssemblyName System.Speech
        $voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
        try { $voice.SelectVoiceByHints('Male', 'Adult', 0, [Globalization.CultureInfo]'en-US') } catch {}
        $format = New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(22050, 'Sixteen', 'Mono')
        $i = 0
        foreach ($line in $env:HME_LINES -split \"`n\") {
            $rate, $words = $line -split '\\|', 2
            $voice.Rate = [int]$rate
            $voice.SetOutputToWaveFile((Join-Path $env:HME_DIR \"$i.wav\"), $format)
            $voice.Speak($words)
            $i++
        }
        $voice.Dispose()";
    // Sméagol is sped up by the pitching, so he is spoken slower; Gollum the other way round.
    let lines: Vec<String> = LINES.iter().map(|l| format!("{}|{}", [-3, 1][l.mode], l.words)).collect();
    let mut shell = proc::command("powershell");
    shell.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("HME_LINES", lines.join("\n")).env("HME_DIR", dir);
    let out = proc::output(&mut shell, b"", Duration::from_secs(60)).map_err(|e| format!("speech: {e}"))?;
    if out.ok { Ok(()) } else { Err(format!("speech: {}", out.stderr.trim())) }
}

/// The samples of a 16-bit mono WAV, from -1 to 1.
fn samples(wav: &[u8]) -> Vec<f32> {
    let mut at = 12;
    while let Some(header) = wav.get(at..at + 8) {
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let body = &wav[at + 8..wav.len().min(at + 8 + size)];
        if &header[..4] == b"data" {
            return body.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect();
        }
        at += 8 + size + size % 2;
    }
    Vec::new()
}

fn seconds(length: f64) -> usize {
    (length * f64::from(RATE)) as usize
}

/// White noise from -1 to 1, the same on every run.
fn noise() -> impl FnMut() -> f64 {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 40) as f64 / f64::from(1u32 << 23) - 1.0
    }
}

/// A "sss": noise with its low end taken out, swelling and fading.
fn hiss(out: &mut Vec<f32>, length: f64) {
    let (mut noise, mut before) = (noise(), 0.0);
    let count = seconds(length);
    for i in 0..count {
        let now = noise();
        let swell = (PI * i as f64 / count as f64).sin();
        out.push(((now - before) * 0.16 * swell) as f32);
        before = now;
    }
}

/// A wet "gl-lm" in the throat: a low buzz that drops in pitch and closes.
fn gulp(out: &mut Vec<f32>) {
    let length = 0.2;
    let mut phase = 0.0;
    for i in 0..seconds(length) {
        let t = i as f64 / f64::from(RATE);
        phase += 2.0 * PI * (190.0 - 120.0 * t / length) / f64::from(RATE);
        let buzz: f64 = (1..=8).map(|h| (f64::from(h) * phase).sin() / f64::from(h)).sum();
        let flutter = 0.55 + 0.45 * (2.0 * PI * 31.0 * t).cos();
        out.push((buzz * flutter * (PI * t / length).sin() * 0.5) as f32);
    }
    out.extend(std::iter::repeat_n(0.0, seconds(0.04)));
}

/// The speech made into the creature's: cut to the words, pitched, given a croak and breath.
fn creature(mode: usize, spoken: &[f32], out: &mut Vec<f32>) {
    let loudest = spoken.iter().fold(0f32, |m, s| m.max(s.abs()));
    let heard = |s: &f32| s.abs() > loudest * 0.02;
    let (Some(first), Some(last)) = (spoken.iter().position(heard), spoken.iter().rposition(heard)) else { return };
    let words = &spoken[first..=last];
    // How much higher, the croak's speed and depth, and how much breath.
    let (pitch, croak, depth, breath) = [(1.38, 26.0, 0.22, 0.35), (0.86, 55.0, 0.65, 0.8)][mode];
    let mut noise = noise();
    let (mut level, mut wobble) = (0.0f64, 0.0f64);
    for i in 0..(words.len() as f64 / pitch) as usize {
        let at = i as f64 * pitch;
        let (whole, part) = (at as usize, at.fract());
        let next = words.get(whole + 1).copied().unwrap_or(0.0);
        let sample = f64::from(words[whole]) * (1.0 - part) + f64::from(next) * part;
        // How loud the voice is just now, which the breath follows.
        level += (sample.abs() - level) * 0.005;
        // The croak's speed wanders, so it does not hum.
        wobble += 2.0 * PI * croak * (1.0 + 0.4 * noise()) / f64::from(RATE);
        let rough = 1.0 - depth * (0.5 + 0.5 * wobble.sin());
        out.push((sample * rough + noise() * level * breath) as f32);
    }
}

/// One line as it is played; `spoken` is empty without speech.
fn shape(line: &Line, spoken: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    let (mut before, after) = line.hiss;
    let mut gulps = line.gulps;
    // Without words the noises carry it alone.
    if spoken.is_empty() {
        if line.mode == 0 {
            before = before.max(0.3);
        } else {
            gulps = gulps.max(1);
        }
    }
    (0..gulps).for_each(|_| gulp(&mut out));
    hiss(&mut out, before);
    creature(line.mode, spoken, &mut out);
    hiss(&mut out, after);
    out
}

/// `hme-tui pet --voices`: makes every sound afresh, then plays them one by one.
pub fn audition(dir: &Path) -> Result<(), String> {
    let spoken = build(dir);
    if let Err(error) = &spoken {
        println!("{error}");
    }
    for (i, entry) in LINES.iter().enumerate() {
        let path = file(dir, i);
        let sound = samples(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?);
        let peak = sound.iter().fold(0f32, |m, s| m.max(s.abs()));
        let played = play_file(&path, 0);
        println!("{}  {:.2} s  peak {:.1} dBFS  PlaySound {played}  {:?}", path.display(), sound.len() as f64 / f64::from(RATE), 20.0 * peak.log10(), entry.words);
    }
    spoken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cue_of_both_has_its_own_two_files() {
        let mut names = std::collections::HashSet::new();
        for mode in 0..2 {
            for cue in [Cue::Click, Cue::Grab, Cue::Land, Cue::Idle] {
                let of: Vec<usize> = (0..LINES.len()).filter(|i| LINES[*i].mode == mode && LINES[*i].cue == cue).collect();
                assert_eq!(of.len(), 2);
                names.extend(of.into_iter().map(|i| file(Path::new(""), i)));
            }
        }
        assert_eq!(names.len(), LINES.len());
    }

    #[test]
    fn every_line_is_loud_enough_with_or_without_speech() {
        let tone: Vec<f32> = (0..RATE).map(|i| (f64::from(i) * 0.05).sin() as f32 * 0.5).collect();
        for line in &LINES {
            for spoken in [&[][..], &tone] {
                let sound = samples(&songs::wav(&shape(line, spoken), PEAK));
                let peak = sound.iter().fold(0f32, |m, s| m.max(s.abs()));
                assert!(sound.len() > seconds(0.15) && peak > 0.5 && peak < 0.6, "{}: {peak}", line.words);
            }
        }
    }
}
