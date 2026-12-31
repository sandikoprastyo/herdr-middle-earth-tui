//! What an agent has been doing, read from the session log its program writes (omp and claude).
//! Read only, and only what was appended since the last look.
use crate::herdr::{list, text};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex};

#[derive(Default, Clone)]
pub struct Session {
    /// The program's own title, else my first request.
    pub title: String,
    /// When my last request arrived, in ms since 1970; 0 when there was none.
    pub asked: u64,
    /// When the agent or I last said something.
    pub last: u64,
    pub report: String,
    /// Absolute path -> when it was last written.
    pub edits: HashMap<PathBuf, u64>,
}

#[derive(Default)]
struct Log {
    session: Session,
    offset: u64,
    tail: Vec<u8>,
    cwd: PathBuf,
    named: bool,
    /// A slash command not yet answered: when it came, and "/name args".
    command: Option<(u64, String)>,
}

static LOGS: LazyLock<Mutex<HashMap<PathBuf, Log>>> = LazyLock::new(Default::default);

/// The log behind an agent, when its program keeps one we can read.
pub fn file_of(agent: &Value) -> Option<PathBuf> {
    let session = &agent["agent_session"];
    let value = session["value"].as_str().filter(|v| !v.is_empty())?;
    if text(&session["kind"]) == "path" {
        return Some(value.into());
    }
    if text(&session["agent"]) != "claude" {
        return None;
    }
    let projects = Path::new(&std::env::var_os("USERPROFILE")?).join(".claude").join("projects");
    let name = format!("{value}.jsonl");
    std::fs::read_dir(projects).ok()?.filter_map(Result::ok).map(|p| p.path().join(&name)).find(|f| f.exists())
}

/// "2026-12-30T01:45:21.379Z" in ms since 1970.
fn millis(stamp: &str) -> u64 {
    let number = |from: usize, to: usize| stamp.get(from..to).and_then(|s| s.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d), Some(h), Some(min), Some(s)) = (number(0, 4), number(5, 7), number(8, 10), number(11, 13), number(14, 16), number(17, 19)) else {
        return 0;
    };
    // Days since 1970 of a civil date, counting the year from March so February comes last.
    let y = if m <= 2 { y - 1 } else { y };
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let days = y * 365 + y / 4 - y / 100 + y / 400 + day_of_year - 719_468;
    let fraction = number(20, 23).filter(|_| stamp.get(19..20) == Some(".")).unwrap_or(0);
    ((((days * 24 + h) * 60 + min) * 60 + s) * 1000 + fraction).max(0) as u64
}

