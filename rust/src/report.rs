//! "Auto report": when an agent finishes a turn, a three-line note lands in the Inbox: what got
//! done, what was not tested, and where it is. No model: it is read from git and from the
//! `*.result.md` the agent left in the handoff folder. The agent's screen is never copied.
use crate::herdr::text;
use crate::sessions::{self, Session};
use crate::{data, fellowship, notes, secrets, work};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const SUBJECTS_SHOWN: usize = 3;
const LINE_CHARS: usize = 300;

fn modified_ms(path: &Path) -> Option<u64> {
    let at = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(at.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64)
}

struct Repo {
    name: String,
    branch: String,
    head: String,
    commits: Vec<String>,
    /// Uncommitted files written since the turn began.
    changed: usize,
}

/// The repo as this turn left it; nothing when the turn did not touch it.
fn look(root: &Path, since: u64) -> Option<Repo> {
    let path = root.to_string_lossy();
    // Fails on a repo without commits, which then has none to report.
    let log = work::git(&path, &["log", &format!("--since=@{}", since / 1000), "--format=%s", "HEAD"]).unwrap_or_default();
    let commits: Vec<String> = log.lines().filter(|l| !l.is_empty()).map(String::from).collect();
    let changed = work::changed_files(&path)
        .unwrap_or_default()
        .iter()
        .filter(|f| modified_ms(&root.join(&f.file)).is_some_and(|at| at >= since))
        .count();
    if commits.is_empty() && changed == 0 {
        return None;
    }
    Some(Repo {
        name: root.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        branch: work::git(&path, &["branch", "--show-current"]).unwrap_or_default(),
        head: work::git(&path, &["rev-parse", "--short", "HEAD"]).unwrap_or_default(),
        commits,
        changed,
    })
}

/// The result file this turn wrote. An agent with a log must have written or named it (or the
/// brief it answers); one without a log gets it only when no other is as new.
fn result_file(handoff: &Path, since: u64, session: Option<&Session>) -> Option<PathBuf> {
    let mut fresh: Vec<(u64, PathBuf)> = std::fs::read_dir(handoff)
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(".result.md")))
        .filter_map(|p| Some((modified_ms(&p)?, p)))
        .filter(|(at, _)| *at >= since)
        .collect();
    fresh.sort();
    let Some(session) = session else {
        return (fresh.len() == 1).then(|| fresh.remove(0).1);
    };
    let mine = |file: &Path| {
        let name = file.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        let brief = name.replace(".result.md", ".md");
        let named = |words: &str| {
            let words = words.to_lowercase();
            words.contains(&name) || words.contains(&brief)
        };
        session.edits.keys().any(|e| e.to_string_lossy().to_lowercase() == file.to_string_lossy().to_lowercase())
            || named(&session.title)
            || named(&session.report)
    };
    fresh.into_iter().rev().map(|(_, p)| p).find(|p| mine(p))
}

/// What the result file says was not tested: the lines under such a heading, or after "…:".
fn untested(result: &str) -> Option<String> {
    let mark = regex_lite::Regex::new(r"(?i)^\s*(#+\s*|\*\*)?(belum (di)?(tes|uji)\w*|not (yet )?tested|untested)\b[^:]*(:\s*(.*))?$").expect("pattern");
    let mut lines = result.lines();
    let found = lines.find_map(|l| mark.captures(l))?;
    let plain = |l: &str| l.trim().trim_start_matches(['-', '*']).trim().replace(['*', '`'], "");
    if let Some(same) = found.get(7).map(|m| plain(m.as_str())).filter(|s| !s.is_empty()) {
        return Some(same);
    }
    let below: Vec<String> = lines.skip_while(|l| l.trim().is_empty()).take_while(|l| !l.trim().is_empty() && !l.starts_with('#')).map(plain).collect();
    (!below.is_empty()).then(|| below.join("; "))
}

