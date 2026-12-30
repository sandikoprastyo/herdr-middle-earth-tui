//! `hme-tui doctor`: looks at everything the menu leans on and says how to fix what is off. It only
//! reads: nothing is written or started but version and sign-in checks, and no output of theirs,
//! no token and no .env line is ever printed.
use crate::brain::Brain;
use crate::figcraft;
use crate::herdr::{self, list, text};
use crate::install::{self, Paths};
use crate::{data, font, proc, wizard};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Long enough for a slow server; one behind a VPN that is off never answers.
const LIMIT: Duration = Duration::from_secs(20);
const HERDR_LEAST: (u32, u32, u32) = (0, 9, 3);
/// `git merge-tree --write-tree`, which the merge list needs.
const GIT_LEAST: (u32, u32, u32) = (2, 38, 0);
/// Words a shell runs itself.
const BUILTINS: [&str; 17] = ["cd", "echo", "exit", "export", "if", "for", "while", "test", "[", "[[", "true", "false", ":", ".", "source", "printf", "set"];

#[derive(Default)]
struct Report {
    problems: usize,
}

impl Report {
    fn ok(&mut self, what: impl std::fmt::Display) {
        println!("[ok]  {what}");
    }

    /// Fine to leave as it is.
    fn note(&mut self, what: impl std::fmt::Display, fix: impl std::fmt::Display) {
        println!("[--]  {what}\n      {}", t!("doctor.fix", fix = fix));
    }

    fn bad(&mut self, what: impl std::fmt::Display, fix: impl std::fmt::Display) {
        self.problems += 1;
        println!("[!!]  {what}\n      {}", t!("doctor.fix", fix = fix));
    }
}

/// Where Windows would look for a program typed without a folder, and the tools Git Bash adds,
/// which is what runs claude's hooks.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(root) = find("git", &dirs).as_deref().and_then(|git| git.parent()?.parent()) {
        dirs.extend([root.join("usr").join("bin"), root.join("mingw64").join("bin")]);
    }
    dirs
}

/// The file a program name or path stands for.
fn find(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let with_endings = |base: PathBuf| {
        std::iter::once(base.clone()).chain(["exe", "cmd", "bat", "com"].into_iter().map(move |end| {
            let mut name = base.as_os_str().to_os_string();
            name.push(format!(".{end}"));
            PathBuf::from(name)
        }))
    };
    if program.contains(['/', '\\']) {
        return with_endings(program.into()).find(|p| p.is_file());
    }
    dirs.iter().flat_map(|dir| with_endings(dir.join(program))).find(|p| p.is_file())
}

/// `%NAME%`, `$NAME`, `${NAME}` and `~` filled in; nothing when a name is unknown.
fn expand(word: &str, value: impl Fn(&str) -> Option<String>) -> Option<String> {
    let pattern = regex_lite::Regex::new(r"%(\w+)%|\$\{(\w+)\}|\$(\w+)|^~").expect("pattern");
    let mut out = String::new();
    let mut last = 0;
    for found in pattern.captures_iter(word) {
        let all = found.get(0).expect("match");
        let name = (1..=3).find_map(|i| found.get(i)).map_or("USERPROFILE", |m| m.as_str());
        out.push_str(&word[last..all.start()]);
        out.push_str(&value(if name == "HOME" { "USERPROFILE" } else { name })?);
        last = all.end();
    }
    out.push_str(&word[last..]);
    Some(out)
}

/// The program a hook's command line starts, when it can be told.
fn program_of(command: &str, value: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut rest = command.trim_start();
    loop {
        let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
        let word = match quote {
            Some(q) => rest[1..].split(q).next()?,
            None => rest.split([' ', '\t', ';', '&', '|', '\n']).next()?,
        };
        // `NAME=value program`: the program comes after.
        if quote.is_none() && word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
            rest = rest[word.len()..].trim_start();
            continue;
        }
        // PowerShell's "& 'x.exe'".
        if word.is_empty() && rest.starts_with("& ") {
            rest = rest[2..].trim_start();
            continue;
        }
        let word = expand(word, value)?;
        // Git Bash writes C:\ as /c/.
        let bytes = word.as_bytes();
        let word = match bytes {
            [b'/', drive, b'/', ..] if drive.is_ascii_alphabetic() => format!("{}:{}", *drive as char, &word[2..]),
            _ => word,
        };
        return (!word.is_empty()).then_some(word);
    }
}

