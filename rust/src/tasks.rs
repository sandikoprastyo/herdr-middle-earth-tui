//! `hme-tui tasks`: the open tracker tasks, one JSON object a line, for the /task command in extras/.
use crate::sources::{self, Task};
use serde_json::json;

const DESCRIPTION_SHOWN: usize = 1500;

/// Finished tasks are left out, also columns a workflow only names that way.
fn open_lines(tasks: Vec<Task>) -> Vec<String> {
    // Whole words, so "Incomplete" stays; "Belum Selesai" and "Not Done" are open too.
    let closed = regex_lite::Regex::new(r"(?i)\b(closed|done|completed?|selesai)\b").expect("pattern");
    let denied = regex_lite::Regex::new(r"(?i)\b(not|belum|tidak)\b").expect("pattern");
    sources::board(tasks.into_iter().filter(|t| !t.finished()).collect())
        .into_iter()
        .filter(|(status, _)| !closed.is_match(status) || denied.is_match(status))
        .flat_map(|(status, tasks)| {
            tasks.into_iter().map(move |task| {
                let desc: String = task.description.chars().take(DESCRIPTION_SHOWN).collect();
                json!({ "id": task.id, "status": status, "name": task.name, "list": task.list, "url": task.url, "desc": desc }).to_string()
            })
        })
        .collect()
}

/// Failures are printed, not returned: the agent reading this acts on the words.
pub fn print() {
    let tasks = sources::tracker().and_then(|tracker| tracker.map(|t| t.tasks()).transpose());
    match tasks {
        Ok(None) => println!("NO_TRACKER"),
        Ok(Some(tasks)) => open_lines(tasks).iter().for_each(|line| println!("{line}")),
        Err(fail) => println!("ERROR {}", fail.message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_that_only_contains_a_done_word_is_open() {
        let lines = |status: &str| open_lines(vec![Task { status: status.into(), kind: "custom".into(), ..Task::default() }]).len();
        for open in ["Belum Selesai", "Incomplete", "Not Done", "Abandoned"] {
            assert_eq!(lines(open), 1, "{open}");
        }
        for closed in ["Done", "Sudah Selesai", "Completed", "Closed - won't do"] {
            assert_eq!(lines(closed), 0, "{closed}");
        }
    }

    #[test]
    fn lists_only_open_tasks() {
        let task = |id: &str, status: &str, kind: &str| Task {
            id: id.into(),
            status: status.into(),
            kind: kind.into(),
            name: format!("task {id}"),
            description: "d".repeat(2000),
            ..Task::default()
        };
        let lines = open_lines(vec![task("A-1", "to do", "open"), task("A-2", "shipped", "done"), task("A-3", "Selesai", "custom")]);
        assert_eq!(lines.len(), 1);
        let line: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!((line["id"].as_str(), line["status"].as_str()), (Some("A-1"), Some("TO DO")));
        assert_eq!(line["desc"].as_str().map(str::len), Some(1500));
    }
}