/// `file` joined to `base` when relative, without "." and "..".
fn resolve(base: &Path, file: &str) -> PathBuf {
    let mut out = PathBuf::new();
    for part in base.join(file).components() {
        match part {
            Component::ParentDir => drop(out.pop()),
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

fn written(log: &mut Log, file: &str, at: u64) {
    // Internal addresses such as local:// are not files of a project.
    let address = file.split_once("://").is_some_and(|(scheme, _)| scheme.len() > 1 && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)));
    if !file.is_empty() && !address {
        let path = resolve(&log.cwd, file);
        log.session.edits.insert(path, at);
    }
}

fn tool(log: &mut Log, name: &str, args: &Value, at: u64) {
    if !["write", "edit", "multiedit", "notebookedit", "ast_edit"].iter().any(|t| name.eq_ignore_ascii_case(t)) {
        return;
    }
    if let Some(file) = ["file_path", "path", "notebook_path"].iter().find_map(|k| args[*k].as_str()) {
        written(log, file, at);
    }
    for file in text(&args["input"]).lines().filter_map(|l| l.strip_prefix("@@:open ")) {
        written(log, file.trim(), at);
    }
}

// One line of a log; `own` is false for a subagent's log, of which only the writes count.
fn feed(log: &mut Log, line: &str, own: bool) {
    let Ok(entry) = serde_json::from_str::<Value>(line) else { return };
    if let Some(cwd) = entry["cwd"].as_str().filter(|c| !c.is_empty()) {
        log.cwd = cwd.into();
    }
    let title = match text(&entry["type"]) {
        "title" | "title_change" => text(&entry["title"]),
        "ai-title" => text(&entry["aiTitle"]),
        _ => "",
    };
    if own && !title.is_empty() {
        log.session.title = title.into();
        log.named = true;
    }
    // What a command of the program itself (/model, /compact) printed: it asked the model nothing.
    if own && text(&entry["content"]).starts_with("<local-command-std") {
        log.command = None;
    }
    // omp writes "message" entries, claude "user" and "assistant" ones.
    let message = &entry["message"];
    let role = text(&message["role"]);
    if role != "user" && role != "assistant" {
        return;
    }
    let at = millis(text(&entry["timestamp"]));
    let content = &message["content"];
    for part in list(content) {
        match text(&part["type"]) {
            "toolCall" => tool(log, text(&part["name"]), &part["arguments"], at),
            "tool_use" => tool(log, text(&part["name"]), &part["input"], at),
            _ => {}
        }
    }
    // A compaction summary is written as a message of mine, though I asked for nothing.
    if !own || ["isSidechain", "isMeta", "isCompactSummary", "isVisibleInTranscriptOnly"].iter().any(|flag| entry[*flag].as_bool() == Some(true)) {
        return;
    }
    let said = content.as_str().map(String::from).unwrap_or_else(|| {
        list(content).iter().filter(|c| text(&c["type"]) == "text").map(|c| text(&c["text"])).collect::<Vec<_>>().join("\n")
    });
    let said = said.trim();
    if role == "assistant" {
        // A command the model answers was a request of mine.
        if let Some((asked, command)) = log.command.take() {
            ask(log, asked, &command);
        }
        log.session.last = at;
        if !said.is_empty() {
            log.session.report = said.into();
        }
    } else if said.starts_with("<command-name>") || said.starts_with("<command-message>") {
        let part = |tag: &str| said.split_once(&format!("<{tag}>")).and_then(|(_, rest)| rest.split_once(&format!("</{tag}>"))).map_or("", |(inside, _)| inside.trim());
        log.command = Some((at, format!("{} {}", part("command-name"), part("command-args")).trim().to_string()));
    } else if said.starts_with("<local-command-std") {
        log.command = None;
    } else if !said.is_empty() && !said.starts_with('<') && !said.starts_with("[Request interrupted") && !list(content).iter().any(|c| text(&c["type"]) == "tool_result") {
        log.command = None;
        ask(log, at, said);
    }
}

/// A request of mine arrived.
fn ask(log: &mut Log, at: u64, said: &str) {
    log.session.asked = at;
    log.session.last = at;
    if !log.named && log.session.title.is_empty() {
        log.session.title = said.lines().next().unwrap_or("").into();
    }
}

fn follow(logs: &mut HashMap<PathBuf, Log>, path: &Path, own: bool) -> std::io::Result<()> {
    let size = std::fs::metadata(path)?.len();
    let log = logs.entry(path.into()).or_default();
    // A shorter file was rewritten: start over.
    if size < log.offset {
        *log = Log::default();
    }
    if size == log.offset {
        return Ok(());
    }
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(log.offset))?;
    let mut all = std::mem::take(&mut log.tail);
    log.offset += file.take(size - log.offset).read_to_end(&mut all)? as u64;
    let end = all.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    log.tail = all.split_off(end);
    for line in String::from_utf8_lossy(&all).lines() {
        feed(log, line, own);
    }
    Ok(())
}

