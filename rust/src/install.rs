//! `hme-tui install` and `hme-tui uninstall`. Everything the installer needs is inside the binary.
//! Running it again is safe: notes, settings and tokens are never overwritten, and a file of
//! yours is backed up before it changes.
use crate::brain::Brain;
use crate::figcraft;
use crate::herdr::{self, list, text};
use crate::wizard::{self, Door, Wanted, found};
use crate::{data, font, pet, proc, songs};
use regex_lite::Regex;
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const THEME: &str = include_str!("../../assets/config.toml");
const BACKDROP: &[u8] = include_bytes!("../../assets/backdrop.png");
const SOUNDS: [(&str, &[u8]); 2] = [
    ("done-alert.mp3", include_bytes!("../../assets/done-alert.mp3")),
    ("needs-you.mp3", include_bytes!("../../assets/needs-you.mp3")),
];
pub const PROFILE: &str = "Herdr Middle-earth";
pub const EXE: &str = "hme-tui.exe";
/// The program's name up to 1.1.1.
const OLD_EXE: &str = "menu.exe";
const OMP_GANDALF: &str = include_str!("../../extras/omp/commands/gandalf.md");
/// Faramir's research skill: the same file for every agent that reads skills.
pub const RESEARCH_SKILL: &str = include_str!("../../extras/skills/faramir-research/SKILL.md");
/// The slash commands and skills of extras/, each with its place under the user's profile folder.
const COMMANDS: [(&str, &str); 10] = [
    (r".claude\commands\gandalf.md", include_str!("../../extras/claude/commands/gandalf.md")),
    (r".claude\commands\task.md", include_str!("../../extras/claude/commands/task.md")),
    (r".omp\agent\commands\gandalf.md", OMP_GANDALF),
    (r".omp\agent\commands\task.md", include_str!("../../extras/omp/commands/task.md")),
    (r".omp\agent\extensions\fellowship.ts", include_str!("../../extras/omp/extensions/fellowship.ts")),
    // opencode takes omp's file as it is.
    (r".config\opencode\commands\gandalf.md", OMP_GANDALF),
    (r".claude\skills\faramir-research\SKILL.md", RESEARCH_SKILL),
    (r".omp\agent\skills\faramir-research\SKILL.md", RESEARCH_SKILL),
    (r".config\opencode\skills\faramir-research\SKILL.md", RESEARCH_SKILL),
    (r".gemini\antigravity-cli\skills\faramir-research\SKILL.md", RESEARCH_SKILL),
];
/// agy has no command files: a skill is its slash command. Made from omp's text, so they can't drift.
const AGY_SKILL: &str = r".gemini\antigravity-cli\skills\gandalf\SKILL.md";

fn agy_gandalf() -> String {
    // Past the two `---` fences of the frontmatter.
    let body = OMP_GANDALF.splitn(3, "---").nth(2).unwrap_or_default();
    let body = body.replace("$ARGUMENTS", "the text after `/gandalf` in the user's message");
    format!("---\nname: gandalf\ndescription: Only when the user types /gandalf. Don't use for any other request.\n---{body}")
}

/// Every command and skill file with what it holds.
fn commands() -> impl Iterator<Item = (&'static str, Cow<'static, str>)> {
    COMMANDS.into_iter().map(|(name, content)| (name, Cow::Borrowed(content))).chain([(AGY_SKILL, Cow::Owned(agy_gandalf()))])
}
/// What earlier versions put in app/ and beside the data.
const OLD_APP: &[&str] = &[
    "cast.ts", "changes.ts", "clickup.ts", "config.ts", "conflicts.ts", "daily.md", "eye.ts", "fellowship.ts", "font.ts", "forge.ts", "gandalf.ts", "i18n.ts", "icons.ts",
    "jira.ts", "lore.json", "lore.ts", "music.ts", "package.json", "player.ps1", "prompts.json", "rail.ts", "sessions.ts", "settings.ts", "songs.json", "sprite.ts",
    "sprites", "status.ts", "summary.ts", "text.json", "toast.ps1", "toast.ts", "tracker.ts", "types.ts", "wiki.ts", "wikipage.ts",
];
const OLD_DATA: &[&str] = &["clickup.js", "gitlab.js", "herdr-plugin.toml", "rail.js", "status.js", "gandalf.js", "summary.js", "changes.js"];

pub struct Paths {
    pub appdata: PathBuf,
    pub local: PathBuf,
    /// Herdr's config.toml, which HERDR_CONFIG_PATH may move.
    pub config: PathBuf,
    /// The user's profile folder, where the agents look for commands.
    pub home: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Self, String> {
        let dir = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()).ok_or_else(|| t!("install.noFolder", name = name));
        let (appdata, local) = (dir("APPDATA")?, dir("LOCALAPPDATA")?);
        let config = std::env::var_os("HERDR_CONFIG_PATH").map_or_else(|| appdata.join("herdr").join("config.toml"), PathBuf::from);
        Ok(Paths { appdata, local, config, home: dir("USERPROFILE")? })
    }

    fn herdr(&self) -> PathBuf {
        self.appdata.join("herdr")
    }

    pub fn data(&self) -> PathBuf {
        self.herdr().join("middle-earth")
    }

    pub fn app(&self) -> PathBuf {
        self.data().join("app")
    }

    pub fn fonts(&self) -> PathBuf {
        self.local.join("Microsoft").join("Windows").join("Fonts")
    }

    pub fn terminal_settings(&self) -> Vec<PathBuf> {
        ["Microsoft.WindowsTerminal_8wekyb3d8bbwe", "Microsoft.WindowsTerminalPreview_8wekyb3d8bbwe"]
            .iter()
            .map(|package| self.local.join("Packages").join(package).join("LocalState").join("settings.json"))
            .filter(|file| file.exists())
            .collect()
    }

    pub fn fragment(&self) -> PathBuf {
        self.local.join("Microsoft").join("Windows Terminal").join("Fragments").join("MiddleEarth")
    }
}

#[derive(Clone, Copy)]
pub struct Options {
    /// Off: write and remove files only, leave the Herdr server alone.
    pub herdr: bool,
    /// Off: don't register the icon font with Windows (the one step that writes the registry).
    pub font: bool,
}

