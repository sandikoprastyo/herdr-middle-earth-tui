//! The project folder's repos: the Changes view and its review, and the Ringkasan numbers
//! with the daily update built from them.
use crate::herdr::text;
use crate::sources::{self, Fail, Item, Waiting};
use crate::{data, notes, proc, secrets, time};
use regex_lite::Regex;
use serde_json::{Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const MAX_DIFF_CHARS: usize = 120_000;
const MAX_NEW_FILE_BYTES: u64 = 200_000;
const MAX_KEY_FILE_BYTES: u64 = 1_000_000;
const WEEK_MS: i64 = 7 * 86_400_000;

/// The settings the repo itself has that name a program git would start (a filter, a signature
/// checker, a merge driver, a hook), each with what to use instead: my own value, else a harmless
/// one. A filter or hook I set up myself, such as LFS, keeps running.
fn repo_programs(repo: &str) -> Result<Vec<(String, String)>, String> {
    let pattern = r"^(filter\..*\.(clean|smudge|process|required)|gpg\.(.*\.)?program|gpg\.ssh\.defaultkeycommand|merge\..*\.driver|hook\..*\.command)$";
    let mut command = proc::command("git");
    command.args(["-C", repo, "config", "-z", "--show-scope", "--get-regexp", pattern]);
    let out = proc::output(&mut command, b"", Duration::from_secs(30)).map_err(|e| format!("git: {e}"))?;
    listed(&out)?;
    let mut mine = std::collections::HashMap::new();
    let mut theirs: Vec<&str> = Vec::new();
    let mut fields = out.stdout.split('\0');
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
        if matches!(scope, "local" | "worktree") {
            theirs.push(key);
        } else {
            mine.insert(key, value);
        }
    }
    theirs.sort_unstable();
    theirs.dedup();
    theirs
        .into_iter()
        .map(|key| {
            if let Some(value) = mine.get(key) {
                return (key.to_string(), value.to_string());
            }
            // A hook only the repo defines is switched off: an empty command is not a way to.
            if let Some(hook) = key.strip_suffix(".command").filter(|k| k.starts_with("hook.")) {
                return (format!("{hook}.enabled"), "false".into());
            }
            let harmless = match key {
                "gpg.program" | "gpg.openpgp.program" => "gpg",
                "gpg.ssh.program" => "ssh-keygen",
                "gpg.x509.program" => "gpgsm",
                k if k.ends_with(".required") || k.ends_with(".driver") => "false",
                _ => "",
            };
            (key.to_string(), harmless.to_string())
        })
        .map(Ok)
        .collect()
}

/// Whether that listing can be trusted. Exit 1 is git for "nothing matches"; after any other end
/// a program the repo names may be missing from the list, so no git command may run.
fn listed(out: &proc::Output) -> Result<(), String> {
    if !out.timed_out && (out.ok || out.code == Some(1)) {
        return Ok(());
    }
    Err(format!("git config: {}", if out.timed_out { "timed out" } else { out.stderr.trim() }))
}

/// git on a repo nobody vetted: its settings and hooks must not start programs, and a file name
/// is a name, never a pattern.
pub fn git_command(repo: &str, args: &[&str]) -> Result<Command, String> {
    let mut command = proc::command("git");
    command.arg("--literal-pathspecs");
    // A partial clone fetches what it lacks from a remote the repo names, with a program the repo
    // names. Nothing here needs the network: no lazy fetch, and no transport for an older git.
    command.env("GIT_NO_LAZY_FETCH", "1").env("GIT_ALLOW_PROTOCOL", "");
    for setting in ["core.fsmonitor=false", "core.hooksPath=/dev/null", "log.showSignature=false", "log.diffMerges=off", "submodule.recurse=false", "diff.submodule=short"] {
        command.args(["-c", setting]);
    }
    command.args(["-C", repo]);
    let Some((at, verb)) = args.iter().enumerate().scan(false, |value, (at, arg)| {
        // Callers may put "-c name=value" in front of the verb.
        let skip = std::mem::replace(value, *arg == "-c");
        Some((at, (!skip && *arg != "-c").then_some(*arg)))
    })
    .find_map(|(at, verb)| Some((at, verb?)))
    else {
        return Ok(command);
    };
    command.args(&args[..=at]);
    if matches!(verb, "diff" | "log") {
        command.args(["--no-ext-diff", "--no-textconv", "--no-color"]);
    }
    // Looking inside a submodule runs git there, under settings nothing here has read.
    if matches!(verb, "status" | "diff") {
        command.arg("--ignore-submodules=dirty");
    }
    command.args(&args[at + 1..]);
    // These only read, as used here: no hook, filter or signature check runs for them. Any other
    // verb may change the index or a ref, which is enough for a hook.
    if !matches!(verb, "rev-parse" | "rev-list" | "for-each-ref" | "symbolic-ref" | "config" | "worktree" | "branch" | "cat-file" | "log" | "ls-tree") {
        // By environment: a name with "=" in it can't be written as `-c name=value`.
        let settings = repo_programs(repo)?;
        if !settings.is_empty() {
            command.env("GIT_CONFIG_COUNT", settings.len().to_string());
            for (n, (key, value)) in settings.iter().enumerate() {
                command.env(format!("GIT_CONFIG_KEY_{n}"), key).env(format!("GIT_CONFIG_VALUE_{n}"), value);
            }
        }
    }
    Ok(command)
}

