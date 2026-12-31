//! `hme-tui status`: Herdr runs it every few seconds. It casts a hero on each agent, reports the
//! sidebar tokens and prints the status line. What it remembers is in state.json and usage.json.
use crate::data::{self, Entry};
use crate::eye;
use crate::herdr::{self, list, text};
use crate::proc;
use crate::text::{at, fill, index};
use regex_lite::Regex;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const USAGE_EVERY_MS: u64 = 5 * 60_000;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The parts of the status line: an agent status and its text.
const LINE: [(&str, usize); 4] = [("blocked", index("line.blocked")), ("done", index("line.done")), ("working", index("line.working")), ("idle", index("line.idle"))];

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    // Runs overlap, so each has its own temporary file.
    data::write_atomic(path, value.to_string()).map_err(|e| format!("{}: {e}", path.display()))
}

fn random() -> u64 {
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// The names drawn at random: a character with a role (Gandalf among them) is only worn by an
/// agent started under its key.
fn pool() -> Vec<&'static Entry> {
    data::heroes().iter().filter(|h| !h.has_role() && !h.reserved).collect()
}

/// The character an agent's name asks for: `legolas`, or `legolas-2` for a second one.
fn role(agent: &Value) -> Option<&'static Entry> {
    let name = text(&agent["name"]);
    let key = name.rsplit_once('-').filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map_or(name, |(key, _)| key);
    data::heroes().iter().find(|h| h.key == key && h.has_role())
}

// Sessions that are gone are remembered, newest first, so they keep their name when resumed.
const REMEMBERED: usize = 200;

/// A name belongs to the agent's session, so it survives a new terminal.
pub fn key_of(agent: &Value) -> &str {
    agent["agent_session"]["value"].as_str().filter(|v| !v.is_empty()).unwrap_or_else(|| text(&agent["terminal_id"]))
}

/// One key per agent. Two panes on one session must not share an entry, or each run would see the
/// other's status: the pane the entry belongs to keeps the session's key, the rest go by terminal.
fn keys<'a>(agents: &'a [Value], cast: &Map<String, Value>) -> Vec<&'a str> {
    let owns = |agent: &Value| cast.get(key_of(agent)).is_some_and(|m| m["terminal"] == agent["terminal_id"]);
    agents
        .iter()
        .enumerate()
        .map(|(at, agent)| {
            let key = key_of(agent);
            let same = |other: &&Value| key_of(other) == key;
            let owner = agents.iter().position(|other| same(&other) && owns(other)).or_else(|| agents.iter().position(|other| same(&other)));
            if owner == Some(at) { key } else { text(&agent["terminal_id"]) }
        })
        .collect()
}

/// An agent's entry in the cast of state.json.
pub fn member_of<'a>(cast: &'a Value, agent: &Value) -> &'a Value {
    let shared = &cast[key_of(agent)];
    let terminal = &agent["terminal_id"];
    let own = &cast[text(terminal)];
    // Its own entry, written by the same run, means another pane holds the session's.
    if &shared["terminal"] != terminal && own.is_object() && own["seen"].as_u64() >= shared["seen"].as_u64() { own } else { shared }
}

/// What an entry remembers of a turn; another pane or session starts without it.
fn forget_turn(member: &mut Value) {
    if let Some(fields) = member.as_object_mut() {
        for field in ["status", "since", "began"] {
            fields.remove(field);
        }
    }
}

