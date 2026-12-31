//! What `hme-tui install` asks and installs before it copies anything: an agent CLI (at least one
//! is required), a git host with its CLI, and a kanban. On a console these are menus; without one
//! they are flags, so an agent CLI can run the install for the person.
use crate::{console, data, proc, text};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use crate::width::{cells, cut, wrap};

pub struct Program {
    /// Its name on `PATH`.
    pub name: &'static str,
    pub label: &'static str,
    /// The vendor's own Windows install command.
    pub command: &'static str,
    /// What to run afterwards to sign in.
    pub login: &'static str,
}

const HERDR: Program = Program { name: "herdr", label: "Herdr TUI", command: "irm https://herdr.dev/install.ps1 | iex", login: "" };
const GIT: Program = Program { name: "git", label: "Git", command: "winget install --id Git.Git -e --source winget", login: "" };
/// The agent CLIs the menu works beside; the person needs at least one.
pub const AGENTS: [Program; 4] = [
    Program { name: "omp", label: "omp", command: "irm https://omp.sh/install.ps1 | iex", login: "omp" },
    Program { name: "claude", label: "Claude Code", command: "irm https://claude.ai/install.ps1 | iex", login: "claude" },
    Program { name: "agy", label: "Antigravity", command: "irm https://antigravity.google/cli/install.ps1 | iex", login: "agy" },
    Program { name: "opencode", label: "opencode", command: "winget install --id Anomaly.OpenCode --exact --source winget", login: "opencode" },
];
/// `name` is also what the `forge` setting holds.
pub const FORGES: [Program; 2] = [
    Program { name: "gh", label: "GitHub", command: "winget install --id GitHub.cli -e --source winget", login: "gh auth login" },
    Program { name: "glab", label: "GitLab", command: "winget install --id GLab.GLab -e --source winget", login: "glab auth login" },
];
/// (the `kanban` setting, its name)
pub const KANBANS: [(&str, &str); 3] = [("jira", "Jira"), ("clickup", "ClickUp"), ("trello", "Trello")];
const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("id", "Bahasa Indonesia")];

/// What was chosen, by flag or in a menu. Anything left empty is not changed.
#[derive(Default)]
pub struct Wanted {
    pub agents: Vec<&'static Program>,
    pub forge: Option<&'static Program>,
    /// The person wants no git host.
    pub no_forge: bool,
    pub kanban: Option<&'static str>,
    pub language: Option<&'static str>,
    /// Install what is missing without asking.
    pub yes: bool,
}

impl Wanted {
    /// Takes `--agent a,b`, `--git github|gitlab` or `--kanban name`; false for anything else.
    pub fn flag(&mut self, flag: &str, value: &str) -> bool {
        match flag {
            "--agent" => value.split(',').all(|name| {
                let agent = AGENTS.iter().find(|a| a.name == name.trim());
                if let Some(agent) = agent
                    && !self.agents.iter().any(|a| a.name == agent.name)
                {
                    self.agents.push(agent);
                }
                agent.is_some()
            }),
            "--git" => {
                self.forge = FORGES.iter().find(|f| f.name == value || f.label.eq_ignore_ascii_case(value));
                self.forge.is_some()
            }
            "--kanban" => {
                self.kanban = KANBANS.iter().find(|k| k.0 == value).map(|k| k.0);
                self.kanban.is_some()
            }
            _ => false,
        }
    }

    pub fn complete(&self) -> bool {
        !self.agents.is_empty() && self.forge.is_some() && self.kanban.is_some()
    }
}

pub fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

pub fn found(program: &str) -> bool {
    proc::find(program).is_some()
}

/// One list to move through: arrows or j/k, Space to tick or untick when several may be chosen,
/// Enter, and ← or Backspace for the step before.
struct Menu {
    cursor: usize,
    ticked: Vec<bool>,
    many: bool,
}

#[derive(Debug, PartialEq)]
enum Press {
    Stay,
    /// Enter with nothing ticked: a choice is required.
    Empty,
    Done,
    Back,
    Cancel,
}

impl Menu {
    fn new(count: usize, chosen: &[usize], many: bool) -> Menu {
        let cursor = chosen.first().copied().filter(|i| *i < count).unwrap_or(0);
        Menu { cursor, ticked: (0..count).map(|i| many && chosen.contains(&i)).collect(), many }
    }