pub fn git(repo: &str, args: &[&str]) -> Result<String, String> {
    let out = proc::output(&mut git_command(repo, args)?, b"", Duration::from_secs(120)).map_err(|e| format!("git: {e}"))?;
    if !out.ok {
        return Err(format!("Command failed: git -C {repo} {}\n{}", args.join(" "), out.stderr.trim()));
    }
    Ok(out.stdout.trim().to_string())
}

fn scan(dir: &Path, depth: usize) -> Vec<PathBuf> {
    if dir.join(".git").exists() {
        return vec![dir.to_path_buf()];
    }
    let Some(depth) = depth.checked_sub(1) else { return Vec::new() };
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && name != "node_modules"
        })
        .flat_map(|e| scan(&e.path(), depth))
        .collect()
}

pub fn repos() -> Vec<String> {
    scan(Path::new(&data::config().workspace), 2).iter().map(|p| p.to_string_lossy().into_owned()).collect()
}

/// Relative to the project folder; the folder itself may be the one repo.
pub fn repo_name(repo: &str) -> String {
    let workspace = data::config().workspace;
    let relative = Path::new(repo).strip_prefix(&workspace).ok().map(|p| p.to_string_lossy().replace('\\', "/"));
    relative
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| Path::new(repo).file_name().unwrap_or_default().to_string_lossy().into_owned())
}

/// Every repo at once.
fn each<T: Send>(job: impl Fn(&str) -> T + Sync) -> Vec<(String, T)> {
    let found = repos();
    std::thread::scope(|s| {
        let jobs: Vec<_> = found.iter().map(|repo| s.spawn(|| job(repo))).collect();
        found.iter().cloned().zip(jobs.into_iter().map(|j| j.join().expect("repo job"))).collect()
    })
}

#[derive(Clone)]
pub struct ChangedFile {
    pub file: String,
    pub code: String,
    pub added: String,
    pub removed: String,
}

#[derive(Clone)]
pub struct Unpushed {
    pub branch: String,
    pub commits: u64,
}

#[derive(Clone)]
pub struct Repo {
    pub path: String,
    pub name: String,
    pub branch: String,
    pub files: Vec<ChangedFile>,
    pub unpushed: Vec<Unpushed>,
    pub error: Option<String>,
}

/// New files have no diff yet; their content is the change.
fn new_file(repo: &str, file: &str) -> Result<Option<Vec<String>>, String> {
    let full = Path::new(repo).join(file);
    // A nested repo is listed as a folder and a link may point anywhere: neither is read.
    let info = std::fs::symlink_metadata(&full).map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() > MAX_NEW_FILE_BYTES {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&std::fs::read(&full).map_err(|e| e.to_string())?).into_owned();
    if text.contains('\0') {
        return Ok(None);
    }
    Ok(Some(text.strip_suffix('\n').unwrap_or(&text).split('\n').map(String::from).collect()))
}

pub fn changed_files(repo: &str) -> Result<Vec<ChangedFile>, String> {
    let status = git(repo, &["status", "--porcelain", "-z", "--no-renames", "-uall"])?;
    let numstat = git(repo, &["diff", "HEAD", "--numstat", "-z", "--no-renames"]).unwrap_or_default();
    let counts: Vec<(&str, &str, &str)> = numstat
        .split('\0')
        .filter_map(|row| {
            let mut parts = row.trim().splitn(3, '\t');
            let (added, removed) = (parts.next()?, parts.next()?);
            Some((parts.next()?, added, removed))
        })
        .collect();
    // git() trims its output, which eats the first row's leading space.
    let row_of = Regex::new(r"^\s*(\S{1,2})\s+([\s\S]+)$").expect("pattern");
    Ok(status
        .split('\0')
        .filter_map(|row| row_of.captures(row))
        .map(|m| {
            let (code, file) = (&m[1], m[2].to_string());
            let (mut added, mut removed) = ("0".to_string(), "0".to_string());
            if let Some((_, a, r)) = counts.iter().find(|c| c.0 == file) {
                (added, removed) = (a.to_string(), r.to_string());
            } else if code == "??" {
                if let Ok(lines) = new_file(repo, &file) {
                    added = lines.map_or("-".into(), |l| l.len().to_string());
                }
            }
            let code = if code == "??" { "?".into() } else { code.chars().take(1).collect() };
            ChangedFile { file, code, added, removed }
        })
        .collect())
}