fn cast_member(cast: &mut Map<String, Value>, agent: &Value, key: &str, alive: &HashSet<&str>, at: u64) {
    let terminal = text(&agent["terminal_id"]);
    let pool = pool();
    let mut member = cast.get(key).cloned();
    match &mut member {
        None => {
            // The session showed up late, or the pane started a new one: the terminal keeps its hero.
            let previous = cast
                .iter()
                .filter(|(k, m)| !alive.contains(k.as_str()) && (*k == terminal || m["terminal"].as_str() == Some(terminal)))
                .max_by_key(|(_, m)| m["seen"].as_u64().unwrap_or(0))
                .map(|(k, m)| (k.clone(), m.clone()));
            if let Some((old, mut previous)) = previous {
                // Kept under the terminal, it is this same agent whose session showed up late.
                if old == terminal {
                    cast.remove(terminal);
                } else {
                    forget_turn(&mut previous);
                }
                if let Some(fields) = previous.as_object_mut() {
                    fields.remove("restored");
                }
                member = Some(previous);
            }
        }
        Some(known) => {
            if known["terminal"].as_str().is_some_and(|t| t != terminal) {
                known["restored"] = json!(at);
                forget_turn(known);
            }
        }
    }
    let role = role(agent);
    let keeps = |m: &Value| match role {
        Some(hero) => text(&m["hero"]) == hero.name,
        None => pool.iter().any(|h| h.name == text(&m["hero"])),
    };
    let mut member = member.filter(keeps).unwrap_or_else(|| {
        let rare = random() % 10 == 0;
        if let Some(hero) = role {
            return json!({ "hero": hero.name, "rare": rare });
        }
        // Fewest first, counting only the agents here now.
        let used: Vec<&str> = alive.iter().filter_map(|k| cast.get(*k)?["hero"].as_str()).collect();
        let count = |name: &str| used.iter().filter(|u| **u == name).count();
        let fewest = pool.iter().map(|h| count(&h.name)).min().unwrap_or(0);
        let free: Vec<_> = pool.iter().filter(|h| count(&h.name) == fewest).collect();
        json!({ "hero": free[random() as usize % free.len()].name, "rare": rare })
    });
    member["terminal"] = json!(terminal);
    member["seen"] = json!(at);
    cast.insert(key.into(), member);
    let mut gone: Vec<(u64, String)> = cast.iter().filter(|(k, _)| !alive.contains(k.as_str())).map(|(k, m)| (m["seen"].as_u64().unwrap_or(0), k.clone())).collect();
    gone.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, k) in gone.into_iter().skip(REMEMBERED) {
        cast.remove(&k);
    }
}

// A terminal title that is only a folder or a program name says nothing about the task.
const NOT_A_TASK: &str = r"(?i)^([a-z]:[\\/]|[\\/~])|\\|\.(exe|cmd|bat|com|ps1)$|^(windows powershell|powershell|pwsh|cmd|bash|zsh|node|omp|claude)$";

/// The realm without its icon, then the task; never a path, which a toast would show to anyone.
fn toast_body(place: &str, title: &str) -> String {
    let realm = place.split_once(' ').map_or(place, |(_, name)| name);
    let title = title.trim();
    let task = if Regex::new(NOT_A_TASK).expect("pattern").is_match(title) { "" } else { title };
    [realm, task].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// A silent Windows notification.
fn toast(title: &str, body: &str) -> Result<(), String> {
    let mut command = proc::command("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", include_str!("../data/toast.ps1")]).env("HME_TITLE", title).env("HME_BODY", body);
    // Herdr gives the whole status line 20 seconds.
    proc::output(&mut command, b"", Duration::from_secs(10)).map(drop).map_err(|e| format!("powershell: {e}"))
}

// Statuslines sit at the bottom, so only the last lines count, newest first.
fn parse_screen(screen: &str) -> (Option<String>, Option<u32>) {
    let lines: Vec<&str> = screen.split('\n').filter(|l| !l.trim().is_empty()).collect();
    let recent: Vec<&str> = lines.iter().rev().take(12).copied().collect();
    let first = |patterns: &[&str]| -> Option<String> {
        let patterns: Vec<Regex> = patterns.iter().map(|p| Regex::new(p).expect("pattern")).collect();
        recent.iter().find_map(|line| patterns.iter().find_map(|p| p.captures(line).map(|m| m[1].to_string())))
    };
    let left = first(&[r"(?i)Context left until auto-compact:\s*(\d{1,3})%", r"(?i)(\d{1,3})% context left"]);
    let used = first(&[
        r"▶[─╎┃]*(\d{1,3})%", // omp
        r"\bctx (\d{1,3})%",
        r"[▓█▒░]{3,}\s*(\d{1,3})%",
        r"(\d{1,3}(?:\.\d+)?)%/\d+(?:\.\d+)?[kKmM]\b", // pi
    ]);
    let number = |s: &String| s.parse::<f64>().ok();
    let ctx = match (used.as_ref().and_then(number), left.as_ref().and_then(number)) {
        (Some(used), _) => Some(used.round()),
        (None, Some(left)) => Some(100.0 - left),
        _ => None,
    };
    let model = first(&[
        r"(?i)\b(Gemini(?: [\w.]+){1,3}) (?:· (?:low|medium|high)\b|\((?:Low|Medium|High)\))", // agy
        r"\([\w.-]+\)\s+(\S+)\s+•",
        r"\b((?:Opus|Sonnet|Haiku|Fable) \d+(?:\.\d+)?)\b",
        r"\b(gpt-[\w.-]+)",
    ]);
    (model, ctx.map(|c| c.clamp(0.0, 100.0) as u32))
}