/// Every command claude's settings run: (event, command).
fn hook_commands(settings: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (event, groups) in settings["hooks"].as_object().into_iter().flatten() {
        for hook in list(groups).iter().flat_map(|g| list(&g["hooks"])) {
            if hook["shell"] != "powershell" && !text(&hook["command"]).is_empty() {
                out.push((event.clone(), text(&hook["command"]).into()));
            }
        }
    }
    let status = text(&settings["statusLine"]["command"]);
    if !status.is_empty() {
        out.push(("statusLine".into(), status.into()));
    }
    out
}

/// The hooks whose program is nowhere to be found: (event, program).
fn missing_hooks(settings: &Value, dirs: &[PathBuf], value: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    hook_commands(settings)
        .into_iter()
        .filter_map(|(event, command)| Some((event, program_of(&command, &value)?)))
        // A path below the folder claude runs in can't be judged from here.
        .filter(|(_, program)| !BUILTINS.contains(&program.as_str()) && !(program.contains(['/', '\\']) && Path::new(program).is_relative()))
        .filter(|(_, program)| find(program, dirs).is_none())
        .collect()
}

/// (major, minor, patch) from the first such number in a `--version` line.
fn version(said: &str) -> Option<(u32, u32, u32)> {
    let found = regex_lite::Regex::new(r"(\d+)\.(\d+)\.(\d+)").expect("pattern").captures(said)?;
    Some((found[1].parse().ok()?, found[2].parse().ok()?, found[3].parse().ok()?))
}

fn run(program: &str, args: &[&str]) -> Option<proc::Output> {
    proc::output(proc::command(program).args(args).env("GH_PROMPT_DISABLED", "1"), b"", LIMIT).ok()
}

fn installed(report: &mut Report, name: &str, least: (u32, u32, u32), fix: &str) {
    let said = run(name, &["--version"]).filter(|o| o.ok).map(|o| o.stdout.lines().next().unwrap_or("").to_string());
    match said {
        None => report.bad(t!("doctor.missing", name = name), fix),
        Some(said) if version(&said).is_some_and(|v| v < least) => {
            report.bad(t!("doctor.old", name = said, least = format!("{}.{}.{}", least.0, least.1, least.2)), fix)
        }
        Some(said) => report.ok(said),
    }
}

/// A sign-in check that failed because the server did not answer says nothing about the sign-in.
fn unreachable(said: &str) -> bool {
    let said = said.to_lowercase();
    ["deadline exceeded", "timeout", "no such host", "dial tcp", "error connecting", "could not resolve"].iter().any(|w| said.contains(w))
}

/// What is wrong with one tool and how to fix it; nothing when it is there and signed in.
fn tool(name: &str, dirs: &[PathBuf], host: &str) -> Option<(String, String)> {
    if find(name, dirs).is_none() {
        return Some((t!("doctor.missing", name = name), t!("doctor.fixTool").into()));
    }
    let (args, login): (Vec<&str>, String) = match name {
        "gh" => (vec!["auth", "status"], "gh auth login".into()),
        "glab" if host.is_empty() => (vec!["auth", "status"], "glab auth login".into()),
        "glab" => (vec!["auth", "status", "--hostname", host], format!("glab auth login --hostname {host}")),
        // Its own message says which command signs in, or why the menu can't start it.
        _ => return Brain::named(name).check().err().map(|fail| (t!("doctor.notReady", name = name), fail.message)),
    };
    let out = run(name, &args);
    match out {
        Some(out) if out.ok => None,
        // Read to tell the two apart, never printed: it can show part of a token.
        Some(out) if out.timed_out || unreachable(&out.stderr) || unreachable(&out.stdout) => {
            Some((t!("doctor.unreachable", name = name), t!("doctor.fixNetwork").into()))
        }
        _ => Some((t!("doctor.signedOut", name = name), login)),
    }
}

/// The agent CLIs and the git hosts: there, and signed in. Only the chosen one is required.
fn tools(report: &mut Report, dirs: &[PathBuf]) {
    let now = data::config();
    let brain = Brain::chosen().name();
    // At once: each may take a while to answer.
    let found: Vec<_> = std::thread::scope(|s| {
        let jobs: Vec<_> = ["omp", "claude", "agy", "gh", "glab"].map(|name| (name, s.spawn(|| tool(name, dirs, &now.gitlab_host)))).into();
        jobs.into_iter().map(|(name, job)| (name, job.join().expect("tool check"))).collect()
    });
    for (name, wrong) in found {
        match wrong {
            None => report.ok(t!("doctor.signedIn", name = name)),
            Some((what, fix)) if name == brain || name == now.forge => report.bad(what, fix),
            Some((what, fix)) => report.note(what, fix),
        }
    }
    // opencode has no sign-in check the menu relies on: it is only looked for.
    if find("opencode", dirs).is_some() {
        report.ok(t!("doctor.agentThere", name = "opencode"));
    }
    if !wizard::AGENTS.iter().any(|a| find(a.name, dirs).is_some()) {
        report.bad(t!("doctor.noAgent"), t!("doctor.fixTool"));
    }
}