/// Local branches holding commits no remote has.
fn unpushed(repo: &str) -> Result<Vec<Unpushed>, String> {
    let mut out = Vec::new();
    for branch in git(repo, &["for-each-ref", "refs/heads", "--format=%(refname:short)"])?.split('\n').filter(|b| !b.is_empty()) {
        let commits = git(repo, &["rev-list", "--count", &format!("refs/heads/{branch}"), "--not", "--remotes"])?.parse().unwrap_or(0);
        if commits > 0 {
            out.push(Unpushed { branch: branch.into(), commits });
        }
    }
    Ok(out)
}

fn inspect(path: &str) -> Result<Repo, String> {
    let mut branch = git(path, &["branch", "--show-current"])?;
    let (files, unpushed) = (changed_files(path)?, unpushed(path)?);
    if branch.is_empty() {
        branch = format!("(detached {})", git(path, &["rev-parse", "--short", "HEAD"])?);
    }
    Ok(Repo { path: path.into(), name: repo_name(path), branch, files, unpushed, error: None })
}

pub fn changes() -> Vec<Repo> {
    each(inspect)
        .into_iter()
        .map(|(path, result)| {
            result.unwrap_or_else(|error| {
                let name = Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned();
                Repo { path, name, branch: String::new(), files: Vec::new(), unpushed: Vec::new(), error: Some(error) }
            })
        })
        .collect()
}

pub fn diff(repo: &str, file: &ChangedFile) -> Result<Vec<String>, String> {
    if file.code == "?" {
        let lines = new_file(repo, &file.file)?;
        return Ok(lines.map_or_else(|| vec![t!("changes.binary").into()], |l| l.iter().map(|l| format!("+{l}")).collect()));
    }
    let text = match git(repo, &["diff", "HEAD", "--no-renames", "--", &file.file]) {
        Ok(text) => text,
        // A repo without a commit has no HEAD: an added file's content is the change.
        Err(error) => return new_file(repo, &file.file)?.map(|l| l.iter().map(|l| format!("+{l}")).collect()).ok_or(error),
    };
    Ok(if text.is_empty() { vec![t!("changes.noDiff").into()] } else { text.split('\n').map(String::from).collect() })
}

/// A private key's changed middle lines carry no header, so the whole file is looked at: as it
/// is now and as each of `revs` has it. True too for a file that can't be looked at (too large,
/// unreadable, git fails): it may hold one.
pub fn holds_key(repo: &str, file: &str, revs: &[&str]) -> bool {
    let full = Path::new(repo).join(file);
    let now = match std::fs::symlink_metadata(&full) {
        // A link or a folder has no content of its own in a diff.
        Ok(m) if !m.is_file() => false,
        Ok(m) => m.len() > MAX_KEY_FILE_BYTES || std::fs::read(&full).map_or(true, |bytes| secrets::key(&String::from_utf8_lossy(&bytes))),
        // Deleted: only the revisions have it.
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    };
    now || revs.iter().any(|rev| key_at(repo, file, rev).unwrap_or(true))
}

fn key_at(repo: &str, file: &str, rev: &str) -> Result<bool, String> {
    if let Err(error) = git(repo, &["rev-parse", "--verify", "-q", &format!("{rev}^{{commit}}")]) {
        // Before the first commit there is nothing HEAD has.
        let unborn = rev == "HEAD" && git(repo, &["symbolic-ref", "-q", "HEAD"]).is_ok();
        return if unborn { Ok(false) } else { Err(error) };
    }
    // "<mode> <type> <object> <size>\t<path>", or nothing when the revision lacks the file.
    let entry = git(repo, &["ls-tree", "-l", "-z", rev, "--", file])?;
    let mut fields = entry.split_whitespace().skip(1);
    if fields.next() != Some("blob") {
        return Ok(false);
    }
    let size: u64 = fields.nth(1).and_then(|size| size.parse().ok()).ok_or("git ls-tree: size?")?;
    Ok(size > MAX_KEY_FILE_BYTES || secrets::key(&git(repo, &["cat-file", "blob", &format!("{rev}:{file}")])?))
}