/// True for a copy of the program that is not the installed one: a download opened by a
/// double click, or typed without a command. It has no menu to show, only an install to offer.
pub fn not_installed() -> bool {
    let same = |a: &Path, b: &Path| matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b);
    match (Paths::from_env(), std::env::current_exe()) {
        (Ok(paths), Ok(exe)) => !exe.parent().is_some_and(|dir| same(dir, &paths.app())),
        _ => false,
    }
}

/// A double click: a menu to install, or to hand the install to an agent CLI. Waits before
/// returning so the window stays readable.
pub fn welcome() -> Result<(), String> {
    // No console (a pipe, a script) means no consent.
    if !wizard::interactive() {
        say(t!("install.usage"));
        return Ok(());
    }
    wizard::banner();
    match wizard::front_door() {
        Door::Install => {
            if let Err(error) = run(false, std::iter::empty()) {
                say(error);
            }
        }
        Door::Helper => wizard::hand_over(&std::env::current_exe().map_err(|e| e.to_string())?),
        Door::Quit => return Ok(()),
    }
    say(t!("install.close"));
    let _ = std::io::stdin().read_line(&mut String::new());
    Ok(())
}

/// `hme-tui install|uninstall`, see `install.usage`. An unknown argument changes nothing.
pub fn run(uninstall: bool, mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let mut options = Options { herdr: true, font: true };
    let mut wanted = Wanted::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--no-herdr" => options.herdr = false,
            "--no-font" => options.font = false,
            "--yes" if !uninstall => wanted.yes = true,
            flag if !uninstall && args.next().is_some_and(|value| wanted.flag(flag, &value)) => {}
            _ => return Err(t!("install.usage").into()),
        }
    }
    let paths = Paths::from_env()?;
    if uninstall {
        let _lock = lock(&paths.data())?;
        return self::uninstall(&paths, options);
    }
    // Menus for what the flags left open; with everything given, or no console, none.
    let ask = wizard::interactive() && !wanted.complete();
    if ask && !wizard::ask(&mut wanted, options.herdr) {
        return Err(t!("wizard.cancelled").into());
    }
    wizard::provide(&wanted, options.herdr, ask)?;
    // Taken once the questions are answered, so a wizard left open holds nothing up.
    let lock = lock(&paths.data())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    install(&paths, options, &exe)?;
    save_choices(&paths, &wanted)?;
    drop(lock);
    // After saving, so it names the brain just chosen.
    let brain = Brain::chosen().name();
    if !found(brain) {
        // opencode can't be one, so someone with only that is told what Gandalf needs.
        let only_opencode = !wanted.agents.is_empty() && wanted.agents.iter().all(|a| a.name == "opencode");
        say(if only_opencode { t!("wizard.noBrain").to_string() } else { t!("install.brain", program = brain) });
    }
    if options.herdr {
        offer_integrations(&wanted);
    }
    offer_figcraft(&paths, &wanted);
    wizard::next_steps(&wanted);
    Ok(())
}

/// Held while files are installed or removed: a second install or uninstall, the updater's
/// included, waits. Not update.lock, which 1.6.4's updater holds while this program installs.
fn lock(data: &Path) -> Result<std::fs::File, String> {
    std::fs::create_dir_all(data).map_err(at(data))?;
    let file = data.join("install.lock");
    let lock = std::fs::File::options().write(true).create(true).truncate(false).open(&file).map_err(at(&file))?;
    lock.lock().map_err(at(&file))?;
    Ok(lock)
}

/// Writes what was chosen into the menu's settings, leaving the rest as it was.
fn save_choices(paths: &Paths, wanted: &Wanted) -> Result<(), String> {
    let mut patch = Map::new();
    let mut set = |key: &str, value: Option<&str>| {
        if let Some(value) = value {
            patch.insert(key.into(), json!(value));
        }
    };
    set("language", wanted.language);
    set("forge", wanted.forge.map(|f| f.name).or(wanted.no_forge.then_some("none")));
    set("kanban", wanted.kanban);
    // Gandalf keeps the brain chosen before when it is among these; opencode can't be one.
    let brains: Vec<&str> = wanted.agents.iter().map(|a| a.name).filter(|n| Brain::named(n).name() == *n && found(n)).collect();
    let now = data::config().brain;
    set("brain", brains.iter().find(|b| **b == now).or(brains.first()).copied());
    if patch.is_empty() {
        return Ok(());
    }
    data::save_to(&paths.data().join("config.json"), Value::Object(patch))
}

/// Asks about each agent on `PATH` whose Herdr integration is missing or old, and installs it
/// only on a typed yes, or with `--yes`. When agents were chosen, only those.
fn offer_integrations(wanted: &Wanted) {
    if !wanted.yes && !wizard::interactive() {
        return;
    }
    let Ok(status) = herdr::run(&["integration", "status"]) else { return };
    for (program, name) in herdr::INTEGRATIONS {
        let left_out = !wanted.agents.is_empty() && !wanted.agents.iter().any(|a| a.name == program);
        if left_out || herdr::integration_state(&status, name).is_none_or(herdr::integration_current) || !found(program) {
            continue;
        }
        let command = format!("herdr integration install {name}");
        if !wanted.yes {
            say(t!("install.integration", program = program, command = command));
            let mut answer = String::new();
            if std::io::stdin().read_line(&mut answer).is_err() || !yes(&answer) {
                continue;
            }
        }
        match herdr::run(&["integration", "install", name]) {
            Ok(_) => say(t!("install.integrationDone", program = program)),
            Err(error) => say(t!("install.integrationFailed", program = program, error = error, command = command)),
        }
    }
}

/// With FigCraft installed, offers each chosen agent its MCP server, only on a typed yes or with
/// `--yes`. Silent without FigCraft, and for an agent that already has a `figcraft` server.
fn offer_figcraft(paths: &Paths, wanted: &Wanted) {
    if !wanted.yes && !wizard::interactive() {
        return;
    }
    let Some(cli) = figcraft::cli() else { return };
    let (places, dirs) = (figcraft::Places::from_env(&paths.home), figcraft::search_dirs());
    let mut folder = None;
    for agent in figcraft::AGENTS {
        let left_out = !wanted.agents.is_empty() && !wanted.agents.iter().any(|a| a.name == agent);
        let Some(program) = proc::find_in(agent, &dirs) else { continue };
        if left_out || places.registered(agent) != Some(false) {
            continue;
        }
        if !wanted.yes {
            say(t!("install.figcraft", program = agent));
            let mut answer = String::new();
            if std::io::stdin().read_line(&mut answer).is_err() || !yes(&answer) {
                continue;
            }
        }
        let folder = folder.get_or_insert_with(|| figcraft::agent_folder(&paths.home));
        match figcraft::register(agent, &places, &cli, folder, |args| checked(Command::new(&program).args(args))) {
            Ok(copies) => {
                say(t!("install.figcraftDone", program = agent, folder = folder.display()));
                for copy in copies {
                    say(t!("install.figcraftBackup", file = copy.display()));
                }
            }
            Err(error) => say(t!("install.figcraftFailed", program = agent, error = error)),
        }
    }
}