    fn key(&mut self, key: &str) -> Press {
        let count = self.ticked.len();
        match key {
            "\x1b[A" | "k" => self.cursor = (self.cursor + count - 1) % count,
            "\x1b[B" | "j" | "\t" => self.cursor = (self.cursor + 1) % count,
            " " if self.many => self.ticked[self.cursor] = !self.ticked[self.cursor],
            "\r" | "\n" if self.many && !self.ticked.contains(&true) => return Press::Empty,
            "\r" | "\n" => return Press::Done,
            "\x1b[D" | "\x7f" | "\x08" => return Press::Back,
            "q" | "\x1b" | "\x03" => return Press::Cancel,
            digit => {
                if let Some(at) = digit.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|i| *i < count) {
                    self.cursor = at;
                    if self.many {
                        self.ticked[at] = !self.ticked[at];
                    }
                }
            }
        }
        Press::Stay
    }

    fn chosen(&self) -> Vec<usize> {
        if self.many { (0..self.ticked.len()).filter(|i| self.ticked[*i]).collect() } else { vec![self.cursor] }
    }
}

const GOLD: &str = "38;2;224;166;64";
const EMBER: &str = "38;2;240;102;58";
const MOSS: &str = "38;2;143;160;90";
const SAND: &str = "38;2;201;184;160";
const DIM: &str = "38;2;139;123;102";

fn paint(style: &str, text: &str) -> String {
    format!("\x1b[{style}m{text}\x1b[0m")
}

/// Columns a line may take: the last one is left free, so nothing wraps.
fn room() -> usize {
    console::size().map_or(80, |s| s.0).saturating_sub(1)
}

/// Prints wrapped by words to the console; to a pipe or a file, as it is.
pub fn say(text: impl std::fmt::Display) {
    say_in("", &text.to_string());
}

fn say_in(style: &str, text: &str) {
    let lines = match console::size() {
        Some(_) => wrap(text, room()),
        None => vec![text.to_string()],
    };
    for line in lines {
        println!("{}", if style.is_empty() { line } else { paint(style, &line) });
    }
}