/// Each agent on `PATH` needs Herdr's integration (see `herdr::INTEGRATIONS`). Nothing is said
/// about an agent that is not installed.
fn integrations(report: &mut Report, dirs: &[PathBuf]) {
    let Some(status) = run("herdr", &["integration", "status"]).filter(|o| o.ok).map(|o| o.stdout) else { return };
    for (program, name) in herdr::INTEGRATIONS {
        if find(program, dirs).is_none() {
            continue;
        }
        match herdr::integration_state(&status, name) {
            Some(state) if herdr::integration_current(state) => report.ok(t!("doctor.integration", name = program)),
            Some(_) => report.bad(t!("doctor.noIntegration", name = program), format!("herdr integration install {name}")),
            None => {}
        }
    }
}

/// Only with FigCraft installed: which agents on `PATH` have its MCP server. Not having it is fine.
fn design(report: &mut Report, dirs: &[PathBuf]) {
    if figcraft::cli().is_none() {
        return;
    }
    let Ok(paths) = Paths::from_env() else { return };
    let places = figcraft::Places::from_env(&paths.home);
    for agent in figcraft::AGENTS.into_iter().filter(|a| find(a, dirs).is_some()) {
        match places.registered(agent) {
            Some(true) => report.ok(t!("doctor.figcraft", name = agent)),
            Some(false) => report.note(t!("doctor.noFigcraft", name = agent), t!("doctor.fixFigcraft")),
            None => {}
        }
    }
}

fn setup(report: &mut Report, paths: &Paths) {
    let reinstall = t!("doctor.fixInstall");

    let fonts = install::font_files(&paths.fonts());
    let registered = run("reg", &["query", install::FONT_KEY, "/v", &format!("{} (TrueType)", font::FAMILY)]).is_some_and(|o| o.ok);
    if !fonts.is_empty() && registered {
        report.ok(t!("doctor.font"));
    } else {
        report.bad(t!("doctor.noFont"), reinstall);
    }

    let terminals: Vec<String> = paths.terminal_settings().iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect();
    let profile = paths.fragment().join("middle-earth.json").exists() || terminals.iter().any(|s| s.contains(install::PROFILE));
    if profile {
        report.ok(t!("doctor.profile"));
    } else {
        report.bad(t!("doctor.noProfile"), reinstall);
    }
    if data::pixel_icons() && !terminals.iter().any(|s| s.contains(font::FAMILY)) {
        report.note(t!("doctor.noFallback", family = font::FAMILY), t!("doctor.fixFallback", family = font::FAMILY));
    }

    let app = paths.app();
    let linked = run("herdr", &["plugin", "list"]).is_some_and(|o| o.stdout.lines().any(|l| l.contains("middle-earth (") && l.contains(" enabled ")));
    if app.join(install::EXE).exists() && app.join("herdr-plugin.toml").exists() && linked {
        report.ok(t!("doctor.plugin"));
    } else {
        report.bad(t!("doctor.noPlugin"), reinstall);
    }

    let config = std::fs::read_to_string(&paths.config).unwrap_or_default();
    if !config.contains(&format!(r"middle-earth\app\{}", install::EXE)) {
        report.bad(t!("doctor.noConfig", file = paths.config.display()), reinstall);
    } else if !run("herdr", &["config", "check"]).is_some_and(|o| o.ok) {
        report.bad(t!("doctor.badConfig", file = paths.config.display()), "herdr config check");
    } else {
        report.ok(t!("doctor.config", file = paths.config.display()));
    }
    let settings = paths.data().join("config.json");
    if settings.exists() && !data::read_json(&settings).is_some_and(|v| v.is_object()) {
        report.bad(t!("setting.brokenConfig", file = settings.display()), t!("doctor.fixJson"));
    }
}