fn yes(answer: &str) -> bool {
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes" | "ya")
}

fn say(text: impl std::fmt::Display) {
    wizard::say(text);
}

fn at(path: &Path) -> impl Fn(std::io::Error) -> String {
    move |error| format!("{}: {error}", path.display())
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        // Not text we can read: stop rather than replace it.
        Err(error) => Err(at(path)(error)),
    }
}

/// Writes only when the content differs: a file in use and unchanged is left alone.
fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(at(dir))?;
    }
    data::write_atomic(path, bytes).map_err(at(path))
}

fn stamp() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Copies the file aside as `<name>.bak-<time>` before it is changed.
pub fn backup(path: &Path) -> Result<PathBuf, String> {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".bak-{}", stamp()));
    let copy = PathBuf::from(name);
    std::fs::copy(path, &copy).map_err(at(path))?;
    Ok(copy)
}

/// A running program can't be overwritten, but it can be renamed out of the way.
fn place_exe(from: &Path, app: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(app).map_err(at(app))?;
    // Copies set aside earlier go once nothing runs them.
    for entry in std::fs::read_dir(app).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if [EXE, OLD_EXE].iter().any(|exe| name.strip_prefix(exe).is_some_and(|rest| rest.starts_with(".old-"))) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let to = app.join(EXE);
    let bytes = std::fs::read(from).map_err(at(from))?;
    if std::fs::read(&to).is_ok_and(|old| old == bytes) {
        return Ok(to);
    }
    // Written in full beside it first: a full disk or an antivirus leaves the old program in place.
    let fresh = app.join(format!("{EXE}.new"));
    std::fs::write(&fresh, bytes).map_err(at(&fresh))?;
    let aside = to.exists().then(|| app.join(format!("{EXE}.old-{}", stamp())));
    if let Some(aside) = &aside {
        std::fs::rename(&to, aside).map_err(at(&to))?;
    }
    if let Err(error) = std::fs::rename(&fresh, &to) {
        if let Some(aside) = &aside {
            let _ = std::fs::rename(aside, &to);
        }
        let _ = std::fs::remove_file(&fresh);
        return Err(at(&to)(error));
    }
    Ok(to)
}

/// Takes the program under its old name away, so nothing keeps running the old version by mistake.
/// One that is still running can't be deleted: it is renamed, and goes with the next install.
/// True when there was one.
fn retire_old_exe(app: &Path) -> Result<bool, String> {
    let old = app.join(OLD_EXE);
    if !old.exists() {
        return Ok(false);
    }
    if std::fs::remove_file(&old).is_err() {
        std::fs::rename(&old, app.join(format!("{OLD_EXE}.old-{}", stamp()))).map_err(at(&old))?;
    }
    Ok(true)
}

fn plugin_manifest(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('\\', "/");
    let command = |args: &[&str]| json!(std::iter::once(exe.as_str()).chain(args.iter().copied()).collect::<Vec<_>>()).to_string();
    format!(
        r#"id = "middle-earth"
name = "Middle-earth menu"
version = "1.0.1"
min_herdr_version = "0.9.3"
platforms = ["windows"]

[[panes]]
id = "rail"
title = "menu"
placement = "split"
command = {rail}

[[panes]]
id = "wiki"
title = "wiki"
placement = "tab"
command = {wiki}

[[actions]]
id = "toggle"
title = "Menu: toggle"
contexts = ["pane", "workspace"]
command = {toggle}

[[events]]
on = "tab.created"
command = {ensure}
"#,
        rail = command(&[]),
        wiki = command(&["wiki"]),
        toggle = command(&["--toggle"]),
        ensure = command(&["--ensure"]),
    )
}

/// The tables of config.toml Middle-earth sets; keys, terminal and the rest stay yours.
fn ours(table: &str) -> bool {
    Regex::new(r"^(theme(\.custom.*)?|ui|ui\.sidebar.*|ui\.sound|ui\.toast.*)$").expect("pattern").is_match(table)
}

/// A command an older version wrote: Node running a file of ours.
fn old_command() -> Regex {
    Regex::new(r"(?i)\bnode(\.exe)?\b.*middle-earth").expect("pattern")
}

/// What the lines so far leave open: arrays, and a string written over several lines.
#[derive(Default)]
struct Open {
    depth: i32,
    /// The quote that ends the string we are in.
    quote: Option<&'static str>,
}

impl Open {
    fn nothing(&self) -> bool {
        self.depth == 0 && self.quote.is_none()
    }

    fn scan(&mut self, line: &str) {
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            let mut length = c.len_utf8();
            match self.quote {
                // Only strings in double quotes have escapes.
                Some(quote) if c == '\\' && quote.starts_with('"') => length += rest[1..].chars().next().map_or(0, char::len_utf8),
                Some(quote) if rest.starts_with(quote) => {
                    // A long string may end in quotes of its own, written just before the closing three.
                    length = if quote.len() == 3 { rest.len() - rest.trim_start_matches(c).len() } else { 1 };
                    self.quote = None;
                }
                Some(_) => {}
                None => match c {
                    '"' | '\'' => {
                        let long = if c == '"' { "\"\"\"" } else { "'''" };
                        let quote = if rest.starts_with(long) { long } else { &long[..1] };
                        (self.quote, length) = (Some(quote), quote.len());
                    }
                    '#' => break,
                    '[' => self.depth += 1,
                    ']' => self.depth -= 1,
                    _ => {}
                },
            }
            rest = &rest[length..];
        }
        self.depth = self.depth.max(0);
        if self.quote.is_some_and(|quote| quote.len() == 1) {
            self.quote = None;
        }
    }
}