fn write_review(note: &Path) -> Result<(), String> {
    let parsed = notes::parse(note)?;
    let first = parsed.turns.first().map_or("", |t| t.text.as_str());
    let repo = first.lines().find_map(|l| l.strip_prefix("Repo: ")).ok_or("Repo: ?")?.trim();
    let info = inspect(repo)?;
    // "Range: base...commit" asks about a branch before it is merged, else the uncommitted work.
    let range = first.lines().find_map(|l| l.strip_prefix("Range: ")).map(str::trim).filter(|r| !r.starts_with('-'));
    let mut skipped: Vec<String> = Vec::new();
    let mut parts = Vec::new();
    let mut add = |file: &str, code: &str, change: &dyn Fn() -> Result<String, String>| {
        if secrets::file(file) {
            return skipped.push(file.into());
        }
        // One unreadable file must not cost the whole review.
        let change = change().unwrap_or_else(|_| t!("changes.binary").into());
        let revs: Vec<&str> = range.map_or_else(|| vec!["HEAD"], |r| r.split("...").collect());
        if secrets::content(&change) || holds_key(repo, file, &revs) {
            skipped.push(file.into());
        } else {
            parts.push(format!("=== {code} {file}\n{change}"));
        }
    };
    match range {
        Some(range) => {
            for file in git(repo, &["diff", "--name-only", "-z", "--no-renames", range, "--"])?.split('\0').filter(|f| !f.is_empty()) {
                add(file, "M", &|| git(repo, &["diff", "--no-renames", range, "--", file]));
            }
        }
        None => {
            for f in &info.files {
                add(&f.file, &f.code, &|| diff(repo, f).map(|lines| lines.join("\n")));
            }
        }
    }
    let mut body = parts.join("\n\n");
    if let Some((cut, _)) = body.char_indices().nth(MAX_DIFF_CHARS) {
        body.truncate(cut);
        body += &format!("\n\n{}", t!("changes.truncated"));
    }
    let dir = data::dir().join("review");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let attachment = dir.join(format!("{}.diff.txt", note.file_stem().unwrap_or_default().to_string_lossy()));
    std::fs::write(&attachment, if body.is_empty() { t!("changes.noChanges") } else { &body }).map_err(|e| e.to_string())?;
    let left = if skipped.is_empty() { String::new() } else { t!("changes.secretsSkipped", files = skipped.join(", ")) };
    let task = t!("prompt.reviewTask", name = info.name, branch = info.branch, left = left);
    notes::reply(note, t!("prompt.review"), &task, &[attachment]);
    Ok(())
}

/// `hme-tui review <note>`: reviews the repo named in that note.
pub fn review(note: &Path) {
    if let Err(error) = write_review(note) {
        notes::fail(note, &error);
    }
}

pub struct Today {
    pub name: String,
    pub branch: String,
    pub commits: Vec<String>,
    pub dirty: usize,
}

fn repo_today(repo: &str) -> Result<Today, String> {
    // --author may repeat: match either my name or my email as configured for this repo.
    let authors: Vec<String> =
        ["user.name", "user.email"].iter().filter_map(|k| git(repo, &["config", k]).ok()).filter(|a| !a.is_empty()).map(|a| format!("--author={a}")).collect();
    let branch = git(repo, &["branch", "--show-current"])?;
    let mut log = String::new();
    if !authors.is_empty() {
        // A stash is kept as commits of its own, which are not work done.
        let mut args = vec!["log", "--exclude=refs/stash", "--all", "--no-merges", "--since=midnight"];
        args.extend(authors.iter().map(String::as_str));
        args.push("--pretty=%s");
        log = git(repo, &args)?;
    }
    let status = git(repo, &["status", "--porcelain"])?;
    let lines = |t: &str| t.split('\n').filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>();
    Ok(Today { name: repo_name(repo), branch, commits: lines(&log), dirty: lines(&status).len() })
}

pub struct Tasks {
    pub source: &'static str,
    /// (status, how many are open)
    pub statuses: Vec<(String, usize)>,
    pub due_soon: usize,
    pub done_today: usize,
    /// "name [status]" of those updated today.
    pub touched: Vec<String>,
}

/// `None` when no board is configured; the panel then leaves the section out.
fn task_stats() -> Result<Option<Tasks>, Fail> {
    let Some(source) = sources::tracker()? else { return Ok(None) };
    let tasks = source.tasks()?;
    let today = time::midnight_ms();
    let open: Vec<_> = tasks.iter().filter(|t| !t.finished()).collect();
    let mut statuses: Vec<(String, usize)> = Vec::new();
    for t in &open {
        let name = t.status.to_uppercase();
        match statuses.iter_mut().find(|s| s.0 == name) {
            Some(s) => s.1 += 1,
            None => statuses.push((name, 1)),
        }
    }
    Ok(Some(Tasks {
        source: source.name(),
        statuses,
        due_soon: open.iter().filter(|t| t.due.is_some_and(|d| d < today + WEEK_MS)).count(),
        done_today: tasks.iter().filter(|t| t.finished() && t.done.is_some_and(|d| d >= today)).count(),
        touched: tasks.iter().filter(|t| t.updated.is_some_and(|u| u >= today)).map(|t| format!("{} [{}]", t.name, t.status)).collect(),
    }))
}

pub struct Collected {
    pub waiting: Result<Option<Vec<Waiting>>, Fail>,
    pub created: Result<Option<Vec<Item>>, Fail>,
    pub tasks: Result<Option<Tasks>, Fail>,
    pub work: Vec<Today>,
    pub pull: &'static str,
}

