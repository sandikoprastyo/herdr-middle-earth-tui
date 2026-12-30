//! "Sepasang mata": when an agent finishes a turn that changed files, a second run checks its
//! report against the diff and leaves the verdict in the Inbox. Off unless chosen: it spends
//! quota. Mirrors src/eye.ts.
use crate::sessions::{self, Session};
use crate::{data, fellowship, notes, secrets, work};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MAX_CHARS: usize = 120_000;

fn edited_since(session: &Session) -> impl Iterator<Item = &PathBuf> {
    session.edits.iter().filter(|(_, at)| **at >= session.asked).map(|(file, _)| file)
}

/// Called by the status line; returns the turn it asked a review for, if it asked for one.
pub fn request(agent: &Value, who: &str, reviewed: Option<u64>) -> Option<u64> {
    let session = sessions::read(agent)?;
    if session.asked == 0 || reviewed == Some(session.asked) || edited_since(&session).next().is_none() {
        return None;
    }
    let log = sessions::file_of(agent)?;
    let title: String = session.title.lines().next().unwrap_or("").chars().take(80).collect();
    let text = format!("{}\nSession: {}", t!("eye.title", who = who, task = title), log.display());
    match notes::create(&text) {
        Ok(note) => notes::ask(&note, "eye"),
        Err(error) => eprintln!("{error}"),
    }
    Some(session.asked)
}

/// What the turn changed, per repo: what is still uncommitted and what it committed.
fn changes(session: &Session) -> Result<String, String> {
    let mut repos: BTreeMap<&Path, Vec<String>> = BTreeMap::new();
    for file in edited_since(session) {
        let Some(root) = file.parent().and_then(fellowship::root_of) else { continue };
        let Ok(relative) = file.strip_prefix(root) else { continue };
        let relative = relative.to_string_lossy().replace('\\', "/");
        repos.entry(root).or_default().push(relative);
    }
    let mut parts = Vec::new();
    let mut skipped = Vec::new();
    for (root, mut files) in repos {
        files.sort();
        parts.push(format!("### Repo {}", root.file_name().unwrap_or_default().to_string_lossy()));
        let repo = root.to_string_lossy();
        let since = format!("--since=@{}", session.asked / 1000);
        let uncommitted = work::changed_files(&repo)?;
        for file in files {
            if secrets::file(&file) {
                skipped.push(file);
                continue;
            }
            let mut found = Vec::new();
            let committed = work::git(&repo, &["log", &since, "-p", "--no-renames", "--pretty=commit %h %s", "--", &file])?;
            if !committed.is_empty() {
                found.push(committed);
            }
            if let Some(f) = uncommitted.iter().find(|f| f.file == file) {
                found.push(format!("=== uncommitted: {} {}\n{}", f.code, f.file, work::diff(&repo, f)?.join("\n")));
            }
            let change = found.join("\n\n");
            if secrets::content(&change) {
                skipped.push(file);
            } else if !change.is_empty() {
                parts.push(change);
            }
        }
    }
    if !skipped.is_empty() {
        parts.push(t!("changes.secretsSkipped", files = skipped.join(", ")).trim().to_string());
    }
    Ok(parts.join("\n\n"))
}

fn write_review(note: &Path) -> Result<(), String> {
    let parsed = notes::parse(note)?;
    let first = parsed.turns.first().map_or("", |t| t.text.as_str());
    let log = first.lines().find_map(|l| l.strip_prefix("Session: ")).ok_or("Session: ?")?.trim();
    let session = sessions::read(&json!({ "agent_session": { "kind": "path", "value": log } })).ok_or_else(|| format!("{log}: ?"))?;
    let mut body = changes(&session)?;
    if let Some((cut, _)) = body.char_indices().nth(MAX_CHARS) {
        body.truncate(cut);
        body += &format!("\n\n{}", t!("eye.truncated"));
    }
    let dir = data::dir().join("review");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let attachment = dir.join(format!("{}.diff.txt", note.file_stem().unwrap_or_default().to_string_lossy()));
    std::fs::write(&attachment, if body.is_empty() { t!("eye.noDiff") } else { &body }).map_err(|e| e.to_string())?;
    let report = if session.report.is_empty() { t!("eye.noReport") } else { &session.report };
    notes::omp(note, t!("prompt.eye"), &t!("prompt.eyeTask", task = session.title, report = report), &[attachment]);
    Ok(())
}

/// `menu eye <note>`: reviews the session named in that note.
pub fn review(note: &Path) {
    if let Err(error) = write_review(note) {
        notes::fail(note, &error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_secret_files_out_of_the_second_look() {
        let dir = std::env::temp_dir().join(format!("hme-eye-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir).args(args).output().unwrap().status.success());
        git(&["init", "-q"]);
        git(&["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "-qm", "s", "--allow-empty"]);
        // Put together here so this file holds nothing shaped like a real token.
        let token = format!("ghp_{}", "A1".repeat(18));
        let files = [("plain.txt", "hello-plain".to_string()), ("notes.txt", format!("key {token}")), (".npmrc", "registry-secret".to_string())];
        let mut session = Session { asked: 1000, ..Default::default() };
        for (name, body) in &files {
            std::fs::write(dir.join(name), body).unwrap();
            session.edits.insert(dir.join(name), 2000);
        }
        let text = changes(&session).unwrap();
        assert!(text.contains("hello-plain"), "{text}");
        assert!(!text.contains(&token) && !text.contains("registry-secret"), "{text}");
        assert!(text.contains(".npmrc, notes.txt") || text.contains("notes.txt, .npmrc"), "{text}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
