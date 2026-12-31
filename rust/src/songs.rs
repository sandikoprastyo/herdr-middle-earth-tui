//! The six built-in loops, synthesised at install time so no audio has to be shipped.
use std::f64::consts::PI;
use std::path::Path;

const RATE: u32 = 22050;

/// Harmonics give the colour; attack and release shape it into a harp, a flute or strings.
struct Voice {
    harmonics: &'static [f64],
    attack: f64,
    release: f64,
    decay: f64,
    vibrato: f64,
}

const HARP: Voice = Voice { harmonics: &[1.0, 0.4, 0.15], attack: 0.005, release: 0.6, decay: 2.2, vibrato: 0.0 };
const FLUTE: Voice = Voice { harmonics: &[1.0, 0.15], attack: 0.12, release: 0.5, decay: 0.0, vibrato: 0.12 };
const STRINGS: Voice = Voice { harmonics: &[1.0, 0.5, 0.3, 0.18, 0.1], attack: 0.4, release: 0.8, decay: 0.0, vibrato: 0.05 };
const BRASS: Voice = Voice { harmonics: &[1.0, 0.7, 0.5, 0.35, 0.2], attack: 0.05, release: 0.15, decay: 0.0, vibrato: 0.0 };

/// A mix buffer that wraps around, so a note ringing past the end is heard at the start:
/// seamless loops.
struct Canvas(Vec<f32>);

impl Canvas {
    fn add(&mut self, at: f64, length: f64, sample: impl Fn(f64) -> f64) {
        let start = (at * f64::from(RATE)).round() as usize;
        let size = self.0.len();
        for i in 0..(length * f64::from(RATE)).round() as usize {
            let slot = &mut self.0[(start + i) % size];
            *slot = (f64::from(*slot) + sample(i as f64 / f64::from(RATE))) as f32;
        }
    }

    /// `note` is a MIDI note number.
    fn tone(&mut self, at: f64, length: f64, note: u8, volume: f64, voice: &Voice) {
        let frequency = 440.0 * 2f64.powf((f64::from(note) - 69.0) / 12.0);
        self.add(at, length + voice.release, |t| {
            let fade = if t > length { 1.0 - (t - length) / voice.release } else { 1.0 };
            let envelope = (t / voice.attack).min(1.0) * fade * (-voice.decay * t).exp();
            let phase = 2.0 * PI * frequency * t + voice.vibrato * (2.0 * PI * 5.0 * t).sin();
            let sum: f64 = voice.harmonics.iter().enumerate().map(|(h, level)| level * ((h + 1) as f64 * phase).sin()).sum();
            sum * envelope * volume
        });
    }

    fn drum(&mut self, at: f64, volume: f64) {
        self.add(at, 0.5, |t| (2.0 * PI * (48.0 + 70.0 * (-30.0 * t).exp()) * t).sin() * (-9.0 * t).exp() * volume);
    }
}