/// config.toml split into what stands above the first table and the tables that are not ours.
fn others(current: &str) -> (String, Vec<String>) {
    // Any table header TOML allows: spaces inside, quoted keys.
    const KEY: &str = r#"(?:[\w-]+|"(?:[^"\\]|\\.)*"|'[^']*')"#;
    let header = Regex::new(&format!(r"^\s*\[\[?\s*({KEY}(?:\s*\.\s*{KEY})*)\s*\]\]?\s*(#.*)?$")).expect("pattern");
    let key = Regex::new(KEY).expect("pattern");
    let mut preamble = String::new();
    let mut blocks: Vec<(String, String)> = Vec::new();
    // `ui.x = …` above the first table is a key of `[ui]` too: left there beside ours, the file
    // would define the table twice.
    let dotted = Regex::new(r#"^\s*(ui|theme|"ui"|"theme"|'ui'|'theme')\s*[.=]"#).expect("pattern");
    // Inside an array or a string written over several lines, a line in brackets is a value.
    let mut open = Open::default();
    let mut dropping = false;
    for line in current.lines() {
        let top = open.nothing();
        if let Some(found) = header.captures(line).filter(|_| top) {
            let name: Vec<&str> = key
                .find_iter(&found[1])
                .map(|k| k.as_str())
                // `["ui"]` is `[ui]`; `["a.b"]` is one key, not a table inside `a`.
                .map(|k| if k.contains('.') { k } else { k.trim_matches(['"', '\'']) })
                .collect();
            blocks.push((name.join("."), String::new()));
        } else {
            if top {
                dropping = blocks.is_empty() && dotted.is_match(line);
            }
            open.scan(line);
        }
        // Our own heading comment goes with our tables.
        if (dropping && blocks.is_empty()) || (top && line.starts_with("# Middle-earth")) {
            continue;
        }
        let block = blocks.last_mut().map_or(&mut preamble, |b| &mut b.1);
        block.push_str(line);
        block.push('\n');
    }
    let old = old_command();
    let kept = blocks
        .into_iter()
        .filter(|(name, body)| match name.as_str() {
            "keys.command" => !body.contains("middle-earth.toggle") && !old.is_match(body),
            _ => !ours(name),
        })
        .map(|(_, body)| body.trim().to_string())
        .collect();
    (preamble.trim().to_string(), kept)
}

fn joined(parts: impl IntoIterator<Item = String>) -> String {
    let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { String::new() } else { format!("{}\n", parts.join("\n\n")) }
}

fn themed(current: &str) -> String {
    let (mut preamble, kept) = others(current);
    if !Regex::new(r"(?m)^onboarding\s*=").expect("pattern").is_match(&preamble) {
        preamble = format!("onboarding = false\n{preamble}").trim().to_string();
    }
    joined(std::iter::once(preamble).chain(kept).chain([THEME.replace("\r\n", "\n").trim().to_string()]))
}

fn unthemed(current: &str) -> String {
    let (preamble, kept) = others(current);
    joined(std::iter::once(preamble).chain(kept))
}

/// Applies `change` to config.toml, keeping a backup of the one it replaces. A result that
/// `accepts` turns down is not written, unless it turns down the file as it is now as well.
fn edit_config(file: &Path, change: fn(&str) -> String, accepts: impl Fn(&str) -> bool) -> Result<Option<PathBuf>, String> {
    let current = read_text(file)?.unwrap_or_default();
    let current = current.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let next = change(&current);
    if next == current {
        return Ok(None);
    }
    if !accepts(&next) && accepts(&current) {
        return Err(t!("install.configRejected", file = file.display()));
    }
    let copy = (!current.is_empty()).then(|| backup(file)).transpose()?;
    put(file, next.as_bytes())?;
    Ok(copy)
}

/// What Herdr itself says about `text` as its config.toml. A Herdr without `config check` turns
/// down every text, which `edit_config` takes as no verdict.
fn herdr_accepts(text: &str) -> bool {
    let file = std::env::temp_dir().join(format!("hme-config-{}-{}.toml", std::process::id(), stamp()));
    if std::fs::write(&file, text).is_err() {
        return false;
    }
    let program = std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".into());
    let done = proc::output(proc::command(&program).args(["config", "check"]).env("HERDR_CONFIG_PATH", &file), b"", Duration::from_secs(20));
    let _ = std::fs::remove_file(&file);
    done.is_ok_and(|out| out.ok)
}

/// The installed font with exactly this content, or a new name for it: a font in use can't be
/// overwritten.
fn write_font(dir: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let same = font_files(dir).into_iter().find(|file| std::fs::read(file).is_ok_and(|old| old == bytes));
    if let Some(file) = same {
        return Ok(file);
    }
    // FNV-1a: only has to tell one build of the font from another.
    let hash = bytes.iter().fold(0x811c_9dc5u32, |hash, b| (hash ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    let file = dir.join(format!("middle-earth-icons-{hash:08x}.ttf"));
    put(&file, bytes)?;
    Ok(file)
}

pub fn font_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("middle-earth-icons-") && n.ends_with(".ttf")))
        .collect()
}

pub const FONT_KEY: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts";

/// Adds or removes the font for running programs, then tells them the fonts changed.
fn announce_font(call: &str, file: &Path) -> Result<(), String> {
    let script = format!(
        "Add-Type -Name F -Namespace M -MemberDefinition '[DllImport(\"gdi32.dll\")]public static extern int {call}([MarshalAs(UnmanagedType.LPWStr)]string p);[DllImport(\"user32.dll\")]public static extern bool PostMessage(System.IntPtr h,uint m,System.IntPtr w,System.IntPtr l);'; [void][M.F]::{call}({}); [void][M.F]::PostMessage([IntPtr]0xffff, 0x1D, [IntPtr]::Zero, [IntPtr]::Zero)",
        proc::quote(&file.to_string_lossy())
    );
    checked(proc::command("powershell").args(["-NoProfile", "-Command", &script]))
}

fn checked(command: &mut Command) -> Result<(), String> {
    let name = Path::new(command.get_program()).file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let out = proc::output(command, b"", Duration::from_secs(60)).map_err(|e| format!("{name}: {e}"))?;
    if out.ok { Ok(()) } else { Err(format!("{name}: {}", out.stderr.trim())) }
}

fn register_font(file: &Path) -> Result<(), String> {
    let name = format!("{} (TrueType)", font::FAMILY);
    checked(proc::command("reg").args(["add", FONT_KEY, "/v", &name, "/t", "REG_SZ", "/d"]).arg(file).arg("/f"))?;
    announce_font("AddFontResourceW", file)
}

