//! The Fellowship board, the repo collision guard and "Lanjutkan semalam".
use crate::needs;
use crate::herdr::{self, list, text};
use crate::sessions::Session;
use crate::{data, status};
use regex_lite::Regex;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const HOUR: u64 = 60 * 60_000;
const RECENT_MS: u64 = 12 * HOUR;
const OVERNIGHT_MS: u64 = 6 * HOUR;
// Older than this is history, not last night.
const STALE_MS: u64 = 72 * HOUR;
// A question on screen that only I may answer: folder trust, permission, yes or no.
const ASKING: &str = r"(?i)trust (this|the|these)|trust the files|do you (trust|want to)|\(y/n\)|\[y/n\]|❯\s*1\.\s*yes|allow (once|always)|requires? (your )?(approval|permission)|press enter to (confirm|continue)";

#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    weekday: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    millis: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(time: *mut SystemTime);
}

/// Milliseconds since local midnight.
fn into_today() -> u64 {
    let mut t = SystemTime { year: 0, month: 0, weekday: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
    // SAFETY: GetLocalTime only fills the struct it is given.
    unsafe { GetLocalTime(&mut t) };
    ((u64::from(t.hour) * 60 + u64::from(t.minute)) * 60 + u64::from(t.second)) * 1000 + u64::from(t.millis)
}

fn span(ms: u64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        0..60 => format!("{minutes}m"),
        60..2880 => t!("time.hours", h = minutes / 60, m = minutes % 60),
        _ => t!("time.days", count = minutes / 1440),
    }
}

#[derive(Default)]
pub struct Card {
    pub task: String,
    pub time: String,
    pub report: String,
    /// Stopped overnight or before a restart, and not continued since.
    pub behind: bool,
}

/// status.rs keeps the casting record this reads.
pub fn members() -> Value {
    data::read_json(&data::dir().join("state.json")).map_or(Value::Null, |mut state| state["cast"].take())
}

pub fn member_of<'a>(cast: &'a Value, agent: &Value) -> &'a Value {
    status::member_of(cast, agent)
}

pub fn card(agent: &Value, session: Option<&Session>, member: &Value, now: u64) -> Card {
    let state = text(&agent["agent_status"]);
    let mut time = member["since"].as_u64().map_or(String::new(), |since| format!("⏱ {}", span(now.saturating_sub(since))));
    let asked = session.filter(|s| s.asked > 0);
    if let Some(s) = asked {
        time = if state == "working" || state == "blocked" {
            t!("time.running", time = span(now.saturating_sub(s.asked)))
        } else {
            t!("time.finished", time = span(s.last.saturating_sub(s.asked)), ago = span(now.saturating_sub(s.last)))
        };
    }
    let behind = asked.is_some_and(|s| {
        let age = now.saturating_sub(s.last);
        let restored = member["restored"].as_u64().is_some_and(|at| s.last < at);
        let overnight = s.last < now.saturating_sub(into_today()) && age > OVERNIGHT_MS;
        state != "working" && age < STALE_MS && (restored || overnight)
    });
    let task = session.map(|s| s.title.as_str()).filter(|t| !t.is_empty())
        .or(agent["terminal_title_stripped"].as_str())
        .unwrap_or_else(|| text(&agent["cwd"]));
    Card { task: task.into(), time, report: session.map_or_else(String::new, |s| s.report.clone()), behind }
}

pub fn root_of(dir: &Path) -> Option<&Path> {
    // A worktree has a .git file, a clone a .git folder.
    dir.ancestors().find(|d| d.join(".git").exists())
}

fn dirty(root: &Path) -> bool {
    crate::work::git_command(&root.to_string_lossy(), &["status", "--porcelain"])
        .ok()
        .and_then(|mut git| git.creation_flags(CREATE_NO_WINDOW).output().ok())
        .is_some_and(|out| out.status.success() && !out.stdout.trim_ascii().is_empty())
}

pub struct Conflict {
    pub repo: String,
    pub names: Vec<String>,
}