pub fn read(agent: &Value) -> Option<Session> {
    let file = file_of(agent)?;
    let mut logs = LOGS.lock().unwrap_or_else(|e| e.into_inner());
    follow(&mut logs, &file, true).ok()?;
    let mut session = logs.get(&file)?.session.clone();
    // Subagents write their own logs beside the session: omp in <session>/, claude in <session>/subagents/.
    let beside = file.with_extension("");
    for dir in [beside.join("subagents"), beside] {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for path in entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")) {
            if follow(&mut logs, &path, false).is_err() {
                continue;
            }
            for (edited, at) in &logs[&path].session.edits {
                let known = session.edits.entry(edited.clone()).or_insert(*at);
                *known = (*known).max(*at);
            }
        }
    }
    Some(session)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_iso_stamps() {
        assert_eq!(millis("1970-01-01T00:00:00.000Z"), 0);
        assert_eq!(millis("2000-03-01T00:00:00Z"), 951_868_800_000);
        assert_eq!(millis("2026-12-30T01:45:21.379Z"), 1_798_595_121_379);
        assert_eq!(millis("junk"), 0);
    }

    #[test]
    fn a_slash_command_is_a_request_and_compaction_or_interrupt_is_not() {
        let mut log = Log::default();
        let user = |minute: u32, content: &str, extra: Value| {
            let mut entry = serde_json::json!({ "type": "user", "timestamp": format!("2026-12-31T02:{minute:02}:00Z"), "message": { "role": "user", "content": content } });
            entry.as_object_mut().unwrap().extend(extra.as_object().cloned().unwrap_or_default());
            entry.to_string()
        };
        let none = || serde_json::json!({});
        let answer = r#"{"type":"assistant","timestamp":"2026-12-31T02:59:00Z","message":{"role":"assistant","content":[{"type":"text","text":"ok"}]}}"#;
        let asked = |minute: u32| millis(&format!("2026-12-31T02:{minute:02}:00Z"));
        feed(&mut log, &user(1, "first", none()), true);
        feed(&mut log, answer, true);
        feed(&mut log, &user(2, "This session is being continued from a previous conversation.", serde_json::json!({ "isCompactSummary": true, "isVisibleInTranscriptOnly": true })), true);
        feed(&mut log, &user(3, "[Request interrupted by user]", none()), true);
        assert_eq!(log.session.asked, asked(1));
        // A command of the program itself prints instead of being answered.
        feed(&mut log, &user(4, "<command-name>/model</command-name>\n<command-message>model</command-message>\n<command-args></command-args>", none()), true);
        feed(&mut log, &user(4, "<local-command-stdout>Set model</local-command-stdout>", none()), true);
        feed(&mut log, answer, true);
        assert_eq!(log.session.asked, asked(1));
        feed(&mut log, &user(5, "<command-message>gandalf</command-message>\n<command-name>/gandalf</command-name>\n<command-args>add logout</command-args>", none()), true);
        feed(&mut log, &user(5, "You are Gandalf...", serde_json::json!({ "isMeta": true })), true);
        feed(&mut log, answer, true);
        assert_eq!(log.session.asked, asked(5));
        let mut fresh = Log::default();
        feed(&mut fresh, &user(6, "<command-message>task</command-message>\n<command-name>/task</command-name>\n<command-args>do 1-a.md</command-args>", none()), true);
        feed(&mut fresh, answer, true);
        assert_eq!(fresh.session.title, "/task do 1-a.md");
    }

    #[test]
    fn follows_appended_lines_only() {
        let dir = std::env::temp_dir().join(format!("hme-sessions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        let user = r#"{"type":"user","timestamp":"2026-12-30T01:00:00Z","cwd":"C:\\repo","message":{"role":"user","content":"fix the bug\nplease"}}"#;
        let answer = r#"{"type":"message","timestamp":"2026-12-30T01:05:00Z","message":{"role":"assistant","content":[{"type":"text","text":"done"},{"type":"toolCall","name":"edit","arguments":{"input":"@@:open src/a.ts\n@@:find"}},{"type":"toolCall","name":"write","arguments":{"path":"local://x.md"}}]}}"#;
        std::fs::write(&file, format!("{user}\n{}", &answer[..20])).unwrap();
        let agent = serde_json::json!({ "agent_session": { "kind": "path", "value": file } });
        assert_eq!(read(&agent).unwrap().report, "");
        std::fs::write(&file, format!("{user}\n{answer}\n")).unwrap();
        let session = read(&agent).unwrap();
        assert_eq!((session.title.as_str(), session.report.as_str()), ("fix the bug", "done"));
        assert_eq!(session.last - session.asked, 300_000);
        assert_eq!(session.edits.keys().collect::<Vec<_>>(), [Path::new(r"C:\repo\src\a.ts")]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
