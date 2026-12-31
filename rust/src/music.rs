//! Background music: one hidden player (player.ps1) follows music.json, so every menu shares
//! the same music.
use crate::{data, proc, text};
use serde_json::{Value, json};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;

pub const TYPES: [&str; 4] = ["mp3", "wav", "m4a", "wma"];
const PLAYER: &str = include_str!("../data/player.ps1");

/// Names of the built-in songs and the film songs' links.
static SONGS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../data/songs.json")).expect("songs.json"));

fn pairs(key: &str) -> Vec<(&'static str, &'static str)> {
    let text = |v: &'static Value| v.as_str().unwrap_or("");
    SONGS[key].as_array().expect("song list").iter().map(|p| (text(&p[0]), text(&p[1]))).collect()
}

/// (title, YouTube id) of the film songs, opened in the browser only.
pub fn film() -> Vec<(&'static str, &'static str)> {
    pairs("film")
}

pub fn dir() -> PathBuf {
    data::dir().join("music")
}

fn state_file() -> PathBuf {
    data::dir().join("music.json")
}

pub struct State {
    pub on: bool,
    pub track: String,
    pub volume: i64,
}

fn stored() -> Value {
    stored_in(&state_file())
}

fn stored_in(file: &Path) -> Value {
    let mut state = json!({ "on": true, "track": "santai.wav", "volume": 40 });
    match data::read_json(file) {
        Some(Value::Object(saved)) => state.as_object_mut().expect("object").extend(saved),
        // A file that can't be read may have said "off": no music until it is fixed.
        _ if file.exists() => state["on"] = json!(false),
        _ => {}
    }
    state
}

pub fn state() -> State {
    let s = stored();
    State {
        on: s["on"].as_bool().unwrap_or(false),
        track: s["track"].as_str().unwrap_or("").into(),
        volume: s["volume"].as_f64().unwrap_or(40.0) as i64,
    }
}

/// Starting twice is harmless: the player holds a lock and the second one exits.
pub fn start() -> Result<(), String> {
    if !state().on {
        return Ok(());
    }
    let data = data::dir();
    let _ = std::fs::create_dir_all(&data);
    // The player reads this file; before the first choice it does not exist yet.
    if !state_file().exists() {
        let _ = std::fs::write(state_file(), stored().to_string());
    }
    let player = data.join("player.ps1");
    if std::fs::read_to_string(&player).ok().as_deref() != Some(PLAYER) {
        let _ = std::fs::write(&player, PLAYER);
    }
    // A short-lived PowerShell starts the player, which then outlives this process.
    let args = format!("-NoProfile -STA -ExecutionPolicy Bypass -File \"{}\" -Data \"{}\"", player.display(), data.display());
    let script = format!("Start-Process {} -WindowStyle Hidden -ArgumentList {}", proc::quote(&proc::program("powershell").to_string_lossy()), proc::quote(&args));
    let child = crate::proc::command("powershell")
        .args(["-NoProfile", "-Command", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(proc::CREATE_NO_WINDOW)
        .spawn();
    match child {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(error) => return Err(format!("powershell: {error}")),
    }
    Ok(())
}

/// Changes the given fields of music.json.
pub fn set(patch: Value) -> Result<(), String> {
    let _ = std::fs::create_dir_all(data::dir());
    set_in(&state_file(), patch)?;
    start()
}

fn set_in(file: &Path, patch: Value) -> Result<(), String> {
    // Writing over a file that does not parse would drop the chosen song.
    if file.exists() && !data::read_json(file).is_some_and(|v| v.is_object()) {
        return Err(t!("setting.brokenConfig", file = file.display()));
    }
    let mut state = stored_in(file);
    if let (Some(state), Value::Object(patch)) = (state.as_object_mut(), patch) {
        state.extend(patch);
    }
    data::write_atomic(file, state.to_string()).map_err(|e| format!("music.json: {e}"))
}

fn is_song(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| TYPES.contains(&e.to_lowercase().as_str()))
}

/// (file, name in the chosen language) of the songs made at install time.
fn built_in() -> Vec<(&'static str, &'static str)> {
    let language = ["en", "id"][text::language()];
    let field = |v: &'static Value| v.as_str().unwrap_or("");
    SONGS["builtIn"].as_array().expect("song list").iter().map(|s| (field(&s["file"]), field(&s[language]))).collect()
}

/// (file, shown name): built-in songs first, then whatever was added.
pub fn tracks() -> Vec<(String, String)> {
    let built_in = built_in();
    let mut files: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| is_song(Path::new(f)))
        .collect();
    let rank = |file: &String| built_in.iter().position(|(f, _)| f == file).unwrap_or(99);
    files.sort_by_key(|f| (rank(f), f.to_lowercase()));
    files
        .into_iter()
        .map(|file| {
            let name = built_in.iter().find(|(f, _)| *f == file).map(|(_, n)| n.to_string());
            let name = name.unwrap_or_else(|| Path::new(&file).file_stem().unwrap_or_default().to_string_lossy().into_owned());
            (file, name)
        })
        .collect()
}

pub fn add(source: &str) -> Result<String, String> {
    let source = Path::new(source);
    if !is_song(source) {
        return Err(t!("music.formats", types = TYPES.join(", ")));
    }
    let file = source.file_name().ok_or(t!("music.noName"))?.to_string_lossy().into_owned();
    std::fs::create_dir_all(dir()).and_then(|()| std::fs::copy(source, dir().join(&file))).map_err(|e| e.to_string())?;
    Ok(file)
}

/// The Windows file dialog; empty when cancelled.
pub fn pick_song() -> Result<String, String> {
    let filter = TYPES.map(|t| format!("*.{t}")).join(";");
    proc::pick(t!("music.dialog"), &format!("Audio|{filter}"), false)
}

pub fn open_folder() -> Result<(), String> {
    // Explorer opens Documents instead of a folder that is not there.
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    proc::launch("explorer.exe", &[&dir().to_string_lossy()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_music_file_is_left_alone() {
        let file = std::env::temp_dir().join(format!("hme-music-{}.json", std::process::id()));
        let mine = r#"{ "on": false, "track": "mine.mp3", }"#;
        std::fs::write(&file, mine).unwrap();
        assert!(set_in(&file, json!({ "volume": 50 })).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        assert_eq!(stored_in(&file)["on"], false);
        std::fs::remove_file(file).unwrap();
    }
}