/// Repos that two or more agents wrote in lately, or run inside when they keep no log.
pub fn conflicts(agents: &[(&Value, String, Option<Session>)], now: u64) -> Vec<Conflict> {
    let mut repos: BTreeMap<String, (PathBuf, Vec<String>)> = BTreeMap::new();
    for (agent, name, session) in agents {
        let places: Vec<&Path> = match session {
            Some(s) => s.edits.iter().filter(|(_, at)| **at > now.saturating_sub(RECENT_MS)).filter_map(|(file, _)| file.parent()).collect(),
            None => agent["cwd"].as_str().map(Path::new).into_iter().collect(),
        };
        let roots: BTreeMap<String, &Path> = places.iter().filter_map(|p| root_of(p)).map(|root| (root.to_string_lossy().to_lowercase(), root)).collect();
        for (key, root) in roots {
            repos.entry(key).or_insert_with(|| (root.into(), Vec::new())).1.push(name.clone());
        }
    }
    // Once everything is committed there is nothing left to overwrite.
    repos
        .into_values()
        .filter(|(root, names)| names.len() > 1 && dirty(root))
        .map(|(root, names)| Conflict { repo: root.file_name().unwrap_or_default().to_string_lossy().into_owned(), names })
        .collect()
}

pub fn asking(screen: &str) -> bool {
    let lines: Vec<&str> = screen.lines().filter(|l| !l.trim().is_empty()).collect();
    let recent = lines[lines.len().saturating_sub(20)..].join("\n");
    Regex::new(ASKING).expect("pattern").is_match(&recent)
}

/// Asks one agent to go on. Returns why it was left alone, or nothing when the message went in.
pub fn resume(pane: &str) -> Result<Option<&'static str>, String> {
    let reply = herdr::agents()?;
    let Some(agent) = list(&reply["agents"]).iter().find(|a| text(&a["pane_id"]) == pane) else { return Ok(Some(t!("resume.gone"))) };
    prompt(agent, || Ok(t!("prompt.goOn").into()))
}

/// Puts a message to an idle or done agent, unless it is waiting on a question: that one is mine to
/// answer. `message` is only made once the agent can take it. Returns why it was left alone, or
/// nothing when the message went in.
pub fn prompt(agent: &Value, message: impl FnOnce() -> Result<String, String>) -> Result<Option<&'static str>, String> {
    let pane = text(&agent["pane_id"]);
    match text(&agent["agent_status"]) {
        "idle" | "done" => {}
        "working" => return Ok(Some(t!("resume.running"))),
        _ => return Ok(Some(t!("resume.waiting"))),
    }
    if asking(&herdr::screen(pane)?) {
        return Ok(Some(t!("resume.asking")));
    }
    // A half-written draft would go out together with the message.
    let styled = herdr::screen_ansi(pane)?;
    if matches!(needs::of(text(&agent["agent"]), text(&agent["agent_status"]), &styled, asking), Some(needs::Need::Unsent(_))) {
        return Ok(Some(t!("resume.unsent")));
    }
    let message = message()?;
    // Herdr refuses this too when it knows the agent is blocked.
    herdr::report("agent.prompt", json!({ "target": pane, "text": message }), &["agent", "prompt", pane, &message])?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_questions_alone() {
        assert!(asking("Do you trust the files in this folder?\n❯ 1. Yes, proceed"));
        assert!(asking("Allow once   Allow always"));
        assert!(asking("overwrite? [y/N]"));
        assert!(!asking("> \n  ⏵⏵ bypass permissions on (shift+tab to cycle)"));
        assert!(!asking(&format!("do you want to ship it?\n{}", "line\n".repeat(20))));
    }

    #[test]
    fn marks_only_restored_or_overnight_agents() {
        let now = 1_000 * HOUR;
        let session = Session { asked: now - 2 * HOUR, last: now - HOUR, ..Default::default() };
        let idle = json!({ "agent_status": "idle" });
        let behind = |agent: &Value, member: Value, s: &Session| card(agent, Some(s), &member, now).behind;
        assert!(behind(&idle, json!({ "restored": now - 60_000 }), &session));
        assert!(!behind(&idle, json!({ "restored": now - 3 * HOUR }), &session));
        assert!(!behind(&json!({ "agent_status": "working" }), json!({ "restored": now }), &session));
        let old = Session { asked: now - 80 * HOUR, last: now - 80 * HOUR, ..Default::default() };
        assert!(!behind(&idle, json!({ "restored": now }), &old));
        let night = Session { asked: now - 30 * HOUR, last: now - 30 * HOUR, ..Default::default() };
        assert!(behind(&idle, Value::Null, &night));
        assert_eq!(card(&idle, Some(&session), &Value::Null, now).time, "⏱ 1h 0m, finished 1h 0m ago");
    }
}