/// Every font setting of a Windows Terminal settings file: the defaults first, then each profile.
fn each_profile(settings: &mut Value, mut change: impl FnMut(&mut Map<String, Value>, bool)) {
    let Some(root) = settings.as_object_mut() else { return };
    let profiles = root.entry("profiles").or_insert_with(|| json!({}));
    // Very old settings files have a plain list here.
    let (defaults, profiles) = match profiles {
        Value::Array(profiles) => (None, Some(profiles)),
        Value::Object(profiles) => {
            profiles.entry("defaults").or_insert_with(|| json!({}));
            let mut defaults = None;
            let mut rest = None;
            for (key, value) in profiles.iter_mut() {
                match (key.as_str(), value) {
                    ("defaults", Value::Object(value)) => defaults = Some(value),
                    ("list", Value::Array(value)) => rest = Some(value),
                    _ => {}
                }
            }
            (defaults, rest)
        }
        _ => return,
    };
    if let Some(defaults) = defaults {
        change(defaults, true);
    }
    for profile in profiles.into_iter().flatten().filter_map(Value::as_object_mut) {
        change(profile, false);
    }
}

fn face_of(profile: &Map<String, Value>) -> Option<String> {
    profile.get("font").and_then(|font| font["face"].as_str()).filter(|face| !face.is_empty()).map(String::from)
}

/// Names the icon font behind each profile's own font, so every tab can draw it.
fn add_fallback(settings: &mut Value) {
    each_profile(settings, |profile, default| {
        let face = face_of(profile);
        if !default && face.is_none() {
            return;
        }
        let face = face.unwrap_or_else(|| "Cascadia Mono".into());
        if !face.contains(font::FAMILY) {
            let font = profile.entry("font").or_insert_with(|| json!({}));
            if let Some(font) = font.as_object_mut() {
                font.insert("face".into(), json!(format!("{face}, {}", font::FAMILY)));
            }
        }
    });
}

fn remove_fallback(settings: &mut Value) {
    each_profile(settings, |profile, _| {
        let Some(face) = face_of(profile).filter(|face| face.contains(font::FAMILY)) else { return };
        let kept: Vec<&str> = face.split(',').map(str::trim).filter(|name| *name != font::FAMILY).collect();
        let Some(font) = profile.get_mut("font").and_then(Value::as_object_mut) else { return };
        if kept.is_empty() {
            font.remove("face");
        } else {
            font.insert("face".into(), json!(kept.join(", ")));
        }
    });
}

/// Applies `change` to one settings file. False when it can't be read as JSON (comments, say).
fn edit_terminal(file: &Path, change: fn(&mut Value)) -> Result<bool, String> {
    let Some(content) = read_text(file)? else { return Ok(false) };
    let Ok(before) = serde_json::from_str::<Value>(content.trim_start_matches('\u{feff}')) else { return Ok(false) };
    let mut settings = before.clone();
    change(&mut settings);
    if settings != before {
        let mut out = Vec::new();
        let format = serde_json::ser::PrettyFormatter::with_indent(b"    ");
        serde::Serialize::serialize(&settings, &mut serde_json::Serializer::with_formatter(&mut out, format)).map_err(|e| e.to_string())?;
        out.push(b'\n');
        backup(file)?;
        put(file, &out)?;
    }
    Ok(true)
}

/// A profile with the backdrop, as a fragment Windows Terminal picks up by itself.
fn fragment(data: &Path) -> String {
    let colors = [
        "#302823", "#d9502e", "#8fa05a", "#e0a640", "#7a8fb0", "#b07a9a", "#6aa8a0", "#d8cbb8", "#6e6058", "#f0663a", "#a8b86a", "#f5c255", "#93a8c8", "#c890b0", "#82c0b8", "#f4ead8",
    ];
    let mut scheme = Map::new();
    for (key, value) in [("name", "Mordor"), ("background", "#120e0d"), ("foreground", "#e4d6c2"), ("cursorColor", "#f07a3a"), ("selectionBackground", "#38251b")] {
        scheme.insert(key.into(), json!(value));
    }
    for (i, name) in ["black", "red", "green", "yellow", "blue", "purple", "cyan", "white"].into_iter().enumerate() {
        scheme.insert(name.into(), json!(colors[i]));
        scheme.insert(format!("bright{}{}", name[..1].to_uppercase(), &name[1..]), json!(colors[i + 8]));
    }
    let profile = json!({
        "guid": "{7d1f4c2a-9b3e-4f6a-8c51-2e0a6b9d4f13}", "name": PROFILE,
        "commandline": "%LOCALAPPDATA%\\Programs\\Herdr\\bin\\herdr.exe", "startingDirectory": "%USERPROFILE%",
        "colorScheme": "Mordor", "font": { "size": 10 }, "padding": "6, 4", "opacity": 90,
        "backgroundImage": data.join("backdrop.png"), "backgroundImageOpacity": 0.15, "backgroundImageStretchMode": "uniformToFill",
    });
    serde_json::to_string_pretty(&json!({ "schemes": [scheme], "profiles": [profile] })).unwrap_or_default()
}

fn menu_panes() -> Result<(Vec<String>, Vec<String>), String> {
    let reply = herdr::api(&["pane", "list"])?;
    let (mut menus, mut rest) = (Vec::new(), Vec::new());
    for pane in list(&reply["panes"]) {
        let id = text(&pane["pane_id"]).to_string();
        if text(&pane["label"]) == herdr::LABEL { menus.push(id) } else { rest.push(id) }
    }
    Ok((menus, rest))
}

/// Links the plugin and reopens menus so they run the new program.
fn restart(app: &Path, exe: &Path) -> Result<(), String> {
    let _ = herdr::run(&["plugin", "unlink", "middle-earth"]);
    let folder = app.to_string_lossy();
    let link = || herdr::run(&["plugin", "link", &folder]);
    // Unlinked by now, so one more try before leaving it to the person.
    link().or_else(|_| link()).map_err(|error| t!("install.linkFailed", error = error, app = folder))?;
    let not_running = |error: &str| error.contains("server_not_running");
    if let Err(error) = herdr::run(&["server", "reload-config"]) {
        if not_running(&error) {
            say(t!("install.notRunning"));
            return Ok(());
        }
        say(t!("install.reloadFailed", error = error));
    }
    let (menus, rest) = match menu_panes() {
        Ok(panes) => panes,
        Err(error) => {
            say(if not_running(&error) { t!("install.notRunning").to_string() } else { error });
            return Ok(());
        }
    };
    // A pane may close on its own meanwhile.
    for pane in menus {
        let _ = herdr::run(&["pane", "close", &pane]);
    }
    for pane in rest {
        let done = proc::output(Command::new(exe).arg("--ensure").env("HERDR_PANE_ID", &pane), b"", Duration::from_secs(30));
        let failed = match done {
            Ok(out) if out.ok => continue,
            Ok(out) => out.stderr.trim().to_string(),
            Err(error) => error.to_string(),
        };
        say(t!("install.ensureFailed", pane = pane, error = failed));
    }
    Ok(())
}