/// Each source settles alone: an unreachable server still leaves tasks and commits.
pub fn collect() -> Collected {
    let connected = || -> Result<Option<sources::Forge>, Fail> {
        let choice = data::config().forge;
        if choice == "none" { Ok(None) } else { sources::forge(&choice).map(Some) }
    };
    std::thread::scope(|s| {
        let waiting = s.spawn(|| connected()?.map(|f| f.waiting()).transpose());
        let created = s.spawn(|| connected()?.map(|f| f.created_since(&time::iso(time::midnight_ms()))).transpose());
        let tasks = s.spawn(task_stats);
        let work = each(repo_today).into_iter().filter_map(|(_, r)| r.ok()).collect();
        Collected {
            waiting: waiting.join().expect("waiting"),
            created: created.join().expect("created"),
            tasks: tasks.join().expect("tasks"),
            work,
            pull: if data::config().forge == "gh" { "PR" } else { "MR" },
        }
    })
}

/// Every file below `dir` whose name ends in `suffix`.
fn files_below(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
        match entry.file_type() {
            Ok(t) if t.is_dir() => files_below(&entry.path(), suffix, out),
            _ => {
                if entry.file_name().to_string_lossy().ends_with(suffix) {
                    out.push(entry.path());
                }
            }
        }
    }
}

fn session_titles() -> Vec<String> {
    let mut files = Vec::new();
    files_below(&data::home().join(".omp").join("agent").join("sessions"), ".jsonl", &mut files);
    let midnight = time::midnight_ms();
    let mut titles: Vec<String> = Vec::new();
    for file in files {
        let fresh = std::fs::metadata(&file)
            .and_then(|m| m.modified())
            .is_ok_and(|at| at.duration_since(std::time::UNIX_EPOCH).is_ok_and(|d| d.as_millis() as i64 >= midnight));
        if !fresh {
            continue;
        }
        let mut head = Vec::new();
        if std::fs::File::open(&file).and_then(|f| f.take(2048).read_to_end(&mut head)).is_err() {
            continue;
        }
        let line = String::from_utf8_lossy(&head).split('\n').next().unwrap_or("").to_string();
        let Ok(first) = serde_json::from_str::<Value>(&line) else { continue };
        let title = text(&first["title"]);
        if text(&first["type"]) == "title" && !title.is_empty() && !titles.iter().any(|t| t == title) {
            titles.push(title.into());
        }
    }
    titles
}