fn bar(pct: u32) -> String {
    let full = (pct as f64 / 12.5).round() as usize;
    format!("{}{} {pct}%", "━".repeat(full), "─".repeat(8 - full))
}

fn journey(minutes: f64) -> &'static str {
    match minutes {
        m if m >= 60.0 => t!("status.mordor"),
        m if m >= 30.0 => t!("status.wild"),
        m if m >= 10.0 => t!("status.far"),
        _ => t!("status.road"),
    }
}

fn update_agent(agent: &Value, member: &Value, place: &str, pixels: bool) -> Result<(), String> {
    let hero_name = text(&member["hero"]);
    let Some(hero) = data::heroes().iter().find(|h| h.name == hero_name) else { return Ok(()) };
    let rare = member["rare"].as_bool().unwrap_or(false) && hero.rare.is_some();
    let name = format!("{} {}", data::icon(hero, rare, pixels), if rare { hero.rare.as_deref().unwrap_or(hero_name) } else { hero_name });
    let kind = text(&agent["agent"]);
    let state = text(&agent["agent_status"]);
    let minutes = now().saturating_sub(member["since"].as_u64().unwrap_or(0)) as f64 / 60_000.0;
    let status = match state {
        "working" => journey(minutes),
        "idle" => t!("status.idle"),
        "blocked" => t!("status.blocked"),
        "done" => t!("status.done"),
        _ => t!("status.unknown"),
    };
    let pane = text(&agent["pane_id"]);
    let (model, ctx) = parse_screen(&herdr::screen(pane)?);

    // The program running the hero: omp, claude, codex, ...
    let mut want = vec![("status", status.to_string()), ("app", kind.to_string()), ("place", place.to_string())];
    // Keep the last reading while the statusline is scrolled away or covered.
    want.extend(model.map(|m| ("model", m)));
    want.extend(ctx.map(|c| ("ctx", bar(c))));

    let have = &agent["tokens"];
    let mut args: Vec<String> = Vec::new();
    let mut params = Map::new();
    let mut tokens = Map::new();
    // Another program took over the pane: its predecessor's readings are not its own.
    if have["app"].as_str() != Some(kind) {
        for key in ["model", "ctx"] {
            if !have[key].is_null() && !want.iter().any(|(k, _)| *k == key) {
                args.extend(["--clear-token".into(), key.into()]);
                tokens.insert(key.into(), Value::Null);
            }
        }
    }
    for (key, value) in &want {
        if have[*key].as_str() != Some(value) {
            args.extend(["--token".into(), format!("{key}={value}")]);
            tokens.insert((*key).into(), json!(value));
        }
    }
    if text(&agent["display_agent"]) != name {
        params.insert("agent".into(), json!(kind));
        params.insert("display_agent".into(), json!(name));
        args.extend(["--agent".into(), kind.into(), "--display-agent".into(), name]);
    }
    if !args.is_empty() {
        let mut call = vec!["pane", "report-metadata", pane, "--source", "middle-earth"];
        call.extend(args.iter().map(String::as_str));
        params.insert("pane_id".into(), json!(pane));
        params.insert("source".into(), json!("middle-earth"));
        params.insert("tokens".into(), Value::Object(tokens));
        herdr::report("pane.report_metadata", Value::Object(params), &call)?;
    }
    Ok(())
}