/// Chords are MIDI notes; melodies are (note, beats), 0 being a rest.
struct Song {
    file: &'static str,
    bpm: f64,
    lead: Voice,
    lead_volume: f64,
    chords: [&'static [u8]; 8],
    melody: &'static [(u8, f64)],
    /// What accompanies one bar: the chord, when the bar starts and the length of a beat.
    part: fn(&mut Canvas, &[u8], f64, f64),
}

const SONGS: [Song; 6] = [
    // A harp walking through D major under a flute.
    Song {
        file: "santai.wav",
        bpm: 72.0,
        lead: FLUTE,
        lead_volume: 0.16,
        chords: [&[50, 57, 62, 66], &[55, 59, 62, 67], &[47, 54, 59, 62], &[45, 52, 57, 61], &[50, 57, 62, 66], &[55, 59, 62, 67], &[45, 52, 57, 61], &[50, 57, 62, 66]],
        melody: &[(78, 2.0), (76, 1.0), (74, 1.0), (71, 3.0), (74, 1.0), (74, 2.0), (78, 2.0), (76, 4.0), (81, 2.0), (78, 2.0), (79, 3.0), (78, 1.0), (76, 2.0), (73, 2.0), (74, 4.0)],
        part: |score, chord, at, beat| {
            for (i, n) in [0, 1, 2, 3, 2, 3, 1, 2].into_iter().enumerate() {
                score.tone(at + (i as f64 * beat) / 2.0, beat / 2.0, chord[n] + 12, 0.11, &HARP);
            }
            score.tone(at, beat * 4.0, chord[0], 0.07, &STRINGS);
        },
    },
    // War drums, a driving string figure and a horn call in D minor.
    Song {
        file: "epik.wav",
        bpm: 108.0,
        lead: BRASS,
        lead_volume: 0.11,
        chords: [&[38, 50, 57, 62, 65], &[34, 46, 53, 58, 62], &[41, 53, 57, 60, 65], &[36, 48, 55, 60, 64], &[38, 50, 57, 62, 65], &[43, 55, 58, 62, 67], &[34, 46, 53, 58, 62], &[45, 57, 61, 64, 69]],
        melody: &[(62, 1.5), (69, 0.5), (69, 2.0), (70, 1.5), (69, 0.5), (65, 2.0), (72, 2.0), (69, 1.0), (72, 1.0), (76, 3.0), (72, 1.0), (74, 1.5), (69, 0.5), (74, 2.0), (79, 2.0), (77, 1.0), (74, 1.0), (77, 3.0), (74, 1.0), (73, 4.0)],
        part: |score, chord, at, beat| {
            for i in 0..8 {
                let off = i % 2 == 1;
                score.tone(at + (f64::from(i) * beat) / 2.0, beat * 0.3, chord[if off { 2 } else { 1 }], if off { 0.05 } else { 0.09 }, &BRASS);
            }
            for &note in &chord[2..] {
                score.tone(at, beat * 4.0, note, 0.045, &STRINGS);
            }
            score.tone(at, beat * 4.0, chord[0], 0.1, &STRINGS);
            for (when, volume) in [(0.0, 0.5), (1.5, 0.25), (2.0, 0.4), (3.0, 0.25), (3.5, 0.3)] {
                score.drum(at + when * beat, volume);
            }
        },
    },
    // Slow strings and a single voice in A minor.
    Song {
        file: "sedih.wav",
        bpm: 56.0,
        lead: FLUTE,
        lead_volume: 0.17,
        chords: [&[45, 57, 60, 64], &[41, 53, 57, 60], &[36, 52, 55, 60], &[43, 55, 59, 62], &[45, 57, 60, 64], &[38, 50, 53, 57], &[40, 52, 56, 59], &[45, 57, 60, 64]],
        melody: &[(76, 3.0), (74, 1.0), (72, 3.0), (69, 1.0), (67, 2.0), (72, 2.0), (71, 4.0), (72, 2.0), (76, 2.0), (77, 3.0), (74, 1.0), (71, 2.0), (68, 2.0), (69, 4.0)],
        part: |score, chord, at, beat| {
            for &note in chord {
                score.tone(at, beat * 4.0, note, 0.055, &STRINGS);
            }
            for (i, n) in [1, 2, 3, 2].into_iter().enumerate() {
                score.tone(at + i as f64 * beat, beat, chord[n] + 12, 0.05, &HARP);
            }
        },
    },
    // A skipping fiddle tune in G for a village green.
    Song {
        file: "desa.wav",
        bpm: 112.0,
        lead: FLUTE,
        lead_volume: 0.15,
        chords: [&[43, 55, 59, 62], &[48, 55, 60, 64], &[43, 55, 59, 62], &[50, 57, 62, 66], &[43, 55, 59, 62], &[48, 55, 60, 64], &[50, 57, 62, 66], &[43, 55, 59, 62]],
        melody: &[(79, 1.0), (83, 0.5), (81, 0.5), (79, 1.0), (74, 1.0), (76, 1.0), (79, 1.0), (84, 2.0), (83, 1.0), (79, 0.5), (81, 0.5), (83, 2.0), (81, 1.5), (78, 0.5), (74, 2.0), (79, 1.0), (74, 1.0), (71, 1.0), (74, 1.0), (76, 1.5), (79, 0.5), (76, 2.0), (78, 1.0), (81, 1.0), (84, 1.0), (78, 1.0), (79, 4.0)],
        part: |score, chord, at, beat| {
            for i in 0..4 {
                let start = f64::from(i);
                score.tone(at + start * beat, beat * 0.5, chord[0] + if i % 2 == 1 { 7 } else { 0 }, 0.1, &HARP);
                for &note in &chord[1..] {
                    score.tone(at + (start + 0.5) * beat, beat * 0.3, note, 0.045, &HARP);
                }
            }
        },
    },
    // Galloping strings and drums in E minor.
    Song {
        file: "pacuan.wav",
        bpm: 132.0,
        lead: BRASS,
        lead_volume: 0.11,
        chords: [&[40, 52, 55, 59], &[36, 48, 52, 55], &[43, 55, 59, 62], &[38, 50, 54, 57], &[40, 52, 55, 59], &[45, 57, 60, 64], &[36, 48, 52, 55], &[47, 54, 59, 63]],
        melody: &[(64, 1.0), (71, 3.0), (72, 2.0), (67, 2.0), (74, 1.5), (71, 0.5), (67, 2.0), (69, 3.0), (66, 1.0), (71, 1.0), (76, 3.0), (72, 2.0), (69, 2.0), (76, 1.5), (72, 0.5), (67, 2.0), (75, 4.0)],
        part: |score, chord, at, beat| {
            for i in 0..4 {
                for (when, volume) in [(0.0, 0.09), (0.5, 0.05), (0.75, 0.06)] {
                    score.tone(at + (f64::from(i) + when) * beat, beat * 0.18, chord[1], volume, &BRASS);
                }
                score.drum(at + f64::from(i) * beat, if i % 2 == 1 { 0.25 } else { 0.45 });
            }
            for &note in chord {
                score.tone(at, beat * 4.0, note, 0.04, &STRINGS);
            }
        },
    },
    // A low drone, far-off drums and a lonely line underground.
    Song {
        file: "tambang.wav",
        bpm: 60.0,
        lead: STRINGS,
        lead_volume: 0.09,
        chords: [&[36, 43, 48], &[37, 44, 49], &[36, 43, 48], &[34, 41, 46], &[36, 43, 48], &[32, 39, 44], &[34, 41, 46], &[36, 43, 48]],
        melody: &[(0, 4.0), (61, 2.0), (60, 2.0), (63, 4.0), (58, 4.0), (0, 2.0), (67, 2.0), (68, 3.0), (63, 1.0), (65, 2.0), (61, 2.0), (60, 4.0)],
        part: |score, chord, at, beat| {
            for &note in chord {
                score.tone(at, beat * 4.0, note, 0.09, &STRINGS);
            }
            score.drum(at, 0.35);
            score.drum(at + beat * 0.75, 0.2);
        },
    },
];

fn compose(song: &Song) -> Vec<f32> {
    let beat = 60.0 / song.bpm;
    let mut score = Canvas(vec![0.0; (song.chords.len() as f64 * 4.0 * beat * f64::from(RATE)).round() as usize]);
    for (bar, chord) in song.chords.iter().enumerate() {
        (song.part)(&mut score, chord, bar as f64 * 4.0 * beat, beat);
    }
    let mut at = 0.0;
    for &(note, beats) in song.melody {
        if note > 0 {
            score.tone(at, beats * beat * 0.95, note, song.lead_volume, &song.lead);
        }
        at += beats * beat;
    }
    score.0
}

/// Mono 16-bit WAV, scaled so the loudest moment sits just under clipping.
pub fn wav(samples: &[f32], loudest: f64) -> Vec<u8> {
    let peak = samples.iter().fold(0f64, |peak, s| peak.max(f64::from(s.abs())));
    let data = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(44 + data as usize);
    file.extend(b"RIFF");
    file.extend((36 + data).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(2u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend(data.to_le_bytes());
    for &s in samples {
        file.extend(((f64::from(s) / peak * loudest + 0.5).floor() as i16).to_le_bytes());
    }
    file
}

/// Writes the songs that are not there yet: one already on disk may be playing.
pub fn build(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::thread::scope(|s| {
        let jobs: Vec<_> = SONGS
            .iter()
            .filter(|song| !dir.join(song.file).exists())
            .map(|song| {
                let file = dir.join(song.file);
                s.spawn(move || crate::data::write_atomic(&file, wav(&compose(song), 29000.0)).map_err(|e| format!("{}: {e}", file.display())))
            })
            .collect();
        jobs.into_iter().try_for_each(|job| job.join().map_err(|_| "song".to_string())?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_song_of_the_list_is_made() {
        let list: serde_json::Value = serde_json::from_str(include_str!("../data/songs.json")).unwrap();
        let listed: Vec<&str> = list["builtIn"].as_array().unwrap().iter().filter_map(|s| s["file"].as_str()).collect();
        let mut made: Vec<&str> = SONGS.iter().map(|s| s.file).collect();
        made.sort();
        let mut wanted = listed.clone();
        wanted.sort();
        assert_eq!(made, wanted);
    }

    #[test]
    fn writes_a_wav_once() {
        let dir = std::env::temp_dir().join(format!("hme-songs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for song in &SONGS[1..] {
            std::fs::write(dir.join(song.file), "kept").unwrap();
        }
        build(&dir).unwrap();
        let file = std::fs::read(dir.join(SONGS[0].file)).unwrap();
        assert!(file.starts_with(b"RIFF") && &file[8..12] == b"WAVE" && file.len() > 1_000_000);
        assert_eq!(std::fs::read(dir.join(SONGS[1].file)).unwrap(), b"kept");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