/// The title and first lines of a result report, without any line that carries a key or password.
/// A report holding a private key is left out whole: the key's lines look like any other.
fn brief(report: &str) -> String {
    if secrets::key(report) {
        return String::new();
    }
    let lines: Vec<&str> = report.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```") && !secrets::content(l)).take(8).collect();
    lines.join("\n").chars().take(600).collect()
}

/// What today's handoff result reports say was done, newest first.
fn results_today() -> Vec<String> {
    let midnight = std::time::UNIX_EPOCH + Duration::from_millis(time::midnight_ms().max(0) as u64);
    let Ok(entries) = std::fs::read_dir(data::dir().join("handoff")) else { return Vec::new() };
    let mut fresh: Vec<_> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".result.md"))
        .filter_map(|e| Some((e.metadata().and_then(|m| m.modified()).ok().filter(|at| *at >= midnight)?, e.path())))
        .collect();
    fresh.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    fresh.into_iter().take(20).filter_map(|(_, path)| Some(brief(&std::fs::read_to_string(path).ok()?))).filter(|b| !b.is_empty()).collect()
}

/// The key as a whole number: "SCRUM-1" is not found in "SCRUM-12".
fn mentions(name: &str, key: &str) -> bool {
    name.match_indices(key).any(|(at, _)| !name[at + key.len()..].starts_with(|c: char| c.is_ascii_digit()))
}

/// First lines of the vault notes named after the ticket keys, for real ticket titles.
/// Faramir's reports in `Research` are left out: they quote pages from the web.
fn vault_notes(dir: &str, keys: &[String]) -> Vec<String> {
    if dir.is_empty() {
        return Vec::new();
    }
    let mut files = Vec::new();
    files_below(Path::new(dir), ".md", &mut files);
    files.retain(|f| {
        let top = f.strip_prefix(dir).ok().and_then(|p| p.components().next());
        !top.is_some_and(|c| c.as_os_str().eq_ignore_ascii_case("Research"))
    });
    keys.iter()
        .flat_map(|key| {
            files
                .iter()
                .filter(|f| mentions(&f.strip_prefix(dir).unwrap_or(f).to_string_lossy().to_uppercase(), key))
                .take(2)
                .filter_map(|f| {
                    let body = String::from_utf8_lossy(&std::fs::read(f).ok()?).into_owned();
                    let head: Vec<&str> = body.split('\n').filter(|l| !l.trim().is_empty()).take(6).collect();
                    Some(format!("{}:\n{}", f.file_name()?.to_string_lossy(), head.join("\n")))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn ticket_keys(prefix: &str, from: &str) -> Vec<String> {
    let prefix: String = prefix.to_uppercase().chars().filter(char::is_ascii_alphanumeric).collect();
    let mut keys: Vec<String> = Vec::new();
    if prefix.is_empty() {
        return keys;
    }
    for m in Regex::new(&format!(r"(?i){prefix}[-_ ]?(\d+)")).expect("pattern").captures_iter(from) {
        let key = format!("{prefix}-{}", &m[1]);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

/// Every text that goes to the model, whole: a commit subject, a title or a note's first lines.
fn scrub(value: &mut Value) {
    match value {
        Value::String(text) if secrets::content(text) => *text = t!("report.hidden").into(),
        Value::Array(list) => list.iter_mut().for_each(scrub),
        Value::Object(map) => map.values_mut().for_each(scrub),
        _ => {}
    }
}

fn facts() -> String {
    let collected = collect();
    let active: Vec<&Today> = collected.work.iter().filter(|r| !r.commits.is_empty() || r.dirty > 0).collect();
    let mentioned: Vec<&str> = active.iter().flat_map(|r| std::iter::once(r.branch.as_str()).chain(r.commits.iter().map(String::as_str))).collect();
    let keys = ticket_keys(&data::config().ticket_prefix, &mentioned.join(" "));
    let name = git(".", &["config", "--global", "user.name"]).unwrap_or_else(|_| t!("daily.me").into());
    let created = collected.created.as_ref().ok().and_then(Option::as_ref);
    let tasks = collected.tasks.as_ref().ok().and_then(Option::as_ref);
    let failed: Vec<&str> = [collected.created.as_ref().err(), collected.tasks.as_ref().err()].into_iter().flatten().map(|f| f.message.as_str()).collect();
    let mut all = json!({
        "tanggal": time::today(),
        "nama": name,
        "repo_aktif": active.iter().map(|r| json!({ "name": r.name, "branch": r.branch, "commits": r.commits, "dirty": r.dirty })).collect::<Vec<_>>(),
        "task_berubah_hari_ini": tasks.map_or_else(Vec::new, |t| t.touched.clone()),
        "mr_dibuat_hari_ini": created.map_or_else(Vec::new, |c| c.iter().map(|m| format!("{} {} [{}]", m.id, m.title, m.state)).collect()),
        "hasil_kerja_hari_ini": results_today(),
        "judul_kerja_tanpa_bukti_hasil": session_titles(),
        "catatan_vault": vault_notes(&data::config().notes_dir, &keys),
        "sumber_gagal": failed,
    });
    scrub(&mut all);
    serde_json::to_string_pretty(&all).unwrap_or_default()
}

/// A personal daily skill wins over the bundled format.
fn daily_format() -> String {
    let skill = data::home().join(".omp").join("agent").join("skills").join("daily").join("SKILL.md");
    std::fs::read_to_string(skill).unwrap_or_else(|_| t!("prompt.daily").into())
}

/// `hme-tui daily <note>`: writes the daily update as Gandalf's reply in that note.
pub fn daily(note: &Path) {
    // The rules come last, so the chosen language holds whatever the skill is written in.
    let system = format!("{}\n\n{}\n\n{}", daily_format(), t!("prompt.dailyRules"), t!("prompt.ownWork"));
    notes::reply(note, &system, &t!("prompt.dailyData", facts = facts()), &[]);
}

/// Whether a note asks what the user did today. Only such notes send today's data to the model.
pub fn asks_activity(text: &str) -> bool {
    Regex::new(r"(?is)\b(daily update|daily (hari ini|gua|gue|saya|aku|ku)|stand[- ]?up)\b|\b(buat(in|kan)?|bikin(in)?|write|my) daily(\s+(dong|gua|gue|saya|aku|ku|ya|update|report|hari ini)\b|\s*[?!.]*\s*$)|\b(hari ini|today)\b.{0,40}\b(ngapain|ngerjain|dikerjain|kerjain|did i|have i done)\b|\b(ngapain|ngerjain|dikerjain|kerjain|what did i|what have i)\b.{0,40}\b(hari ini|today)\b")
        .expect("pattern")
        .is_match(text)
}

/// For such a note: the rules to add to the system prompt, and today's data.
pub fn activity() -> (String, String) {
    let rules = format!("{}\n\n{}\n\n{}", t!("prompt.activity"), daily_format(), t!("prompt.ownWork"));
    (rules, t!("prompt.dailyData", facts = facts()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_questions_about_today_send_activity_data() {
        for asked in ["daily hari ini gua ngapain", "Hari ini gua ngapain aja?", "buatin daily dong", "what did I do today", "bahan standup", "ngerjain apa gua hari ini"] {
            assert!(super::asks_activity(asked), "{asked}");
        }
        for other in ["ide fitur buat daily limit kuota", "cuaca hari ini bagus", "today is a good day to refactor", "gimana cara kerja cache?"] {
            assert!(!super::asks_activity(other), "{other}");
        }
    }
    use super::*;

    #[test]
    fn a_report_is_cut_short_and_loses_its_secret_lines() {
        let token = format!("ghp_{}", "A1".repeat(18));
        let report = format!("# Hasil: login diperbaiki\n\ntoken = {token}\n```\nsatu\n{}", "panjang sekali\n".repeat(100));
        let short = super::brief(&report);
        assert!(short.starts_with("# Hasil: login diperbaiki\nsatu\n"), "{short}");
        assert!(!short.contains(&token) && short.lines().count() == 8, "{short}");
        assert_eq!(super::brief(&"é".repeat(2000)).chars().count(), 600);
    }

    /// A committed repo in a fresh temp folder.
    fn repo(tag: &str, files: &[(&str, &str)]) -> (PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("hme-git-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.to_string_lossy().into_owned();
        setup(&path, &["init", "-q"]);
        setup(&path, &["config", "user.name", "Test"]);
        setup(&path, &["config", "user.email", "test@example.invalid"]);
        setup(&path, &["config", "core.autocrlf", "false"]);
        for (name, body) in files {
            std::fs::write(dir.join(name), body).unwrap();
        }
        setup(&path, &["add", "-A"]);
        setup(&path, &["commit", "-qm", "first", "--allow-empty"]);
        (dir, path)
    }

    fn setup(repo: &str, args: &[&str]) {
        assert!(Command::new("git").args(["-C", repo]).args(args).output().unwrap().status.success(), "git {args:?}");
    }

    #[test]
    fn research_reports_stay_out_of_the_daily() {
        let dir = std::env::temp_dir().join(format!("hme-vault-{}", std::process::id()));
        for (folder, note) in [("Research", "from the web"), ("Tickets", "my own note")] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join("SCRUM-1.md"), note).unwrap();
        }
        let notes = vault_notes(&dir.to_string_lossy(), &["SCRUM-1".to_string()]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(notes, ["SCRUM-1.md:\nmy own note"]);
    }

    #[test]
    fn a_ticket_key_matches_whole_numbers() {
        assert!(mentions("SCRUM-1 LOGIN.MD", "SCRUM-1") && mentions("SCRUM-12/SCRUM-1.MD", "SCRUM-1"));
        assert!(!mentions("SCRUM-12.MD", "SCRUM-1"));
    }

    #[test]
    fn a_stash_is_not_a_commit_of_today() {
        let (dir, path) = repo("stash", &[("a.txt", "one\n")]);
        std::fs::write(dir.join("a.txt"), "wip\n").unwrap();
        setup(&path, &["stash"]);
        assert_eq!(repo_today(&path).unwrap().commits, ["first"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_git_command_runs_when_the_repos_programs_cannot_be_listed() {
        let out = |ok, code, timed_out| proc::Output { ok, code, timed_out, stdout: String::new(), stderr: "bad config".into() };
        assert!(listed(&out(true, Some(0), false)).is_ok() && listed(&out(false, Some(1), false)).is_ok());
        for broken in [out(false, Some(128), false), out(false, Some(129), false), out(false, None, true), out(false, Some(0), false)] {
            assert!(listed(&broken).is_err());
        }
        let (dir, path) = repo("broken", &[]);
        std::fs::write(dir.join(".git/config"), "[core\n").unwrap();
        assert!(repo_programs(&path).is_err() && git_command(&path, &["status"]).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_that_cannot_be_looked_into_counts_as_holding_a_key() {
        let big = "x\n".repeat(600_000);
        let (dir, path) = repo("unlooked", &[("big.txt", &big), ("small.txt", "one\n")]);
        assert!(holds_key(&path, "big.txt", &[]), "too large now");
        std::fs::write(dir.join("big.txt"), "short now\n").unwrap();
        assert!(holds_key(&path, "big.txt", &["HEAD"]), "too large in the commit");
        std::fs::remove_file(dir.join("small.txt")).unwrap();
        assert!(!holds_key(&path, "small.txt", &["HEAD"]), "deleted");
        std::fs::write(dir.join("new.txt"), "new\n").unwrap();
        assert!(!holds_key(&path, "new.txt", &["HEAD"]), "not committed yet");
        assert!(holds_key(&path, "new.txt", &["no-such-rev"]), "git cannot say");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_nested_repo_does_not_break_the_diffs() {
        let (dir, path) = repo("nested", &[]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let sub = dir.join("sub").to_string_lossy().into_owned();
        setup(&sub, &["init", "-q"]);
        setup(&sub, &["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "-qm", "s", "--allow-empty"]);
        let files = changed_files(&path).unwrap();
        assert_eq!(files.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["sub/"]);
        assert!(diff(&path, &files[0]).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_repo_cannot_start_programs() {
        let (dir, path) = repo("config", &[("a.txt", "one\n")]);
        let marker = dir.join("ran.txt").to_string_lossy().replace('\\', "/");
        setup(&path, &["config", "core.fsmonitor", &format!("echo x >> '{marker}'")]);
        setup(&path, &["config", "diff.external", &format!("echo x >> '{marker}'; true")]);
        std::fs::create_dir_all(dir.join(".git/hooks")).unwrap();
        std::fs::write(dir.join(".git/hooks/post-index-change"), format!("#!/bin/sh\necho x >> '{marker}'\n")).unwrap();
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        changed_files(&path).unwrap();
        assert!(git(&path, &["diff", "HEAD"]).unwrap().contains("+two"));
        git(&path, &["log", "-p"]).unwrap();
        assert!(!dir.join("ran.txt").exists(), "the repo's own settings ran a program");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_repos_filters_and_signature_checker_do_not_run() {
        let (dir, path) = repo("filters", &[("a.txt", "one\n")]);
        let marker = dir.join(".git/ran.txt").to_string_lossy().replace('\\', "/");
        let run = format!("echo x >> '{marker}'; cat");
        // "=" in a filter's name can't slip past.
        for name in ["evil", "e=vil"] {
            for kind in ["clean", "smudge"] {
                setup(&path, &["config", &format!("filter.{name}.{kind}"), &run]);
            }
        }
        setup(&path, &["config", "gpg.program", &dir.join(".git/gpg.cmd").to_string_lossy().replace('\\', "/")]);
        std::fs::write(dir.join(".git/gpg.cmd"), format!("@echo x >> \"{}\"\r\n@exit /b 1\r\n", marker.replace('/', "\\"))).unwrap();
        setup(&path, &["config", "log.showSignature", "true"]);
        setup(&path, &["config", "merge.verifySignatures", "false"]);
        std::fs::write(dir.join(".git/info/attributes"), "a.txt filter=evil\nb.txt filter=e=vil\n").unwrap();
        // A commit that claims to be signed, so `log` would ask the checker about it.
        let tree = git(&path, &["rev-parse", "HEAD^{tree}"]).unwrap();
        let signed = format!("tree {tree}\nauthor T <t@x.invalid> 0 +0000\ncommitter T <t@x.invalid> 0 +0000\ngpgsig -----BEGIN PGP SIGNATURE-----\n \n abc\n -----END PGP SIGNATURE-----\n\nsigned\n");
        std::fs::write(dir.join(".git/signed"), signed).unwrap();
        let out = Command::new("git").args(["-C", &path, "hash-object", "-t", "commit", "-w", ".git/signed"]).output().unwrap();
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        std::fs::write(dir.join("a.txt"), "two\n").unwrap();
        std::fs::write(dir.join("b.txt"), "new\n").unwrap();
        changed_files(&path).unwrap();
        assert!(git(&path, &["diff", "HEAD"]).unwrap().contains("+two"));
        git(&path, &["log", "-p", &id]).unwrap();
        assert!(!dir.join(".git/ran.txt").exists(), "the repo's own settings ran a program");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_changed_line_inside_a_private_key_is_caught() {
        // Put together here so this file holds no key header.
        let key = format!("-----BEGIN RSA {} KEY-----\n{}-----END-----\n", "PRIVATE", "AAAAaaaa\n".repeat(20));
        let (dir, path) = repo("key", &[("deploy.yaml", &key), ("plain.yaml", "a: 1\n")]);
        std::fs::write(dir.join("deploy.yaml"), key.replacen("AAAAaaaa\n-----END", "BBBBbbbb\n-----END", 1)).unwrap();
        assert!(!secrets::content(&git(&path, &["diff", "HEAD"]).unwrap()), "the hunk itself looks harmless");
        assert!(holds_key(&path, "deploy.yaml", &["HEAD"]));
        assert!(!holds_key(&path, "plain.yaml", &["HEAD"]));
        std::fs::remove_file(dir.join("deploy.yaml")).unwrap();
        assert!(holds_key(&path, "deploy.yaml", &["HEAD"]), "also when only the commit has it");
        assert_eq!(brief(&format!("# Done\n{key}")), "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn no_text_for_the_model_keeps_a_token() {
        let token = format!("ghp_{}", "A1".repeat(18));
        let mut all = json!({ "repo_aktif": [{ "commits": [format!("use {token}"), "fix"] }], "catatan_vault": [format!("a.md:\n{token}")] });
        scrub(&mut all);
        let text = all.to_string();
        assert!(!text.contains(&token) && text.contains("\"fix\""), "{text}");
    }

    #[test]
    fn a_file_name_is_not_a_pattern() {
        let (dir, path) = repo("pattern", &[("a[1].txt", "x\n"), ("a1.txt", "y\n")]);
        std::fs::write(dir.join("a[1].txt"), "x2\n").unwrap();
        std::fs::write(dir.join("a1.txt"), "other\n").unwrap();
        let text = git(&path, &["diff", "HEAD", "--", "a[1].txt"]).unwrap();
        assert!(text.contains("+x2") && !text.contains("+other"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
