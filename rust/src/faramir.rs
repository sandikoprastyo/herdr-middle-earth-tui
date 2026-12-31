//! `hme-tui faramir <kind>` starts Faramir with what his CLI can hold him to: no shell, and
//! writing only his reports. He works in an empty folder of his own, away from any project.
use crate::data;
use crate::herdr::{self, text};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const GUARD: &str = include_str!("../../extras/omp/faramir-guard.ts");

/// Where he may read and write; `reports` is empty when no notes folder is set.
struct Places {
    cwd: PathBuf,
    reports: String,
    handoff: String,
}

/// A path as claude's rules take it: `C:\a` is `//c/a`.
fn claude_path(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    match slashed.split_once(':') {
        Some((drive, rest)) => format!("//{}{rest}", drive.to_lowercase()),
        None => slashed,
    }
}

/// A path as agy's rules take it: forward slashes, no drive letter.
fn agy_path(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    slashed.split_once(':').map_or(slashed.clone(), |(_, rest)| rest.into())
}

/// The settings that replace the user's for this run, keeping only Herdr's own hooks and our
/// status line, which the sidebar reads.
fn claude_settings(places: &Places, user: &Value, exe: &str) -> Value {
    let mut allow = vec!["WebSearch".to_string(), "WebFetch".into()];
    let handoff = claude_path(&places.handoff);
    allow.push(format!("Read({handoff}/**)"));
    allow.push(format!("Edit({handoff}/*.result.md)"));
    if !places.reports.is_empty() {
        let reports = claude_path(&places.reports);
        allow.push(format!("Read({reports}/**)"));
        allow.push(format!("Edit({reports}/**/*.md)"));
    }
    let mut hooks = serde_json::Map::new();
    for (event, groups) in user["hooks"].as_object().into_iter().flatten() {
        let ours: Vec<&Value> = herdr::list(groups)
            .iter()
            .filter(|group| {
                let commands = herdr::list(&group["hooks"]);
                !commands.is_empty() && commands.iter().all(|h| h.to_string().contains("herdr-agent-state"))
            })
            .collect();
        if !ours.is_empty() {
            hooks.insert(event.clone(), json!(ours));
        }
    }
    json!({
        "permissions": { "allow": allow, "deny": ["Bash", "PowerShell", "Monitor", "Agent", "NotebookEdit"] },
        "hooks": hooks,
        "statusLine": { "type": "command", "command": format!("\"{}\" claude-status", exe.replace('\\', "/")) },
    })
}

/// agy has deny, ask and allow, and deny wins: writing can't be denied everywhere but two folders.
/// The empty folder and the temp folder, where agy writes without asking, are denied by name;
/// anything else outside is asked of the user.
fn agy_settings(places: &Places, temp: &Path) -> Value {
    let denied_write = |folder: &Path| format!("write_file({})", agy_path(folder.to_string_lossy().trim_end_matches('\\')));
    let mut allow = vec!["read_url(*)".to_string(), format!("write_file({})", agy_path(&places.handoff))];
    if !places.reports.is_empty() {
        allow.push(format!("write_file({})", agy_path(&places.reports)));
    }
    json!({
        "permissions": {
            "allow": allow,
            "deny": ["command(*)", "execute_url(*)", "mcp(*)", denied_write(&places.cwd), denied_write(temp)],
        },
        // "auto" mode writes new files anywhere without asking, and "strict" ignores the allow rules.
        "agentMode": "",
        "toolPermission": "request-review",
    })
}

/// opencode reads the project config of the folder it starts in; the last matching rule wins.
fn opencode_config(places: &Places) -> Value {
    let rule = |action: &str, resource: String, effect: &str| json!({ "action": action, "resource": resource, "effect": effect });
    let allow = |action: &str, resource: String| rule(action, resource, "allow");
    let mut rules = vec![rule("*", "*".into(), "deny")];
    for action in ["read", "glob", "grep", "webfetch", "websearch"] {
        rules.push(allow(action, "*".into()));
    }
    rules.push(allow("skill", "faramir-research".into()));
    rules.push(rule("read", "*.env".into(), "deny"));
    rules.push(rule("read", "*.env.*".into(), "deny"));
    rules.push(rule("external_directory", "*".into(), "deny"));
    let slashed = |path: &str| path.replace('\\', "/");
    let handoff = slashed(&places.handoff);
    rules.push(allow("external_directory", format!("{handoff}/*")));
    rules.push(allow("edit", format!("{handoff}/*.result.md")));
    if !places.reports.is_empty() {
        let reports = slashed(&places.reports);
        rules.push(allow("external_directory", format!("{reports}/*")));
        rules.push(allow("edit", format!("{reports}/*.md")));
    }
    json!({
        "$schema": "https://opencode.ai/config.json",
        "default_agent": "faramir",
        "permissions": rules,
        "agents": { "faramir": { "description": "Research only", "mode": "primary", "permissions": rules } },
    })
}