/// One line of the note: short, and never a token or a key.
fn safe(line: String) -> String {
    if secrets::content(&line) {
        return t!("report.hidden").into();
    }
    // A commit subject must not bring up the VPN button under a note signed as Gandalf.
    let line = line.replace("[[VPN]]", "[VPN]");
    match line.char_indices().nth(LINE_CHARS) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line,
    }
}

/// The three lines, or nothing when the turn left no commit, change or result file.
fn compose(who: &str, since: u64, cwd: &str, session: Option<&Session>, handoff: &Path) -> Option<String> {
    let mut roots: Vec<&Path> = Vec::new();
    let edited = session.into_iter().flat_map(|s| s.edits.iter().filter(|(_, at)| **at >= since).filter_map(|(file, _)| file.parent()));
    for place in edited.chain((!cwd.is_empty()).then(|| Path::new(cwd))) {
        if let Some(root) = fellowship::root_of(place).filter(|r| !roots.contains(r)) {
            roots.push(root);
        }
    }
    roots.sort_unstable();
    let repos: Vec<Repo> = roots.into_iter().filter_map(|r| look(r, since)).collect();
    let file = result_file(handoff, since, session);
    if repos.is_empty() && file.is_none() {
        return None;
    }

    let subjects: Vec<&str> = repos.iter().flat_map(|r| r.commits.iter().map(String::as_str)).collect();
    let changed: usize = repos.iter().map(|r| r.changed).sum();
    let mut done = Vec::new();
    if !subjects.is_empty() {
        let shown = subjects.iter().take(SUBJECTS_SHOWN).copied().collect::<Vec<_>>().join("; ");
        let more = subjects.len().saturating_sub(SUBJECTS_SHOWN);
        done.push(if more > 0 { format!("{shown} (+{more})") } else { shown });
    }
    if changed > 0 {
        done.push(t!("report.uncommitted", count = changed));
    }
    if done.is_empty() {
        done.push(t!("report.onlyResult").into());
    }

    let name = file.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().into_owned());
    let not_tested = match &name {
        None => t!("report.noResult").into(),
        Some(name) => std::fs::read_to_string(file.as_ref()?).ok().as_deref().and_then(untested).unwrap_or_else(|| t!("report.notStated", file = name)),
    };
    let mut places: Vec<String> = repos
        .iter()
        .map(|r| {
            let branch = if r.branch.is_empty() { "detached" } else { &r.branch };
            format!("{}: {branch} @ {}", r.name, r.head)
        })
        .collect();
    places.extend(name);
    Some(
        [
            safe(t!("report.done", who = who, what = done.join(" · "))),
            safe(t!("report.untested", what = not_tested)),
            safe(t!("report.where", what = places.join(" · "))),
        ]
        .join("\n"),
    )
}

/// True for the first to ask about this turn of this pane, also across runs at the same moment.
pub fn claim(dir: &Path, pane: &str, turn: u64) -> bool {
    let pane: String = pane.chars().filter(char::is_ascii_alphanumeric).collect();
    std::fs::create_dir_all(dir).is_ok() && std::fs::File::create_new(dir.join(format!("{pane}-{turn}"))).is_ok()
}

