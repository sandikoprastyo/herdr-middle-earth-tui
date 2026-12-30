//! Inbox notes and Gandalf, the same files as src/gandalf.ts. A note is one markdown file of
//! "## Lu" / "## Gandalf" turns. Gandalf runs through omp with every tool off.
use crate::{data, proc, time};
use regex_lite::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;

pub const TYPES: [&str; 14] = ["pdf", "docx", "xlsx", "pptx", "png", "jpg", "jpeg", "gif", "webp", "txt", "md", "csv", "json", "log"];
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The same file the TS version imports.
pub static PROMPTS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../src/prompts.json")).expect("prompts.json"));

static TURN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^## (Lu|Gandalf)\b.*$").expect("pattern"));

pub fn dir() -> PathBuf {
    data::dir().join("inbox")
}

fn files_dir() -> PathBuf {
    data::dir().join("files")
}

fn beside(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_os_string();
    name.push(suffix);
    name.into()
}

fn base(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub struct Turn {
    pub who: String,
    pub text: String,
}

pub struct Note {
    pub file: PathBuf,
    pub title: String,
    pub attachments: Vec<PathBuf>,
    pub turns: Vec<Turn>,
    pub answers: u64,
    pub pending: bool,
    pub error: Option<String>,
    pub unread: bool,
}

fn read_marks() -> Value {
    data::read_json(&dir().join(".read.json")).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

pub fn parse(file: &Path) -> Result<Note, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?.replace("\r\n", "\n");
    let heads: Vec<_> = TURN.captures_iter(&text).map(|m| (m.get(0).expect("match"), m[1].to_string())).collect();
    let turns: Vec<Turn> = heads
        .iter()
        .enumerate()
        .map(|(i, (head, who))| {
            let end = heads.get(i + 1).map_or(text.len(), |(next, _)| next.start());
            Turn { who: who.clone(), text: text[head.end()..end].trim().to_string() }
        })
        .collect();
    let answers = turns.iter().filter(|t| t.who == "Gandalf").count() as u64;
    // Only my own turns attach files, and only the copies kept in files/.
    let attachment = Regex::new(r"(?m)^File: (.+)$").expect("pattern");
    let inside = format!("{}\\", files_dir().display());
    let attachments: Vec<PathBuf> = turns
        .iter()
        .filter(|t| t.who == "Lu")
        .flat_map(|t| attachment.captures_iter(&t.text).filter_map(|m| std::path::absolute(m[1].trim()).ok()))
        .filter(|p| p.to_string_lossy().starts_with(&inside) && p.exists())
        .collect();
    // A lock older than the timeout belongs to a run that died.
    let pending = std::fs::metadata(beside(file, ".lock"))
        .and_then(|m| m.modified())
        .is_ok_and(|at| at.elapsed().map_or(true, |age| age < TIMEOUT + Duration::from_secs(30)));
    let title = match attachments.first() {
        Some(first) => {
            let name = base(first);
            let digits = name.len() - name.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits > 0 && name[digits..].starts_with('-') { name[digits + 1..].to_string() } else { name }
        }
        None => turns.first().and_then(|t| t.text.split('\n').next()).filter(|l| !l.is_empty()).unwrap_or("(note kosong)").to_string(),
    };
    Ok(Note {
        title,
        attachments,
        answers,
        pending,
        error: std::fs::read_to_string(beside(file, ".err")).ok(),
        unread: answers > read_marks()[base(file)].as_u64().unwrap_or(0),
        turns,
        file: file.to_path_buf(),
    })
}

pub fn list() -> Vec<Note> {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort_by(|a, b| b.cmp(a));
    names.iter().filter_map(|n| parse(&dir().join(n)).ok()).collect()
}

pub fn mark_read(note: &Note) {
    let mut read = read_marks();
    read[base(&note.file)] = json!(note.answers);
    let _ = std::fs::write(dir().join(".read.json"), read.to_string());
}

pub fn append(file: &Path, who: &str, text: &str) -> Result<(), String> {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file)
        .and_then(|mut f| f.write_all(format!("\n## {who} — {}\n{text}\n", time::stamp()).as_bytes()))
        .map_err(|e| e.to_string())
}

pub fn create(text: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let file = dir().join(format!("{}.md", time::file_stamp(time::now_ms())));
    std::fs::write(&file, "").map_err(|e| e.to_string())?;
    append(&file, "Lu", text)?;
    Ok(file)
}