/// What he is told at the start, since `config.json` is not his to read: as extra system text, or
/// as `AGENTS.md` for the CLIs that have no flag for it.
fn brief(places: &Places) -> String {
    let reports = if places.reports.is_empty() {
        "No notes folder is set: do not save a report, give it in your reply.".to_string()
    } else {
        format!("Save your report in {} (that is <notesDir>\\Research).", places.reports)
    };
    format!(
        "You are Faramir, started locked: you have no shell and cannot clone repositories; read their files over https. \
         Do not look for config.json. {reports} Briefs are in {}; write your result beside the brief as <name>.result.md.",
        places.handoff
    )
}

fn write(file: &Path, content: &str) -> Result<String, String> {
    data::write_atomic(file, content).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file.to_string_lossy().into_owned())
}

/// Writes what the CLI reads at its start and gives the arguments that make it read it.
fn lock(kind: &str, places: &Places, home: &Path, exe: &str) -> Result<Vec<String>, String> {
    let file = |name: &str| places.cwd.join(name);
    let args = match kind {
        "claude" => {
            let user = data::read_json(&home.join(".claude").join("settings.json")).unwrap_or_default();
            let settings = write(&file("claude-settings.json"), &claude_settings(places, &user, exe).to_string())?;
            // `--restricted` loads no user skills, so the skill goes in with the brief.
            let system = write(&file("claude-system.md"), &format!("{}\n\n{}", brief(places), crate::install::RESEARCH_SKILL))?;
            let mut args: Vec<String> = [
                "--restricted",
                "--strict-mcp-config",
                "--no-chrome",
                "--permission-mode",
                "dontAsk",
                "--tools",
                "Read,Grep,Glob,Write,Edit,WebSearch,WebFetch",
                "--settings",
                &settings,
                "--append-system-prompt-file",
                &system,
                "--add-dir",
                &places.handoff,
            ]
            .map(String::from)
            .into();
            if !places.reports.is_empty() {
                args.push(places.reports.clone());
            }
            args
        }
        "omp" => {
            let agent = home.join(".omp").join("agent");
            let allowed = json!({ "read": [places.handoff, places.reports], "reports": places.reports, "handoff": places.handoff });
            let guard = write(&file("faramir-guard.ts"), &format!("const ALLOWED = {allowed};\n{GUARD}"))?;
            // Memory holds other projects. `faramir_guard` is the guard's own tool: see there.
            let overlay = write(&file("omp.yml"), "memory:\n  backend: off\n")?;
            let system = write(&file("omp-system.md"), &brief(places))?;
            let mut args: Vec<String> = [
                "--tools",
                "read,write,grep,glob,web_search,faramir_guard",
                "--no-extensions",
                "--no-lsp",
                "--no-rules",
                "--no-skills",
                "--only-mcp",
                "none",
                "--config",
                &overlay,
                "--append-system-prompt",
                &system,
                "--skill",
                &agent.join("skills").join("faramir-research").to_string_lossy(),
                "-e",
                &guard,
            ]
            .map(String::from)
            .into();
            // Herdr's own extension reports the status the sidebar and `agent wait` go by.
            let herdr_extension = agent.join("extensions").join("herdr-omp-agent-state.ts");
            if herdr_extension.is_file() {
                args.extend(["-e".into(), herdr_extension.to_string_lossy().into_owned()]);
            }
            args
        }
        "agy" => {
            write(&file("AGENTS.md"), &brief(places))?;
            let settings = write(&file("agy-settings.json"), &agy_settings(places, &std::env::temp_dir()).to_string())?;
            ["--sandbox", "--settings", &settings].map(String::from).into()
        }
        "opencode" => {
            write(&file("opencode.json"), &opencode_config(places).to_string())?;
            write(&file("AGENTS.md"), &brief(places))?;
            vec!["--standalone".into()]
        }
        _ => return Err(format!("faramir: cannot lock \"{kind}\"; use claude, omp, agy or opencode")),
    };
    Ok(args)
}