pub fn run() -> Result<(), String> {
    crate::proc::leave_job();
    let dir = data::dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (agents, workspaces) = std::thread::scope(|s| {
        let agents = s.spawn(herdr::agents);
        let workspaces = herdr::workspaces();
        (agents.join().expect("agent list"), workspaces)
    });
    let (agents, workspaces) = (agents?, workspaces?);
    let (agents, workspaces) = (list(&agents["agents"]), list(&workspaces["workspaces"]));
    let pixels = data::pixel_icons();

    let state_file = dir.join("state.json");
    let mut state = data::read_json(&state_file).filter(Value::is_object).unwrap_or_else(|| json!({}));
    let mut members: Map<String, Value> = state["cast"].as_object().cloned().unwrap_or_default();
    let keys = keys(agents, &members);
    let alive: HashSet<&str> = keys.iter().copied().collect();
    let notify = data::read_json(&dir.join("config.json")).is_none_or(|c| c["notify"].as_bool().unwrap_or(true));
    let config = data::config();
    let (second_eye, auto_report) = (config.second_eye, config.auto_report);
    let mut toasts = Vec::new();
    let mut background = Vec::new();
    let mut looks = Vec::new();

    for (agent, &key) in agents.iter().zip(&keys) {
        cast_member(&mut members, agent, key, &alive, now());
        let member = members.get_mut(key).expect("just cast");
        let status = text(&agent["agent_status"]);
        let before = member["status"].as_str().map(String::from);
        if before.as_deref() != Some(status) {
            member["status"] = json!(status);
            member["since"] = json!(now());
        }
        // A turn runs from here until it finishes, questions along the way included; one already
        // under way when first seen counts from now.
        let under_way = |s: &str| s == "working" || s == "blocked";
        if under_way(status) && !before.as_deref().is_some_and(under_way) {
            member["began"] = json!(now());
        }
        // Nothing is announced for an agent seen for the first time.
        let Some(before) = before else { continue };
        let blocked = status == "blocked" && before != "blocked";
        // "idle" after blocked means I answered it myself; "done" means it finished unseen.
        let finished = (before == "working" && (status == "done" || status == "idle")) || (before == "blocked" && status == "done");
        let rare = member["rare"].as_bool().unwrap_or(false);
        let hero = text(&member["hero"]).to_string();
        let who = data::heroes().iter().find(|h| h.name == hero).and_then(|h| h.rare.as_deref().filter(|_| rare)).unwrap_or(&hero);
        if notify && (blocked || finished) {
            let title = if blocked { t!("toast.blocked", who = who) } else { t!("toast.done", who = who) };
            toasts.push((title, text(&agent["workspace_id"]), text(&agent["terminal_title_stripped"])));
        }
        if second_eye && finished {
            looks.push((agent, who.to_string()));
        }
        if auto_report && finished {
            // Its own process: git may take longer than Herdr gives the status line.
            let job = json!({ "agent": agent, "who": who, "began": member["began"] }).to_string();
            background.push(vec!["report".to_string(), job]);
        }
    }

    let mut realms: Map<String, Value> = state["realms"].as_object().cloned().unwrap_or_default();
    let mut realm_reports = Vec::new();
    // The realm each space goes by, for its own row and for its agents' cards.
    let mut places: HashMap<&str, String> = HashMap::new();
    for ws in workspaces {
        let id = text(&ws["workspace_id"]);
        let next = realms.len() % data::realms().len();
        let index = realms.entry(id.to_string()).or_insert(json!(next)).as_u64().unwrap_or(0) as usize;
        let Some(realm) = data::realms().get(index) else { continue };
        let label = format!("{} {}", data::icon(realm, false, pixels), realm.name);
        if ws["tokens"]["realm"].as_str() != Some(&label) {
            realm_reports.push((id, label.clone()));
        }
        places.insert(id, label);
    }

    // Saved before anything slow: a run killed halfway must not find the same turn finishing again
    // and announce it, or ask about it, a second time.
    state["cast"] = Value::Object(members.clone());
    state["realms"] = Value::Object(realms);
    write_json(&state_file, &state)?;

    let usage_file = dir.join("usage.json");
    let usage = data::read_json(&usage_file).unwrap_or_else(|| json!({ "at": 0, "text": "" }));
    if now().saturating_sub(usage["at"].as_u64().unwrap_or(0)) > USAGE_EVERY_MS {
        write_json(&usage_file, &json!({ "at": now(), "text": text(&usage["text"]) }))?;
        background.push(vec!["status".to_string(), "--usage".to_string()]);
    }

    // A pane can close between the listing and the report; the rest must still go through.
    std::thread::scope(|s| {
        let mut jobs = Vec::new();
        for (title, workspace, task) in &toasts {
            let body = toast_body(places.get(workspace).map_or("", String::as_str), task);
            jobs.push(s.spawn(move || toast(title, &body)));
        }
        for (agent, &key) in agents.iter().zip(&keys) {
            let member = &members[key];
            let place = places.get(text(&agent["workspace_id"])).map_or("", String::as_str);
            jobs.push(s.spawn(move || update_agent(agent, member, place, pixels)));
        }
        for (id, label) in &realm_reports {
            jobs.push(s.spawn(move || {
                let params = json!({ "workspace_id": id, "source": "middle-earth", "tokens": { "realm": label } });
                herdr::report("workspace.report_metadata", params, &["workspace", "report-metadata", id, "--source", "middle-earth", "--token", &format!("realm={label}")])
            }));
        }
        // In one job, one after another: two notes made at once could get the same name.
        jobs.push(s.spawn(|| {
            looks.iter().for_each(|(agent, who)| eye::request(agent, who));
            Ok(())
        }));
        // Each start takes about a second; one after another they could outlast Herdr's time limit.
        for args in &background {
            jobs.push(s.spawn(move || crate::proc::detach_self(&args.iter().map(String::as_str).collect::<Vec<_>>()).map_err(|e| e.to_string())));
        }
        for job in jobs {
            if let Ok(Err(error)) = job.join() {
                eprintln!("{error}");
            }
        }
    });

    let count = |s: &str| agents.iter().filter(|a| text(&a["agent_status"]) == s).count();
    let parts: Vec<String> = LINE
        .iter()
        .filter_map(|&(status, key)| Some(count(status)).filter(|n| *n > 0).map(|n| fill(at(key), &[("count", &n)])))
        .collect();
    let road = if parts.is_empty() { t!("line.quiet").into() } else { parts.join(" · ") };
    let line: Vec<&str> = [road.as_str(), text(&usage["text"])].into_iter().filter(|s| !s.is_empty()).collect();
    println!("{}", line.join("  |  "));
    Ok(())
}