/// Copies a file next to the notes and opens a note about it.
pub fn add_file(source: &str) -> Result<PathBuf, String> {
    let from = source.trim();
    let from = from.strip_prefix(['"', '\'']).unwrap_or(from);
    let from = Path::new(from.strip_suffix(['"', '\'']).unwrap_or(from));
    let kind = from.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !TYPES.contains(&kind.as_str()) {
        let kind = if kind.is_empty() { "tanpa ekstensi".into() } else { kind };
        return Err(format!("Jenis file belum didukung: {kind}. Bisa: {}", TYPES.join(", ")));
    }
    let info = std::fs::metadata(from).map_err(|e| e.to_string())?;
    if !info.is_file() {
        return Err("Itu bukan file.".into());
    }
    if info.len() > MAX_BYTES {
        return Err("File lebih dari 20 MB.".into());
    }
    std::fs::create_dir_all(files_dir()).map_err(|e| e.to_string())?;
    let to = files_dir().join(format!("{}-{}", time::now_ms(), base(from)));
    std::fs::copy(from, &to).map_err(|e| e.to_string())?;
    create(&format!("File: {}", to.display()))
}

/// Removed and overwritten notes land here instead of being deleted.
fn trash(file: &Path, copy: bool) -> Result<(), String> {
    let trash = dir().join(".trash");
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let to = trash.join(format!("{}-{}", time::now_ms(), base(file)));
    let done = if copy { std::fs::copy(file, to).map(drop) } else { std::fs::rename(file, to) };
    done.map_err(|e| e.to_string())
}

pub fn remove(note: &Note) -> Result<(), String> {
    for attachment in &note.attachments {
        trash(attachment, false)?;
    }
    trash(&note.file, false)?;
    let _ = std::fs::remove_file(beside(&note.file, ".err"));
    Ok(())
}

/// Replaces my last turn; the replies after it answered the old text, so they go.
pub fn rewrite(file: &Path, text: &str) -> Result<(), String> {
    trash(file, true)?;
    let all = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let last = TURN.captures_iter(&all).filter(|m| &m[1] == "Lu").last().map(|m| m.get(0).expect("match").start());
    let mut kept = last.map_or("", |at| all[..at].trim_end()).to_string();
    if !kept.is_empty() {
        kept.push('\n');
    }
    std::fs::write(file, kept).map_err(|e| e.to_string())?;
    append(file, "Lu", text)
}

/// Starts `menu <job> <note>` in the background; it ends by calling omp() or fail().
pub fn ask(file: &Path, job: &str) {
    let _ = std::fs::remove_file(beside(file, ".err"));
    let _ = std::fs::write(beside(file, ".lock"), "");
    if let Err(error) = proc::detach_self(&[job, &file.to_string_lossy()]) {
        fail(file, &error.to_string());
    }
}

pub fn fail(file: &Path, message: &str) {
    let count = message.chars().count();
    let tail: String = message.chars().skip(count.saturating_sub(600)).collect();
    let _ = std::fs::write(beside(file, ".err"), tail);
    let _ = std::fs::remove_file(beside(file, ".lock"));
}

pub fn omp(file: &Path, system: &str, prompt: &str, attachments: &[PathBuf]) {
    let mut command = Command::new("omp");
    command.args(["-p", "--no-tools", "--no-session", "--no-skills", "--no-rules", "--no-extensions", "--no-title", "--system-prompt", system]);
    command.args(attachments.iter().map(|a| format!("@{}", a.display()))).arg(prompt).current_dir(dir());
    // Without HERDR_* the run doesn't report itself as an agent in the pane it came from.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("HERDR_") {
            command.env_remove(key);
        }
    }
    let out = match proc::output(&mut command, b"", TIMEOUT) {
        Ok(out) => out,
        Err(error) => return fail(file, &format!("omp: {error}")),
    };
    let reply = out.stdout.trim();
    if !out.ok || reply.is_empty() {
        let why = match out.stderr.trim() {
            "" if out.timed_out => "omp tidak menjawab.",
            "" if !out.ok => "omp gagal.",
            "" => "Jawaban kosong.",
            text => text,
        };
        return fail(file, why);
    }
    match append(file, "Gandalf", reply) {
        Ok(()) => drop(std::fs::remove_file(beside(file, ".lock"))),
        Err(error) => fail(file, &error),
    }
}

/// `menu gandalf <note>`: answers the note's last turn.
pub fn answer(file: &Path) {
    let note = match parse(file) {
        Ok(note) => note,
        Err(error) => return fail(file, &error),
    };
    let history = note.turns.iter().map(|t| format!("{}: {}", t.who, t.text)).collect::<Vec<_>>().join("\n\n");
    let mut system = PROMPTS["gandalf"].as_str().unwrap_or("").to_string();
    if !data::config().vpn_script.is_empty() {
        system += PROMPTS["vpnRule"].as_str().unwrap_or("");
    }
    omp(file, &system, &format!("Isi note:\n\n{history}\n\nBalas giliran terakhir."), &note.attachments);
}