pub fn banner() {
    console::colors();
    let room = room();
    let art = [
        (EMBER, r"                        .-''-."),
        (EMBER, r"                       (  ()  )"),
        (GOLD, r"              /\        '-..-'       /\"),
        (GOLD, r"         /\  /  \   /\          /\  /  \  /\"),
        (SAND, r"    /\  /  \/ /\ \ /  \   /\   /  \/ /\ \/  \"),
        (MOSS, r"   /  \/   / /  \ \ /\ \_/  \_/ /\ / /  \ \  \"),
        (MOSS, r"  /___/___/_/____\_\__\______\_/__\_/____\_\__\"),
    ];
    println!();
    // A drawing cut in half says nothing; in a short window it pushes what matters off the top.
    let tall = console::size().is_none_or(|s| s.1 >= 28);
    if tall && art.iter().all(|(_, line)| cells(line) <= room) {
        for (style, line) in art {
            println!("{}", paint(style, line));
        }
    }
    println!("\n{}", cut(&paint(&format!("1;{GOLD}"), "          M I D D L E  -  E A R T H"), room));
    println!("{}\n", cut(&paint(DIM, "                 for the Herdr TUI"), room));
}

enum Picked {
    Rows(Vec<usize>),
    /// What was ticked or highlighted when back was pressed, so it is not lost.
    Back(Vec<usize>),
    Cancel,
}

/// Draws a list until Enter, back (when there is a step to go back to) or cancel. With `above`,
/// which prints what stands over the list, each redraw starts on a cleared screen: a window that
/// changed width rewraps old lines, and counting back over them would leave ghosts. Without it,
/// what is on screen (an installer's output) stays.
fn select(above: Option<&dyn Fn()>, title: &str, rows: &[(&str, String)], chosen: &[usize], many: bool, back: bool) -> Picked {
    let mut menu = Menu::new(rows.len(), chosen, many);
    let mut help = String::from(if many { t!("wizard.helpMany") } else { t!("wizard.helpOne") });
    if back {
        help = format!("{help} · {}", t!("wizard.helpBack"));
    }
    let head = || {
        let width = room();
        for part in wrap(title, width.saturating_sub(2)) {
            println!("  {}", paint(&format!("1;{GOLD}"), &part));
        }
        for part in wrap(&help, width.saturating_sub(2)) {
            println!("  {}", paint(DIM, &part));
        }
    };
    if above.is_none() {
        head();
    }
    let mut warn = false;
    let mut drawn = 0;
    // As wide as the longest name, so a hint keeps what room there is.
    let pad = rows.iter().map(|(label, _)| cells(label)).max().unwrap_or(0);
    console::with_raw(|| {
        loop {
            let width = room();
            let size = console::size();
            if let Some(above) = above {
                print!("\x1b[2J\x1b[H");
                above();
                head();
            } else if drawn > 0 {
                print!("\x1b[{drawn}F\x1b[J");
            }
            let mut printed = 0;
            for (i, (label, hint)) in rows.iter().enumerate() {
                let here = i == menu.cursor;
                let mark = match (many, menu.ticked[i], here) {
                    (true, true, _) => "[x]",
                    (true, false, _) => "[ ]",
                    (false, _, true) => "(o)",
                    (false, _, false) => "( )",
                };
                let start = format!("  {} {mark} {label:<pad$}", if here { "›" } else { " " });
                let style = if here { format!("1;{EMBER}") } else if menu.ticked[i] { MOSS.into() } else { SAND.into() };
                // A hint that does not fit beside its name goes under it.
                if cells(&start) + 2 + cells(hint) <= width {
                    println!("{}", cut(&format!("{}  {}", paint(&style, &start), paint(DIM, hint)), width));
                    printed += 1;
                } else {
                    println!("{}", cut(&paint(&style, &start), width));
                    let under = wrap(hint, width.saturating_sub(8));
                    for part in &under {
                        println!("{}", cut(&format!("        {}", paint(DIM, part)), width));
                    }
                    printed += 1 + under.len();
                }
            }
            drawn = printed;
            if warn {
                println!("{}", cut(&paint(EMBER, &format!("  {}", t!("wizard.needOne"))), width));
                drawn += 1;
            }
            let _ = std::io::stdout().flush();
            // A resized window is drawn again without waiting for a key.
            while console::size() == size && !console::ready(Duration::from_millis(200)) {}
            if console::size() != size {
                continue;
            }
            let Some(input) = console::read() else { return Picked::Cancel };
            for key in console::keys(&input) {
                match menu.key(key) {
                    Press::Stay => warn = false,
                    Press::Empty => warn = true,
                    Press::Done => {
                        println!();
                        return Picked::Rows(menu.chosen());
                    }
                    Press::Back if back => return Picked::Back(menu.chosen()),
                    Press::Back => {}
                    Press::Cancel => return Picked::Cancel,
                }
            }
        }
    })
}

fn step(number: usize, title: &str) -> String {
    format!("[{number}/4] {title}")
}

fn state(have: bool) -> String {
    if have { t!("wizard.have").into() } else { t!("wizard.willInstall").into() }
}

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Language,
    Agent,
    Git,
    Kanban,
    Confirm,
}

// In the menus each list ends with a row for using none.
pub fn forge_row(saved: &str) -> usize {
    if saved == "none" { FORGES.len() } else { FORGES.iter().position(|f| f.name == saved).unwrap_or(0) }
}

pub fn kanban_row(saved: &str) -> usize {
    if saved == "none" { KANBANS.len() } else { KANBANS.iter().position(|k| k.0 == saved).unwrap_or(0) }
}

pub fn pick_forge(wanted: &mut Wanted, row: usize) {
    wanted.forge = FORGES.get(row);
    wanted.no_forge = wanted.forge.is_none();
}

pub fn pick_kanban(wanted: &mut Wanted, row: usize) {
    wanted.kanban = Some(KANBANS.get(row).map_or("none", |k| k.0));
}

/// Walks through whatever the flags left open, forth and back, until confirmed. False when the
/// person cancels.
pub fn ask(wanted: &mut Wanted, herdr: bool) -> bool {
    console::colors();
    let now = data::config();
    let mut steps = vec![Step::Language];
    steps.extend(wanted.agents.is_empty().then_some(Step::Agent));
    steps.extend(wanted.forge.is_none().then_some(Step::Git));
    steps.extend(wanted.kanban.is_none().then_some(Step::Kanban));
    steps.push(Step::Confirm);
    let have_agent = AGENTS.each_ref().map(|a| found(a.name));
    let have_forge = FORGES.each_ref().map(|f| found(f.name));
    // Kept while moving between steps, so going back shows what was picked.
    let mut language = usize::from(now.language == "id");
    let mut agents: Vec<usize> = (0..AGENTS.len()).filter(|i| have_agent[*i]).collect();
    let mut forge = forge_row(&now.forge);
    let mut kanban = kanban_row(&now.kanban);
    let mut at = 0;
    loop {
        // One step to a screen, so going back leaves nothing stale above.
        let above: Option<&dyn Fn()> = Some(&banner);
        let back = at > 0;
        let picked = match steps[at] {
            Step::Language => {
                let rows: Vec<_> = LANGUAGES.iter().map(|(_, label)| (*label, String::new())).collect();
                select(above, &step(1, "Language / Bahasa"), &rows, &[language], false, back)
            }
            Step::Agent => {
                let rows: Vec<_> = AGENTS.iter().zip(have_agent).map(|(a, have)| (a.label, state(have))).collect();
                select(above, &step(2, t!("wizard.agent")), &rows, &agents, true, back)
            }
            Step::Git => {
                let rows: Vec<_> = FORGES.iter().zip(have_forge).map(|(f, have)| (f.label, state(have))).chain([(t!("settings.none"), String::new())]).collect();
                select(above, &step(3, t!("wizard.git")), &rows, &[forge], false, back)
            }
            Step::Kanban => {
                let hints = [t!("wizard.jira"), t!("wizard.clickup"), t!("wizard.trello")];
                let rows: Vec<_> = KANBANS.iter().zip(hints).map(|((_, label), hint)| (*label, hint.to_string())).chain([(t!("settings.none"), String::new())]).collect();
                select(above, &step(4, "Kanban"), &rows, &[kanban], false, back)
            }
            Step::Confirm => {
                wanted.language = Some(LANGUAGES[language].0);
                if steps.contains(&Step::Agent) {
                    wanted.agents = agents.iter().map(|i| &AGENTS[*i]).collect();
                }
                if steps.contains(&Step::Git) {
                    pick_forge(wanted, forge);
                }
                if steps.contains(&Step::Kanban) {
                    pick_kanban(wanted, kanban);
                }
                let rows = [t!("wizard.go"), t!("wizard.back"), t!("wizard.cancel")].map(|label| (label, String::new()));
                let above = || {
                    banner();
                    summary(wanted, herdr);
                };
                match select(Some(&above), t!("wizard.confirm"), &rows, &[0], false, back) {
                    Picked::Rows(row) if row[0] == 0 => return true,
                    Picked::Rows(row) if row[0] == 1 => Picked::Back(Vec::new()),
                    Picked::Back(rows) => Picked::Back(rows),
                    _ => Picked::Cancel,
                }
            }
        };
        let (rows, forth) = match picked {
            Picked::Rows(rows) => (rows, true),
            Picked::Back(rows) => (rows, false),
            Picked::Cancel => return false,
        };
        match steps[at] {
            Step::Language => {
                language = rows[0];
                text::set(language);
            }
            Step::Agent => agents = rows,
            Step::Git => forge = rows[0],
            Step::Kanban => kanban = rows[0],
            Step::Confirm => {}
        }
        at = if forth { at + 1 } else { at - 1 };
    }
}

/// What is about to happen, with every command that would run.
fn summary(wanted: &Wanted, herdr: bool) {
    let width = room();
    // Wrapped, not cut: what would be installed and the commands that run must be read in full.
    let row = |name: &str, value: String| {
        for (i, part) in wrap(&value, width.saturating_sub(13)).iter().enumerate() {
            println!("  {} {}", paint(DIM, &format!("{:<10}", if i == 0 { name } else { "" })), paint(SAND, part));
        }
    };
    row("Agent CLI", wanted.agents.iter().map(|a| a.label).collect::<Vec<_>>().join(", "));
    row("Git", wanted.forge.map_or(if wanted.no_forge { t!("settings.none") } else { "" }, |f| f.label).into());
    row("Kanban", KANBANS.iter().find(|k| Some(k.0) == wanted.kanban).map_or(if wanted.kanban == Some("none") { t!("settings.none") } else { "" }, |k| k.1).into());
    let missing: Vec<_> = needed(wanted, herdr).into_iter().filter(|p| !found(p.name)).collect();
    if !missing.is_empty() {
        println!("\n{}", cut(&paint(GOLD, &format!("  {}", t!("wizard.commands"))), width));
        for program in missing {
            for part in wrap(program.command, width.saturating_sub(4)) {
                println!("    {}", paint(DIM, &part));
            }
        }
    }
    println!();
}

fn needed(wanted: &Wanted, herdr: bool) -> Vec<&'static Program> {
    let mut all: Vec<&'static Program> = Vec::new();
    all.extend(herdr.then_some(&HERDR));
    all.push(&GIT);
    all.extend(&wanted.agents);
    all.extend(wanted.forge);
    all
}

/// An installer adds to the user's `PATH` in the registry, which this process read at its start.
fn refresh_path() {
    let script = "[Environment]::GetEnvironmentVariable('Path','User') + ';' + [Environment]::GetEnvironmentVariable('Path','Machine')";
    let mut command = proc::command("powershell");
    command.args(["-NoProfile", "-Command", script]);
    let saved = proc::output(&mut command, b"", Duration::from_secs(30)).map(|o| o.stdout).unwrap_or_default();
    let have = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&have).collect();
    // Where installers put a program without always saying so in the registry.
    let under = |name: &str, rest: &str| std::env::var_os(name).map(|dir| PathBuf::from(dir).join(rest));
    let known = [under("USERPROFILE", r".local\bin"), under("USERPROFILE", r".bun\bin"), under("LOCALAPPDATA", r"agy\bin")];
    for dir in std::env::split_paths(saved.trim()).chain(known.into_iter().flatten()) {
        if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if let Ok(path) = std::env::join_paths(dirs) {
        // SAFETY: the installer runs on one thread; nothing else reads the environment now.
        unsafe { std::env::set_var("PATH", path) };
    }
}

/// Runs one vendor's install command on this console; true when the program is there afterwards.
fn install_program(program: &Program, yes: bool) -> bool {
    println!();
    say_in(GOLD, &format!("  » {} — {}", program.label, program.command));
    let mut command = program.command.to_string();
    // Without anyone to answer them, winget's agreements would stop it.
    if yes && command.starts_with("winget") {
        command.push_str(" --accept-source-agreements --accept-package-agreements");
    }
    // The console is handed over: the installer prints its own progress and questions.
    // PowerShell reports success after a failed download or a failed winget unless told otherwise.
    // `try` catches those without changing how the vendor's script itself handles errors.
    let script = format!("try {{ {command} }} catch {{ Write-Output $_; exit 1 }}; exit $LASTEXITCODE");
    let _ = proc::command("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]).status();
    refresh_path();
    // What counts is whether it can be started, not the exit code.
    let there = found(program.name);
    if there {
        say_in(MOSS, &format!("  {}", t!("wizard.installed", program = program.name)));
    } else {
        say_in(EMBER, &format!("  {}", t!("install.toolFailed", program = program.name, command = program.command)));
    }
    there
}

/// Installs what is missing. Herdr, git, the git host's CLI and at least one agent CLI must be
/// there in the end, or this fails and nothing of the menu is installed.
pub fn provide(wanted: &Wanted, herdr: bool, ask: bool) -> Result<(), String> {
    let missing: Vec<_> = needed(wanted, herdr).into_iter().filter(|p| !found(p.name)).collect();
    if !ask && !wanted.yes && !missing.is_empty() {
        let list: Vec<String> = missing.iter().map(|p| format!("  {}: {}", p.name, p.command)).collect();
        return Err(t!("wizard.missing", list = list.join("\n")));
    }
    for program in missing {
        while !install_program(program, wanted.yes) {
            // One agent CLI is enough: another chosen one that fails can be left out.
            let spare = AGENTS.iter().any(|a| a.name == program.name) && AGENTS.iter().any(|a| found(a.name));
            if !ask {
                if spare {
                    break;
                }
                return Err(t!("wizard.stopped", program = program.name));
            }
            let mut rows = vec![(t!("wizard.retry"), String::new()), (t!("wizard.cancel"), String::new())];
            if spare {
                rows.push((t!("wizard.skip"), String::new()));
            }
            match select(None, program.name, &rows, &[0], false, false) {
                Picked::Rows(row) if row[0] == 0 => {}
                Picked::Rows(row) if row[0] == 2 => break,
                _ => return Err(t!("wizard.stopped", program = program.name)),
            }
        }
    }
    if AGENTS.iter().any(|a| found(a.name)) { Ok(()) } else { Err(t!("wizard.noAgent").into()) }
}

pub enum Door {
    Install,
    Helper,
    Quit,
}

/// The first screen of a double click. An agent CLI that is already there can do the install.
pub fn front_door() -> Door {
    let helper = AGENTS.iter().any(|a| found(a.name));
    let mut rows = vec![(t!("wizard.doorInstall"), t!("wizard.doorInstallHint").to_string())];
    if helper {
        rows.push((t!("wizard.doorHelper"), t!("wizard.doorHelperHint").to_string()));
    }
    rows.push((t!("wizard.doorQuit"), String::new()));
    let quit = rows.len() - 1;
    match select(Some(&banner), t!("wizard.welcome"), &rows, &[0], false, false) {
        Picked::Rows(row) if row[0] == 0 => Door::Install,
        Picked::Rows(row) if row[0] == 1 && quit == 2 => Door::Helper,
        _ => Door::Quit,
    }
}

/// Prints, and puts on the clipboard, what to tell an agent CLI so it does the install.
pub fn hand_over(exe: &Path) {
    let prompt = t!("wizard.prompt", exe = exe.display());
    say_in(SAND, &prompt);
    println!();
    if proc::copy(&prompt).is_ok() {
        say_in(MOSS, t!("wizard.copied"));
    }
}

/// What is left for the person: sign-ins and the kanban's token.
pub fn next_steps(wanted: &Wanted) {
    let logins: Vec<_> = wanted.agents.iter().copied().chain(wanted.forge).filter(|p| found(p.name)).map(|p| p.login).collect();
    if !logins.is_empty() {
        say(t!("wizard.signIn", commands = logins.join(", ")));
    }
    let token = match wanted.kanban {
        Some("jira") => t!("wizard.jiraToken"),
        Some("clickup") => t!("wizard.clickupToken"),
        Some("trello") => t!("wizard.trelloToken"),
        _ => return,
    };
    say(format!("{token}\n  {}", data::env_file().display()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(menu: &mut Menu, input: &str) -> Vec<Press> {
        crate::console::keys(input).map(|k| menu.key(k)).collect()
    }

    #[test]
    fn an_agent_must_be_ticked_before_enter_goes_on() {
        let mut menu = Menu::new(4, &[], true);
        assert_eq!(press(&mut menu, "\r"), [Press::Empty]);
        press(&mut menu, "\x1b[B ");
        assert_eq!(press(&mut menu, "\r"), [Press::Done]);
        assert_eq!(menu.chosen(), [1]);
        // Unticking the last one makes it required again.
        press(&mut menu, " ");
        assert_eq!(press(&mut menu, "\r"), [Press::Empty]);
        press(&mut menu, "14");
        assert_eq!(menu.chosen(), [0, 3]);
    }

    #[test]
    fn a_single_choice_wraps_around_and_can_be_cancelled() {
        let mut menu = Menu::new(3, &[0], false);
        press(&mut menu, "\x1b[A");
        assert_eq!(menu.chosen(), [2]);
        press(&mut menu, "j");
        assert_eq!(menu.chosen(), [0]);
        // A number past the end changes nothing.
        press(&mut menu, "9");
        assert_eq!(menu.chosen(), [0]);
        for key in ["q", "\x1b", "\x03"] {
            assert_eq!(press(&mut menu, key), [Press::Cancel], "{key:?}");
        }
    }

    #[test]
    fn left_or_backspace_asks_for_the_step_before() {
        let mut menu = Menu::new(3, &[2], true);
        for key in ["\x1b[D", "\x7f", "\x08"] {
            assert_eq!(press(&mut menu, key), [Press::Back], "{key:?}");
        }
        // Going back changes nothing that was ticked.
        assert_eq!(menu.chosen(), [2]);
    }

    #[test]
    fn flags_take_only_known_choices() {
        let mut wanted = Wanted::default();
        assert!(wanted.flag("--agent", "claude,opencode,claude") && !wanted.complete());
        assert!(wanted.flag("--git", "gitlab") && wanted.flag("--kanban", "trello") && wanted.complete());
        assert_eq!(wanted.agents.iter().map(|a| a.name).collect::<Vec<_>>(), ["claude", "opencode"]);
        assert_eq!(wanted.forge.map(|f| f.name), Some("glab"));
        for (flag, value) in [("--agent", "claude,vim"), ("--git", "svn"), ("--kanban", "none"), ("--nope", "x")] {
            assert!(!Wanted::default().flag(flag, value), "{flag} {value}");
        }
    }
}