fn remove(path: &Path) {
    let _ = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
}

/// Whether the file holds this text, however its lines end.
fn holds(file: &Path, text: &str) -> bool {
    std::fs::read_to_string(file).is_ok_and(|old| old.replace("\r\n", "\n") == text.replace("\r\n", "\n"))
}

/// Writes the slash commands and skills. A different file of the same name is copied aside first.
fn add_commands(home: &Path) -> Result<(), String> {
    let mut added = false;
    for (name, content) in commands() {
        let file = home.join(name);
        if holds(&file, &content) {
            continue;
        }
        if file.exists() {
            let copy = backup(&file)?;
            say(t!("install.commandKept", file = file.display(), copy = copy.display()));
        }
        put(&file, content.as_bytes())?;
        added = true;
    }
    if added {
        say(t!("install.commands"));
    }
    Ok(())
}

/// `source` is the program to install: this one.
pub fn install(paths: &Paths, options: Options, source: &Path) -> Result<(), String> {
    let (data, app) = (paths.data(), paths.app());
    let exe = place_exe(source, &app)?;
    // It still runs the old program; a menu opened from here on starts the new one.
    pet::stop(&data);
    put(&app.join("herdr-plugin.toml"), plugin_manifest(&exe).as_bytes())?;
    put(&data.join("backdrop.png"), BACKDROP)?;
    for (name, sound) in SOUNDS {
        put(&paths.herdr().join("sounds").join(name), sound)?;
    }
    if let Some(copy) = edit_config(&paths.config, themed, |text| !options.herdr || herdr_accepts(text))? {
        say(t!("install.config", file = copy.display()));
    }
    let config = read_text(&paths.config)?.unwrap_or_default();
    for (number, _) in config.lines().enumerate().filter(|(_, line)| old_command().is_match(line)) {
        say(t!("install.leftover", file = paths.config.display(), line = number + 1));
    }

    // The pixel icon font, for this user only.
    let font_file = write_font(&paths.fonts(), &font::build())?;
    if options.font {
        register_font(&font_file)?;
    }
    let mut fallback_set = false;
    for file in paths.terminal_settings() {
        if edit_terminal(&file, add_fallback)? {
            fallback_set = true;
        } else {
            say(t!("install.fontManual", family = font::FAMILY, file = file.display()));
        }
    }
    songs::build(&data.join("music"))?;

    // Only the first time: a later choice of emoji in Setting stays.
    let settings = data.join("config.json");
    if fallback_set && data::read_json(&settings).is_none_or(|c| c.get("pixelIcons").is_none()) {
        if let Err(error) = data::save_to(&settings, json!({ "pixelIcons": true })) {
            say(error);
        }
    }

    let has_profile = paths.terminal_settings().iter().any(|f| std::fs::read_to_string(f).is_ok_and(|s| s.contains(&format!("\"{PROFILE}\""))));
    if !has_profile {
        put(&paths.fragment().join("middle-earth.json"), fragment(&data).as_bytes())?;
        say(t!("install.profile"));
    }

    if options.herdr {
        restart(&app, &exe)?;
    }
    // Last, so a failure above leaves the old installation's files in place.
    OLD_APP.iter().for_each(|name| remove(&app.join(name)));
    OLD_DATA.iter().for_each(|name| remove(&data.join(name)));
    if retire_old_exe(&app)? {
        say(t!("install.renamed", exe = exe.display()));
    }
    // Optional: a folder that can't be written doesn't undo the rest.
    if let Err(error) = add_commands(&paths.home) {
        say(error);
    }

    say(t!("install.done", app = app.display()));
    Ok(())
}