/// `hme-tui report <json>`, started by the status line: `agent` as Herdr lists it, `who`, and
/// `began`, when it started working.
pub fn run(job: &str) -> Result<(), String> {
    let job: Value = serde_json::from_str(job).map_err(|e| format!("report: {e}"))?;
    let agent = &job["agent"];
    let session = sessions::read(agent).filter(|s| s.asked > 0);
    let since = session.as_ref().map(|s| s.asked).or_else(|| job["began"].as_u64()).ok_or("report: began?")?;
    let handoff = data::dir().join("handoff");
    let Some(body) = compose(text(&job["who"]), since, text(&agent["cwd"]), session.as_ref(), &handoff) else { return Ok(()) };
    if !claim(&data::dir().join("reports"), text(&agent["pane_id"]), since) {
        return Ok(());
    }
    // Signed as Gandalf, so it counts as unread and can be answered.
    let file = notes::dir().join(format!("{}.md", crate::time::file_stamp(crate::time::now_ms())));
    std::fs::create_dir_all(notes::dir()).map_err(|e| e.to_string())?;
    notes::append(&file, "Gandalf", &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hme-report-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("handoff")).unwrap();
        std::fs::create_dir_all(dir.join("repo")).unwrap();
        dir
    }

    fn git(repo: &Path, args: &[&str]) {
        let mut all = vec!["-c", "user.name=T", "-c", "user.email=t@example.invalid"];
        all.extend(args);
        assert!(Command::new("git").arg("-C").arg(repo).args(&all).output().unwrap().status.success(), "git {args:?}");
    }

    fn now() -> u64 {
        crate::status::now()
    }

    #[test]
    fn three_lines_from_git_and_the_result_file() {
        let dir = temp("lines");
        let repo = dir.join("repo");
        git(&repo, &["init", "-q", "-b", "feat/x"]);
        let since = now() - 5_000;
        git(&repo, &["commit", "-qm", "fix login", "--allow-empty"]);
        std::fs::write(repo.join("new.txt"), "x").unwrap();
        let result = dir.join("handoff").join("1-a.result.md");
        std::fs::write(&result, "# Done\n## Belum dites\n\n- the UAC path\n- `real` omp\n\n## Other\n- no").unwrap();
        let note = compose("Sam", since, &repo.to_string_lossy(), None, &dir.join("handoff")).unwrap();
        let lines: Vec<&str> = note.lines().collect();
        assert_eq!(lines.len(), 3, "{note}");
        assert!(lines[0].contains("Sam") && lines[0].contains("fix login") && lines[0].contains('1'), "{note}");
        assert!(lines[1].contains("the UAC path; real omp"), "{note}");
        assert!(lines[2].contains("repo: feat/x @ ") && lines[2].contains("1-a.result.md"), "{note}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_turn_that_left_nothing_says_nothing() {
        let dir = temp("quiet");
        let repo = dir.join("repo");
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("old.txt"), "dirty before the turn").unwrap();
        git(&repo, &["commit", "-qm", "old", "--allow-empty"]);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert_eq!(compose("Sam", now(), &repo.to_string_lossy(), None, &dir.join("handoff")), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_logged_agent_takes_only_its_own_result_file() {
        let dir = temp("own");
        let handoff = dir.join("handoff");
        std::fs::write(handoff.join("1-mine.result.md"), "a").unwrap();
        std::fs::write(handoff.join("2-other.result.md"), "b").unwrap();
        assert_eq!(result_file(&handoff, 0, None), None, "two as new: a guess");
        let session = Session { title: r"Baca C:\x\handoff\1-mine.md lalu kerjakan".into(), ..Default::default() };
        assert_eq!(result_file(&handoff, 0, Some(&session)), Some(handoff.join("1-mine.result.md")));
        assert_eq!(result_file(&handoff, 0, Some(&Session::default())), None);
        assert_eq!(result_file(&handoff, now() + 60_000, Some(&session)), None, "older than the turn");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn one_note_per_turn_and_no_secrets() {
        let dir = temp("claim");
        assert!(claim(&dir, "w1:p1", 5));
        assert!(!claim(&dir, "w1:p1", 5));
        assert!(claim(&dir, "w1:p1", 6) && claim(&dir, "w1:p2", 5));
        // Put together here so this file holds nothing shaped like a real token.
        let token = format!("ghp_{}", "A1".repeat(18));
        assert!(!safe(format!("fix: use {token}")).contains(&token));
        assert_eq!(safe("fix [[VPN]]".into()), "fix [VPN]");
        assert_eq!(untested("Belum dites: klik UI"), Some("klik UI".into()));
        assert_eq!(untested("all good"), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