/// `hme-tui status --usage`: asks `claude` how much of the plan is used.
pub fn refresh_usage() -> Result<(), String> {
    let out_file = data::dir().join("usage.out");
    let file = std::fs::File::create(&out_file).map_err(|e| e.to_string())?;
    let mut child = proc::command("claude")
        .args(["-p", "/usage", "--safe-mode", "--no-session-persistence", "--output-format", "json"])
        .stdin(Stdio::null())
        .stdout(file)
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("claude: {e}"))?;
    let started = Instant::now();
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            return Err(t!("usage.timeout").into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let reply = data::read_json(&out_file);
    let _ = std::fs::remove_file(&out_file);
    let result = reply.ok_or(t!("usage.unreadable"))?;
    let report = text(&result["result"]);
    let used = |label: &str| {
        let line = report.split('\n').find(|l| l.starts_with(label))?;
        Regex::new(r": (\d+)% used").expect("pattern").captures(line).map(|m| m[1].to_string())
    };
    let summary = match (used("Current session"), used("Current week (all models)")) {
        (Some(session), Some(week)) => format!("Claude {session}% · 7d {week}%"),
        _ => String::new(),
    };
    write_json(&data::dir().join("usage.json"), &json!({ "at": now(), "text": summary }))
}

/// "model · ctx N%", from the JSON Claude Code hands its status line. The sidebar reads the
/// "ctx N%" off the screen.
fn claude_status(input: &str) -> Result<String, String> {
    let input: Value = serde_json::from_str(input).map_err(|e| format!("claude-status: {e}"))?;
    let model = text(&input["model"]["display_name"]);
    // Before the first reply there is no usage yet.
    Ok(format!("{model} · ctx {}%", input["context_window"]["used_percentage"].as_f64().unwrap_or(0.0).round()))
}