fn vpn(report: &mut Report) {
    let script = data::config().vpn_script;
    if script.is_empty() {
        report.ok(t!("doctor.noVpn"));
    } else if Path::new(&script).is_file() {
        // Looked at only, never run.
        report.ok(t!("doctor.vpn", file = script));
    } else {
        report.bad(t!("doctor.vpnGone", file = script), t!("doctor.fixVpn"));
    }
}

fn hooks(report: &mut Report, dirs: &[PathBuf]) {
    let mut checked = 0;
    let mut missing = 0;
    for name in ["settings.json", "settings.local.json"] {
        let file = data::home().join(".claude").join(name);
        if !file.exists() {
            continue;
        }
        let Some(settings) = data::read_json(&file) else {
            report.bad(t!("setting.brokenConfig", file = file.display()), t!("doctor.fixJson"));
            continue;
        };
        checked += hook_commands(&settings).len();
        for (event, program) in missing_hooks(&settings, dirs, |name| std::env::var(name).ok()) {
            missing += 1;
            report.bad(t!("doctor.hookGone", event = event, program = program), t!("doctor.fixHook", program = program, file = file.display()));
        }
    }
    if missing == 0 {
        report.ok(t!("doctor.hooks", count = checked));
    }
}

/// `hme-tui doctor`: false when something needs fixing.
pub fn check() -> bool {
    let mut report = Report::default();
    let dirs = search_dirs();

    installed(&mut report, "herdr", HERDR_LEAST, "https://herdr.dev");
    if herdr::agents().is_err() {
        report.note(t!("doctor.noServer"), t!("doctor.fixServer"));
    }
    installed(&mut report, "git", GIT_LEAST, "winget install --id Git.Git -e");
    tools(&mut report, &dirs);
    integrations(&mut report, &dirs);
    design(&mut report, &dirs);
    match Paths::from_env() {
        Ok(paths) => setup(&mut report, &paths),
        Err(error) => report.bad(error, t!("doctor.fixInstall")),
    }
    vpn(&mut report);
    hooks(&mut report, &dirs);

    println!("\n{}", if report.problems == 0 { t!("doctor.allGood").into() } else { t!("doctor.problems", count = report.problems) });
    report.problems == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn env(name: &str) -> Option<String> {
        match name {
            "USERPROFILE" => Some(r"C:\Users\x".into()),
            _ => None,
        }
    }

    #[test]
    fn reads_the_program_a_hook_starts() {
        let of = |command: &str| program_of(command, env);
        assert_eq!(of("node \"C:/a b/statusline.js\""), Some("node".into()));
        assert_eq!(of("\"C:/Program Files/x.exe\" --y"), Some("C:/Program Files/x.exe".into()));
        assert_eq!(of("TOKEN=abc DEBUG=1 jq ."), Some("jq".into()));
        assert_eq!(of("$HOME/bin/hook.sh a"), Some(r"C:\Users\x/bin/hook.sh".into()));
        assert_eq!(of("%USERPROFILE%\\h.cmd"), Some(r"C:\Users\x\h.cmd".into()));
        assert_eq!(of("/c/tools/h.exe"), Some("c:/tools/h.exe".into()));
        assert_eq!(of("\"$CLAUDE_PROJECT_DIR\"/hook.sh"), None);
    }

    #[test]
    fn names_only_hooks_whose_program_is_nowhere() {
        let dir = std::env::temp_dir().join(format!("hme-doctor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("here.cmd"), "").unwrap();
        let hook = |command: &str| json!({ "type": "command", "command": command });
        let settings = json!({
            "hooks": { "Stop": [{ "hooks": [hook("here --x"), hook("echo done"), hook("./local.sh"), hook("gone-tool --token=s3cret")] }] },
            "statusLine": { "command": "C:/nowhere/line.exe" }
        });
        let missing = missing_hooks(&settings, std::slice::from_ref(&dir), env);
        assert_eq!(missing, [("Stop".into(), "gone-tool".into()), ("statusLine".into(), "C:/nowhere/line.exe".into())]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unreachable_server_is_not_a_missing_sign_in() {
        assert!(unreachable("x gitlab.example: API call failed: context deadline exceeded"));
        assert!(!unreachable("x gitlab.example: api call failed: GET: 401 Unauthorized"));
    }

    #[test]
    fn compares_versions_as_numbers() {
        assert!(version("herdr 0.10.0").unwrap() > HERDR_LEAST);
        assert!(version("git version 2.9.1.windows.1").unwrap() < GIT_LEAST);
        assert_eq!(version("none"), None);
    }
}