/// Removes app/, moving this program out first when it runs from there.
fn remove_app(app: &Path) -> Result<(), String> {
    if let (Ok(exe), Ok(inside)) = (std::env::current_exe().and_then(std::fs::canonicalize), std::fs::canonicalize(app)) {
        if exe.starts_with(inside) {
            let aside = std::env::temp_dir().join(format!("middle-earth-hme-tui-{}.exe", stamp()));
            std::fs::rename(&exe, aside).map_err(at(&exe))?;
        }
    }
    // Menus just closed may still hold the program for a moment.
    for _ in 0..20 {
        match std::fs::remove_dir_all(app) {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    Err(t!("uninstall.inUse", path = app.display()))
}

/// The player quits once music.json says so; the person's own choice is put back afterwards.
fn stop_music(data: &Path) {
    let file = data.join("music.json");
    let Ok(before) = std::fs::read(&file) else { return };
    let mut state = data::read_json(&file).filter(Value::is_object).unwrap_or_else(|| json!({}));
    state["on"] = json!(false);
    if std::fs::write(&file, state.to_string()).is_ok() {
        std::thread::sleep(Duration::from_secs(1));
        let _ = std::fs::write(&file, before);
    }
}

pub fn uninstall(paths: &Paths, options: Options) -> Result<(), String> {
    // Like Herdr's integrations they stay: an entry may be the user's own, and it serves without us.
    let places = figcraft::Places::from_env(&paths.home);
    if figcraft::AGENTS.iter().any(|agent| places.registered(agent) == Some(true)) {
        say(t!("uninstall.figcraft"));
    }
    let (data, app) = (paths.data(), paths.app());
    if options.herdr {
        // Without a running server there is nothing to close or unlink.
        if let Ok((menus, _)) = menu_panes() {
            for pane in menus {
                let _ = herdr::run(&["pane", "close", &pane]);
            }
        }
        let _ = herdr::run(&["plugin", "unlink", "middle-earth"]);
    }
    // A config that never had Middle-earth keeps its own theme.
    if read_text(&paths.config)?.is_some_and(|c| c.contains("middle-earth")) {
        if let Some(copy) = edit_config(&paths.config, unthemed, |_| true)? {
            say(t!("uninstall.config", file = copy.display()));
        }
    }
    if options.herdr {
        let _ = herdr::run(&["server", "reload-config"]);
    }
    for file in paths.terminal_settings() {
        if !edit_terminal(&file, remove_fallback)? {
            say(t!("uninstall.fontManual", family = font::FAMILY, file = file.display()));
        }
    }
    remove(&paths.fragment().join("middle-earth.json"));
    let _ = std::fs::remove_dir(paths.fragment());
    for (name, sound) in SOUNDS {
        let file = paths.herdr().join("sounds").join(name);
        if std::fs::read(&file).is_ok_and(|content| content == sound) {
            remove(&file);
        }
    }
    if options.font {
        let name = format!("{} (TrueType)", font::FAMILY);
        // Already gone is fine.
        let _ = checked(proc::command("reg").args(["delete", FONT_KEY, "/v", &name, "/f"]));
    }
    for file in font_files(&paths.fonts()) {
        if options.font {
            let _ = announce_font("RemoveFontResourceW", &file);
        }
        if std::fs::remove_file(&file).is_err() {
            say(t!("uninstall.inUse", path = file.display()));
        }
    }
    // A command changed since it was written is the person's own now.
    for (name, content) in commands() {
        let file = paths.home.join(name);
        if holds(&file, &content) {
            remove(&file);
            // A skill has a folder of its own; it stays if something else is in it.
            if let Some(folder) = file.parent().filter(|_| file.ends_with("SKILL.md")) {
                let _ = std::fs::remove_dir(folder);
            }
        }
    }
    stop_music(&data);
    pet::stop(&data);
    remove_app(&app)?;
    say(t!("uninstall.done", data = data.display()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_of_table_header_ends_ours() {
        for table in ["[plugins.\"a.b\"]", "[ keys.x ]", "[\"custom\"]", "  [[ keys.command ]] # c", "['theme.mine']"] {
            let next = themed(&format!("[ui]\nx = 1\n{table}\nmine = true\n"));
            assert!(next.contains(table.trim()) && next.contains("mine = true"), "{table}: {next}");
        }
        // Our own tables however written, and a bracketed line inside an array, are still ours.
        let next = themed("[ \"ui\" ]\nx = [\n  [\"inner\"]\n]\ny = 2\n");
        assert!(!next.contains("inner") && !next.contains("y = 2"), "{next}");
    }

    #[test]
    fn dotted_keys_of_our_tables_go_and_long_strings_stay() {
        let next = themed("ui.sidebar_width = 30\n\"theme\" . name = \"x\"\nui.tab_bar_right = [\n  \"mine\",\n]\nmine = 1\n");
        for gone in ["ui.sidebar_width", "ui.tab_bar_right", "\"mine\",", "\"x\""] {
            assert!(!next.contains(gone), "{gone}: {next}");
        }
        assert!(next.contains("mine = 1"), "{next}");
        for quote in ["\"\"\"", "'''"] {
            let kept = format!("[[keys.command]]\ncommand = {quote}\n[theme]\n# Middle-earth\nkeep-this-line\n{quote}");
            let next = themed(&format!("{kept}\n\n[ui]\nx = 1\n"));
            assert!(next.contains(&kept) && !next.contains("x = 1"), "{next}");
        }
    }

    #[test]
    fn a_new_exe_that_cannot_be_written_leaves_the_old_one() {
        let dir = std::env::temp_dir().join(format!("hme-place-{}", std::process::id()));
        let app = dir.join("app");
        // A folder where the new file should go makes the write fail.
        std::fs::create_dir_all(app.join(format!("{EXE}.new"))).unwrap();
        std::fs::write(app.join(EXE), "old").unwrap();
        std::fs::write(dir.join("from.exe"), "new").unwrap();
        assert!(place_exe(&dir.join("from.exe"), &app).is_err());
        assert_eq!(std::fs::read_to_string(app.join(EXE)).unwrap(), "old");
        std::fs::remove_dir(app.join(format!("{EXE}.new"))).unwrap();
        place_exe(&dir.join("from.exe"), &app).unwrap();
        assert_eq!(std::fs::read_to_string(app.join(EXE)).unwrap(), "new");
        let _ = std::fs::remove_dir_all(dir);
    }

    const OLD: &str = r#"# mine
onboarding = true

[terminal]
shell = "pwsh"

[ui]
tab_bar_right = [
  { type = "command", command = 'node %APPDATA%\herdr\middle-earth\app\status.ts' },
]

# Middle-earth: the Shire in light mode, Mordor in dark.
[theme]
name = "old"

[[keys.command]]
command = "middle-earth.toggle"

[[keys.command]]
command = "lazygit"

[[keys.command]]
command = "code C:/Users/x/AppData/Roaming/herdr/middle-earth/inbox"

[[keys.command]]
command = "node C:/Users/x/AppData/Roaming/herdr/middle-earth/rail.js --toggle"
"#;

    #[test]
    fn themes_config_once_and_keeps_the_rest() {
        let next = themed(OLD);
        assert_eq!(themed(&next), next, "a second install changes nothing");
        assert!(next.starts_with("# mine\nonboarding = true\n\n[terminal]\nshell = \"pwsh\"\n\n"), "{next}");
        for kept in ["lazygit", "herdr/middle-earth/inbox"] {
            assert!(next.contains(kept), "{kept}");
        }
        assert!(!old_command().is_match(&next) && !next.contains("name = \"old\""));
        assert_eq!(next.matches("middle-earth.toggle").count(), 1);
        assert_eq!(next.matches("[theme]").count(), 1);

        let back = unthemed(&next);
        assert!(!back.contains("[theme") && !back.contains("[ui") && !back.contains("middle-earth.toggle"), "{back}");
        assert!(back.contains("lazygit") && back.contains("shell = \"pwsh\""));
        assert!(themed("").starts_with("onboarding = false\n\n# Middle-earth"));
    }

    #[test]
    fn a_config_herdr_would_reject_is_not_written() {
        let file = std::env::temp_dir().join(format!("hme-reject-{}.toml", std::process::id()));
        std::fs::write(&file, "[keys]\nx = 1\n").unwrap();
        // Turns down anything with our theme in it.
        assert!(edit_config(&file, themed, |text| !text.contains("[theme")).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "[keys]\nx = 1\n");
        // A file it turns down already is edited all the same, with a backup.
        let copy = edit_config(&file, themed, |_| false).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[keys]\nx = 1\n");
        std::fs::remove_file(copy).unwrap();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_kept_none_stays_none() {
        let root = std::env::temp_dir().join(format!("hme-none-{}", std::process::id()));
        let paths = Paths { config: root.join("config.toml"), appdata: root.clone(), local: root.clone(), home: root.clone() };
        std::fs::create_dir_all(paths.data()).unwrap();
        std::fs::write(paths.data().join("config.json"), r#"{"forge":"gh","kanban":"jira"}"#).unwrap();
        // Enter straight through a wizard preselected from a config that says "none".
        let mut wanted = Wanted::default();
        wizard::pick_forge(&mut wanted, wizard::forge_row("none"));
        wizard::pick_kanban(&mut wanted, wizard::kanban_row("none"));
        save_choices(&paths, &wanted).unwrap();
        let saved = data::read_json(&paths.data().join("config.json")).unwrap();
        assert_eq!((saved["forge"].as_str(), saved["kanban"].as_str()), (Some("none"), Some("none")));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn adds_and_removes_the_fallback_font() {
        let before = json!({ "b": 1, "profiles": { "list": [{ "name": "a" }, { "name": "b", "font": { "face": "Fira Code", "size": 11 } }] }, "a": 2 });
        let mut settings = before.clone();
        add_fallback(&mut settings);
        add_fallback(&mut settings);
        assert_eq!(settings["profiles"]["defaults"]["font"]["face"], "Cascadia Mono, Middle-earth Icons");
        assert_eq!(settings["profiles"]["list"][1]["font"]["face"], "Fira Code, Middle-earth Icons");
        assert!(settings["profiles"]["list"][0]["font"].is_null());
        assert_eq!(settings.as_object().unwrap().keys().collect::<Vec<_>>(), ["b", "profiles", "a"], "order is kept");
        remove_fallback(&mut settings);
        assert_eq!(settings["profiles"]["list"][1], before["profiles"]["list"][1]);

        let mut old = json!({ "profiles": [{ "font": { "face": "Consolas" } }] });
        add_fallback(&mut old);
        assert_eq!(old["profiles"][0]["font"]["face"], "Consolas, Middle-earth Icons");
    }

    #[test]
    fn installs_and_uninstalls_in_a_made_up_profile() {
        let root = std::env::temp_dir().join(format!("hme-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let appdata = root.join("app data");
        let paths = Paths { config: appdata.join("herdr").join("config.toml"), appdata, local: root.join("local"), home: root.join("home") };
        let (own, ours) = (paths.home.join(COMMANDS[0].0), paths.home.join(COMMANDS[4].0));
        let terminal = paths.local.join(r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json");
        let data = paths.data();
        let mine = [(data.join(".env"), "TOKEN=x\n"), (data.join("inbox").join("note.md"), "# note\n"), (data.join("config.json"), "{ \"language\": \"id\" }")];
        for (file, content) in mine.iter().chain(&[(paths.config.clone(), OLD), (terminal.clone(), "{ \"profiles\": {} }"), (data.join("app").join("rail.ts"), "old"), (own.clone(), "my gandalf")]) {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
        }
        let source = root.join("download.exe");
        std::fs::write(&source, "program").unwrap();
        // Neither the Herdr server nor the registry is touched.
        let options = Options { herdr: false, font: false };
        let snapshot = |paths: &Paths| {
            let mut files = Vec::new();
            let mut dirs = vec![paths.appdata.clone(), paths.local.clone(), paths.home.clone()];
            while let Some(dir) = dirs.pop() {
                for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    let path = entry.path();
                    if path.is_dir() { dirs.push(path) } else { files.push((path.clone(), std::fs::read(path).unwrap().len())) }
                }
            }
            files.sort();
            files
        };

        install(&paths, options, &source).unwrap();
        let first = snapshot(&paths);
        install(&paths, options, &source).unwrap();
        assert_eq!(snapshot(&paths), first, "a second install adds no file, not even a backup");
        assert!(commands().all(|(name, content)| holds(&paths.home.join(name), &content)));
        let skill = std::fs::read_to_string(paths.home.join(AGY_SKILL)).unwrap();
        assert!(skill.starts_with("---\nname: gandalf\n") && skill.contains("You are Gandalf") && !skill.contains("$ARGUMENTS"));
        let kept: Vec<_> = std::fs::read_dir(own.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("gandalf.md.bak-")).collect();
        assert_eq!(kept.iter().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect::<Vec<_>>(), ["my gandalf"]);
        assert!(data.join("app").join(EXE).exists() && !data.join("app").join("rail.ts").exists());
        assert!(data.join("music").join("santai.wav").exists() && paths.fragment().join("middle-earth.json").exists());
        assert_eq!(font_files(&paths.fonts()).len(), 1);
        let config = data::read_json(&data.join("config.json")).unwrap();
        assert_eq!((config["language"].as_str(), config["pixelIcons"].as_bool()), (Some("id"), Some(true)));
        assert!(std::fs::read_to_string(&terminal).unwrap().contains(font::FAMILY));
        // A newer program replaces the installed one.
        std::fs::write(&source, "newer program").unwrap();
        install(&paths, options, &source).unwrap();
        assert_eq!(std::fs::read(data.join("app").join(EXE)).unwrap(), b"newer program");

        std::fs::write(&ours, "changed by me").unwrap();
        uninstall(&paths, options).unwrap();
        assert!(!own.exists() && std::fs::read_to_string(&ours).unwrap() == "changed by me", "only untouched commands go");
        assert!(!paths.app().exists() && !paths.fragment().exists());
        for (name, _) in commands().filter(|(name, _)| name.ends_with("SKILL.md")) {
            assert!(!paths.home.join(name).parent().unwrap().exists(), "{name}: its folder goes too");
        }
        assert!(font_files(&paths.fonts()).is_empty());
        assert!(!paths.herdr().join("sounds").join("done-alert.mp3").exists());
        assert!(!std::fs::read_to_string(&terminal).unwrap().contains(font::FAMILY));
        assert!(!std::fs::read_to_string(&paths.config).unwrap().contains("[theme"));
        assert_eq!(std::fs::read_to_string(data.join(".env")).unwrap(), "TOKEN=x\n");
        assert_eq!(std::fs::read_to_string(data.join("inbox").join("note.md")).unwrap(), "# note\n");
        uninstall(&paths, options).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
}