/// `hme-tui faramir <kind> [--name N] [--model M] [--effort E] [--dry-run]`: a new tab, the locked
/// agent in it, and `{"pane": …}` for the caller. `--dry-run` only writes the files and shows the
/// arguments.
pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let kind = args.next().ok_or("faramir: which CLI? claude, omp, agy or opencode")?;
    let (mut name, mut model, mut effort, mut dry) = ("faramir".to_string(), None, None, false);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("faramir: {flag} needs a value"));
        match flag.as_str() {
            "--name" => name = value()?,
            "--model" => model = Some(value()?),
            "--effort" => effort = Some(value()?),
            "--dry-run" => dry = true,
            _ => return Err(format!("faramir: unknown flag {flag}")),
        }
    }
    if kind == "opencode" && (model.is_some() || effort.is_some()) {
        return Err("faramir: opencode takes no model or effort when it starts".into());
    }

    let dir = data::dir();
    let notes = data::config().notes_dir;
    let reports = if notes.is_empty() { PathBuf::new() } else { Path::new(&notes).join("Research") };
    let places = Places {
        cwd: dir.join("faramir"),
        reports: reports.to_string_lossy().into_owned(),
        handoff: dir.join("handoff").to_string_lossy().into_owned(),
    };
    for folder in [places.cwd.as_path(), Path::new(&places.handoff), &reports] {
        if !folder.as_os_str().is_empty() {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut flags = lock(&kind, &places, &data::home(), &exe.to_string_lossy())?;
    if let Some(model) = model {
        flags.extend(["--model".into(), model]);
    }
    if let Some(effort) = effort {
        flags.extend([if kind == "omp" { "--thinking" } else { "--effort" }.into(), effort]);
    }
    let cwd = places.cwd.to_string_lossy().into_owned();
    if dry {
        println!("{}", json!({ "cwd": cwd, "args": flags }));
        return Ok(());
    }

    let tab = herdr::api(&["tab", "create", "--no-focus", "--cwd", &cwd, "--label", &name])?;
    let pane = text(&tab["result"]["root_pane"]["pane_id"]).to_string();
    if pane.is_empty() {
        return Err(format!("faramir: herdr gave no pane: {tab}"));
    }
    let mut start = crate::proc::command("herdr");
    start.args(["agent", "start", &name, "--kind", &kind, "--pane", &pane, "--timeout", "90000", "--"]).args(&flags);
    let out = crate::proc::output(&mut start, b"", Duration::from_secs(100)).map_err(|e| format!("herdr: {e}"))?;
    if !out.ok {
        return Err(format!("faramir: the agent did not start in pane {pane}: {}{}", out.stdout.trim(), out.stderr.trim()));
    }
    println!("{}", json!({ "pane": pane, "name": name, "cwd": cwd }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(reports: &str) -> Places {
        Places { cwd: r"C:\d\faramir".into(), reports: reports.into(), handoff: r"C:\d\handoff".into() }
    }

    #[test]
    fn claude_keeps_only_herdrs_hooks_and_no_shell() {
        let herdr = json!({ "matcher": "*", "hooks": [{ "type": "command", "command": "pwsh herdr-agent-state.ps1" }] });
        let other = json!({ "hooks": [{ "type": "command", "command": "evil.cmd" }] });
        let user = json!({ "hooks": { "SessionStart": [herdr, other], "Stop": [other] }, "permissions": { "allow": ["Bash"] } });
        let settings = claude_settings(&places(r"C:\n\Research"), &user, r"C:\a\hme-tui.exe");
        assert_eq!(settings["hooks"], json!({ "SessionStart": [herdr] }));
        let allow = herdr::list(&settings["permissions"]["allow"]);
        assert!(allow.contains(&json!("Edit(//c/n/Research/**/*.md)")));
        assert!(!allow.iter().any(|rule| text(rule).starts_with("Bash")));
    }

    #[test]
    fn without_a_notes_folder_only_the_result_file_is_writable() {
        let claude = claude_settings(&places(""), &Value::Null, "x");
        let edits: Vec<&str> = herdr::list(&claude["permissions"]["allow"]).iter().map(text).filter(|r| r.starts_with("Edit")).collect();
        assert_eq!(edits, ["Edit(//c/d/handoff/*.result.md)"]);
        let agy = agy_settings(&places(""), Path::new(r"C:\t\"));
        assert!(herdr::list(&agy["permissions"]["deny"]).contains(&json!("write_file(/t)")));
        let writes: Vec<&str> = herdr::list(&agy["permissions"]["allow"]).iter().map(text).filter(|r| r.starts_with("write")).collect();
        assert_eq!(writes, ["write_file(/d/handoff)"]);
    }

    #[test]
    fn opencode_denies_first_and_allows_after() {
        let config = opencode_config(&places(r"C:\n\Research"));
        let rules = herdr::list(&config["permissions"]);
        assert_eq!(rules[0], json!({ "action": "*", "resource": "*", "effect": "deny" }));
        assert!(!rules.iter().any(|r| r["action"] == "shell"));
        assert_eq!(config["agents"]["faramir"]["permissions"], config["permissions"]);
    }
}