/// `hme-tui claude-status`
pub fn claude_line() -> Result<(), String> {
    let input = std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?;
    println!("{}", claude_status(&input)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_status_shows_model_and_context() {
        let line = claude_status(r#"{"model":{"display_name":"Opus"},"context_window":{"used_percentage":12.4}}"#);
        assert_eq!(line.unwrap(), "Opus · ctx 12%");
        assert_eq!(claude_status(r#"{"model":{"display_name":"Opus"},"context_window":{"used_percentage":null}}"#).unwrap(), "Opus · ctx 0%");
    }

    #[test]
    fn a_role_name_is_the_character_and_nobody_else_draws_it() {
        let agent = |id: usize, name: &str| json!({ "terminal_id": format!("t{id}"), "name": name });
        let roles = |hero: &str| data::heroes().iter().any(|h| h.has_role() && h.name == hero);
        let mut cast = Map::new();
        // A name drawn before it became a role, and one stored for an agent that now has a role.
        cast.insert("t0".into(), json!({ "hero": "Saruman" }));
        cast.insert("t1".into(), json!({ "hero": "Frodo" }));
        let agents: Vec<Value> = ["", "legolas", "legolas-2", "gandalf", "menu-feedback", "legolas-x"].iter().enumerate().map(|(i, name)| agent(i, name)).chain((6..40).map(|i| agent(i, ""))).collect();
        let alive: HashSet<&str> = agents.iter().map(key_of).collect();
        for a in &agents {
            cast_member(&mut cast, a, key_of(a), &alive, 1);
        }
        let hero = |id: usize| cast[&format!("t{id}")]["hero"].as_str().unwrap();
        assert_eq!((hero(1), hero(2), hero(3)), ("Legolas", "Legolas", "Gandalf"));
        assert!([0, 4, 5].into_iter().chain(6..40).all(|i| !roles(hero(i))));
    }

    #[test]
    fn a_new_session_in_a_pane_does_not_inherit_the_old_turn() {
        let agent = |session: &str| json!({ "terminal_id": "t1", "agent_session": { "value": session } });
        let mut cast = Map::new();
        cast.insert("old".into(), json!({ "hero": "Frodo", "terminal": "t1", "status": "working", "since": 1, "began": 1 }));
        cast_member(&mut cast, &agent("new"), "new", &HashSet::from(["new"]), 2);
        assert!(["status", "since", "began"].iter().all(|f| cast["new"].get(f).is_none()), "{}", cast["new"]);
        // The same agent, whose session only now showed up, keeps its turn.
        cast.insert("t1".into(), json!({ "hero": "Frodo", "terminal": "t1", "status": "working", "seen": 9 }));
        cast_member(&mut cast, &agent("late"), "late", &HashSet::from(["late"]), 10);
        assert_eq!(cast["late"]["status"], "working");
    }

    #[test]
    fn two_panes_on_one_session_have_their_own_entries() {
        let agent = |terminal: &str| json!({ "terminal_id": terminal, "agent_session": { "value": "s" } });
        let agents = [agent("t1"), agent("t2")];
        let mut cast = Map::new();
        assert_eq!(keys(&agents, &cast), ["s", "t2"]);
        cast.insert("s".into(), json!({ "hero": "Frodo", "terminal": "t2", "seen": 5 }));
        assert_eq!(keys(&agents, &cast), ["t1", "s"], "the pane that had it keeps it");
        cast.insert("t1".into(), json!({ "hero": "Sam", "terminal": "t1", "seen": 5 }));
        let cast = Value::Object(cast);
        assert_eq!((member_of(&cast, &agents[0])["hero"].as_str(), member_of(&cast, &agents[1])["hero"].as_str()), (Some("Sam"), Some("Frodo")));
    }

    #[test]
    fn toasts_never_show_a_path() {
        for title in [r"C:\Users\x\work", "~/work", "/home/x", r"Administrator: C:\Windows", "powershell.exe", "PowerShell", ""] {
            assert_eq!(toast_body("🌿 Shire", title), "Shire", "{title}");
        }
        assert_eq!(toast_body("🌿 Shire", "Fix the client/server login"), "Shire · Fix the client/server login");
    }

    #[test]
    fn reads_model_and_context_off_a_screen() {
        let read = |screen: &str| {
            let (model, ctx) = parse_screen(screen);
            (model.unwrap_or_default(), ctx)
        };
        assert_eq!(read("Opus 5.6 · ctx 42%"), ("Opus 5.6".into(), Some(42)));
        assert_eq!(read("gpt-6-codex  73% context left"), ("gpt-6-codex".into(), Some(27)));
        assert_eq!(read("Gemini 3.5 Pro (High)"), ("Gemini 3.5 Pro".into(), None));
        assert_eq!(read("Context left until auto-compact: 8%"), (String::new(), Some(92)));
        assert_eq!(read("$ ls\n"), (String::new(), None));
    }
}
