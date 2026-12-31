//! PR, Issue, Kanban, Ringkasan and Changes.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use crate::data::{self, config};
use crate::width::{cells, chunks};
use crate::herdr::text;
use crate::sources::{self, Fail};
use super::panels::Merging;
use crate::merge;
use crate::work::{self, ChangedFile, Collected, Repo};

pub struct Entry {
    pub url: String,
    pub title: String,
    pub head: String,
}

pub struct Board {
    pub sections: Vec<(String, Vec<Entry>)>,
    pub empty: Option<&'static str>,
}

pub struct Summary {
    collected: Collected,
    /// Agent statuses.
    workers: Vec<String>,
    usage: String,
    error: Option<String>,
}

pub type Changes = Vec<Repo>;

static DIFFS: AtomicU64 = AtomicU64::new(0);

pub struct OpenDiff {
    /// Which request its lines answer: two repos can hold the same file name.
    id: u64,
    name: String,
    file: String,
    lines: Option<Vec<String>>,
}

impl OpenDiff {
    fn new(name: String, file: String) -> Self {
        OpenDiff { id: DIFFS.fetch_add(1, Ordering::Relaxed), name, file, lines: None }
    }

    /// Takes the lines only when they answer this request.
    fn accept(&mut self, id: u64, lines: Vec<String>) {
        if self.id == id {
            self.lines = Some(lines);
        }
    }
}

/// "repo#12" as "#12 · draft · repo": a long name must not push the number off the line.
fn head_of(id: &str, draft: bool) -> String {
    let (repo, number) = id.split_at(id.rfind(['#', '!']).unwrap_or(0));
    [number, if draft { "draft" } else { "" }, repo].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn board(view: &str) -> Result<Board, Fail> {
    let item = |url: String, title: String, head: String| Entry { url, title, head };
    let sections = match view {
        "PR" => {
            let host = sources::forge(&config().forge)?;
            let (pulls, waiting) = std::thread::scope(|s| {
                let pulls = s.spawn(|| host.pulls());
                let waiting = host.waiting();
                (pulls.join().expect("pulls"), waiting)
            });
            let pulls = pulls?.into_iter().map(|p| item(p.url, p.title, head_of(&p.id, p.draft))).collect();
            let waiting = waiting?.into_iter().map(|w| item(w.url, w.title, {
                let kind = if w.kind == "review_requested" { t!("board.reviewRequested").into() } else { w.kind.replace('_', " ") };
                format!("{kind} · {}", w.project)
            })).collect();
            vec![(t!("board.openPulls", pull = host.pull()), pulls), (t!("board.waiting").into(), waiting)]
        }
        "Issue" => {
            let issues = sources::forge(&config().forge)?.issues(false)?;
            vec![(t!("board.openIssues").into(), issues.into_iter().map(|i| item(i.url, i.title, head_of(&i.id, false))).collect())]
        }
        _ => {
            let Some(source) = sources::tracker()? else {
                return Ok(Board { sections: Vec::new(), empty: Some(t!("board.kanbanOff")) });
            };
            sources::board(source.tasks()?)
                .into_iter()
                .map(|(status, tasks)| {
                    let entries = tasks.into_iter().map(|t| {
                        let head = [t.list.as_str(), t.priority.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                        item(t.url, t.name, head)
                    });
                    (status, entries.collect())
                })
                .collect()
        }
    };
    Ok(Board { sections, empty: None })
}

impl Ui {
    pub(super) fn load_board(&self) {
        let view = self.view();
        // A slow answer for a view already left is dropped.
        self.background(
            move || board(view),
            move |ui, result| {
                if ui.view() == view {
                    ui.data.board = Some(result);
                }
            },
        );
    }

    pub(super) fn board_lines(&self, width: usize) -> Vec<Line> {
        let reload = button(t!("common.reload"), DIM, Ui::reload);
        let loaded = match &self.data.board {
            None => return vec![line(t!("common.loading"), DIM)],
            Some(Err(fail)) => {
                let mut out: Vec<Line> = wrapped(&fail.message, width, BAD).collect();
                // Only the forge can be behind a VPN, so only its failures offer the button.
                if fail.offline {
                    out.extend(self.vpn_lines(width));
                }
                out.push(gap());
                if fail.setup {
                    out.push(button(t!("board.openSettings"), ACCENT, |ui| ui.show("Setting")));
                    if self.view() == "Kanban" {
                        out.push(button(t!("settings.openToken"), DIM, Ui::open_token));
                    }
                }
                out.push(reload);
                return out;
            }
            Some(Ok(board)) => board,
        };
        let mut out = Vec::new();
        for (title, entries) in &loaded.sections {
            out.push(line(format!("{title} ({})", entries.len()), ACCENT));
            if entries.is_empty() {
                out.push(line(format!("  {}", t!("board.empty")), DIM));
            }
            for entry in entries {
                let open = |url: String| move |ui: &mut Ui| ui.report(proc::browse(&url), t!("notice.browser"));
                out.push(link(clip(&entry.head, width), DIM, open(entry.url.clone())));
                let room = width.saturating_sub(2);
                let mut title = wrap(&entry.title, room);
                if title.len() > 2 {
                    let rest = title.split_off(1).join(" ");
                    title.push(clip(&rest, room));
                }
                out.extend(title.into_iter().map(|part| link(format!("  {part}"), "0", open(entry.url.clone()))));
            }
            out.push(gap());
        }
        if loaded.sections.is_empty() {
            out.extend(wrapped(loaded.empty.unwrap_or(t!("board.nothingAssigned")), width, DIM));
            out.push(gap());
        }
        out.push(reload);
        out
    }

    pub(super) fn load_summary(&self) {
        self.background(
            || {
                std::thread::scope(|s| {
                    let agents = s.spawn(herdr::agents);
                    let collected = work::collect();
                    let (workers, error) = match agents.join().expect("agents") {
                        Ok(reply) => (list(&reply["agents"]).iter().map(|a| text(&a["agent_status"]).to_string()).collect(), None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    let usage = data::read_json(&data::dir().join("usage.json")).and_then(|u| u["text"].as_str().map(String::from)).unwrap_or_default();
                    Summary { collected, workers, usage, error }
                })
            },
            |ui, summary| ui.data.summary = Some(summary),
        );
    }

    fn make_daily(&mut self) {
        let text = t!("daily.noteTitle", date = crate::time::today());
        self.show("Inbox");
        self.start_note(&text, "daily");
    }

    pub(super) fn summary_lines(&self, width: usize) -> Vec<Line> {
        let Some(loaded) = &self.data.summary else { return vec![line(t!("summary.loading"), DIM)] };
        let Collected { waiting, created, tasks, work, pull } = &loaded.collected;
        let row = |text: String, style| line(clip(&format!("  {text}"), width), style);
        // What needs a look is read in full.
        let go = |text: String, target: &'static str, style| {
            wrap(&text, width.saturating_sub(2)).into_iter().map(move |part| link(format!("  {part}"), style, move |ui| ui.show(target)))
        };
        let failed = |fail: &Fail| wrap(&fail.message, width.saturating_sub(2)).into_iter().map(|t| line(format!("  {t}"), BAD)).collect::<Vec<_>>();
        let count = |status: &str| loaded.workers.iter().filter(|s| *s == status).count();
        let unread = self.inbox.iter().filter(|n| n.unread && n.attachments.is_empty()).count();

        // Herdr not answering costs the worker counts only; the rest is still shown.
        let mut out: Vec<Line> = loaded.error.iter().flat_map(|error| wrapped(error, width, BAD)).collect();
        let answered = loaded.error.is_none();
        out.push(line(t!("summary.needsYou"), ACCENT));
        match waiting {
            Err(fail) => out.extend(failed(fail)),
            Ok(Some(todos)) => {
                let reviews = todos.iter().filter(|t| t.kind == "review_requested").count();
                out.extend(go(t!("summary.reviews", count = reviews, pull = pull), "PR", if reviews > 0 { WARN } else { DIM }));
            }
            Ok(None) => {}
        }
        out.extend(go(t!("summary.unread", count = unread), "Inbox", if unread > 0 { WARN } else { DIM }));
        if answered {
            out.extend(go(t!("summary.blocked", count = count("blocked")), "Worker", if count("blocked") > 0 { BAD } else { DIM }));
        }
        out.push(gap());

        match tasks {
            Err(fail) => {
                out.push(line("TASK", ACCENT));
                out.extend(failed(fail));
                out.push(gap());
            }
            Ok(Some(tasks)) => {
                out.push(line(format!("TASK ({})", tasks.source), ACCENT));
                for (status, total) in &tasks.statuses {
                    out.extend(go(format!("{total} {status}"), "Kanban", "0"));
                }
                let style = if tasks.due_soon > 0 { WARN } else { DIM };
                out.extend(go(t!("summary.dueSoon", count = tasks.due_soon), "Kanban", style));
                out.push(gap());
            }
            Ok(None) => {}
        }

        out.push(line(t!("summary.today"), ACCENT));
        let committed: Vec<_> = work.iter().filter(|r| !r.commits.is_empty()).collect();
        let commits: usize = committed.iter().map(|r| r.commits.len()).sum();
        out.push(row(t!("summary.commits", commits = commits, repos = committed.len()), "0"));
        for r in committed {
            out.push(row(format!("  {}: {}", r.name, r.commits.len()), DIM));
        }
        if let Ok(Some(tasks)) = tasks {
            out.push(row(t!("summary.done", count = tasks.done_today), "0"));
        }
        if let Ok(Some(created)) = created {
            out.push(row(t!("summary.created", count = created.len(), pull = pull), "0"));
        }

        out.push(gap());
        out.push(line("WORKER", ACCENT));
        if answered {
            out.extend(go(t!("summary.workers", working = count("working"), idle = count("idle") + count("done")), "Worker", "0"));
        }
        if !loaded.usage.is_empty() {
            out.push(row(loaded.usage.clone(), DIM));
        }
        out.extend([gap(), button(t!("daily.button"), ACCENT, Ui::make_daily), button(t!("common.reload"), DIM, Ui::reload)]);
        out
    }

    pub(super) fn load_changes(&self) {
        self.background(work::changes, |ui, repos| ui.data.changes = Some(repos));
        // Its own job: merge checks must not hold up the list of files.
        self.background(|| merge::list(&work::repos()), |ui, merges| ui.data.merges = Some(merges));
    }

    fn run_merge(&mut self) {
        // A second click on a slow merge starts nothing.
        let Some(merging) = self.data.merging.as_mut().filter(|m| m.result.is_none()) else { return };
        merging.result = Some(None);
        let candidate = merging.candidate.clone();
        let (path, tip) = (candidate.path.clone(), candidate.tip.clone());
        self.background(
            move || merge::run(&candidate),
            move |ui, result| {
                if let Some(merging) = &mut ui.data.merging {
                    merging.accept(&path, &tip, result);
                }
            },
        );
    }

    fn merging_lines(&self, merging: &Merging, width: usize) -> Vec<Line> {
        let c = &merging.candidate;
        let mut out = vec![line(clip(&c.repo, width), ACCENT)];
        out.extend(wrapped(&t!("merge.ask", branch = c.branch, base = c.base, commits = c.commits), width, "1"));
        out.extend(wrapped(c.target.as_deref().unwrap_or_default(), width, DIM));
        out.push(gap());
        let close = |ui: &mut Ui| {
            ui.data.merging = None;
            ui.scroll = 0;
            ui.load();
        };
        match &merging.result {
            None => {
                out.push(button(t!("merge.yes"), GOOD, Ui::run_merge));
                out.push(button(t!("common.cancel"), DIM, close));
            }
            Some(None) => out.push(line(t!("merge.running"), WARN)),
            Some(Some(result)) => {
                let (said, style) = match result {
                    Ok(said) => (said, GOOD),
                    Err(error) => (error, BAD),
                };
                out.extend(wrapped(said, width, style));
                out.push(gap());
                out.push(button(t!("common.close"), DIM, close));
            }
        }
        out
    }

    fn merge_lines(&self, width: usize) -> Vec<Line> {
        let Some(candidates) = self.data.merges.as_ref().filter(|c| !c.is_empty()) else { return Vec::new() };
        let mut out = vec![line(t!("merge.title", count = candidates.len()), ACCENT)];
        for c in candidates {
            out.extend(wrapped(&format!("{} · {} → {}", c.repo, c.branch, c.base), width, "1"));
            if c.conflicts.is_empty() {
                out.push(line(clip(&t!("merge.commits", commits = c.commits), width), DIM));
            } else {
                out.push(line(clip(&t!("merge.conflicts", commits = c.commits), width), BAD));
                for file in &c.conflicts {
                    // The end of a path is what tells files apart.
                    out.push(line(format!("  {}", crate::width::tail(file, width.saturating_sub(2))), BAD));
                }
            }
            if let Some(why) = &c.blocked {
                out.extend(wrapped(why, width, WARN));
            }
            let note = format!("Review {} ({} → {})\nRepo: {}\nRange: {}...{}", c.repo, c.branch, c.base, c.path, c.base, c.tip);
            out.push(button(t!("changes.askReview"), ACCENT, move |ui| {
                ui.show("Inbox");
                ui.start_note(&note, "review");
            }));
            if c.mergeable() {
                let candidate = c.clone();
                out.push(button(t!("merge.button", base = c.base), GOOD, move |ui| {
                    ui.data.merging = Some(Merging { candidate: candidate.clone(), result: None });
                    ui.scroll = 0;
                }));
            }
            out.push(gap());
        }
        out
    }

    fn open_diff(&mut self, repo: String, name: String, file: ChangedFile) {
        let open = OpenDiff::new(name, file.file.clone());
        let id = open.id;
        self.data.diff = Some(open);
        self.scroll = 0;
        self.background(
            move || work::diff(&repo, &file).unwrap_or_else(|error| vec![error]),
            move |ui, lines| {
                if let Some(open) = ui.data.diff.as_mut() {
                    open.accept(id, lines);
                }
            },
        );
    }

    fn diff_lines(&self, open: &OpenDiff, width: usize) -> Vec<Line> {
        let mut out = vec![
            button(t!("changes.back"), DIM, |ui| {
                ui.data.diff = None;
                ui.scroll = 0;
            }),
            gap(),
            line(clip(&open.name, width), ACCENT),
        ];
        out.extend(wrapped(&open.file, width, "1"));
        out.push(gap());
        let Some(lines) = &open.lines else {
            out.push(line(t!("changes.loadingDiff"), DIM));
            return out;
        };
        for text in lines {
            let style = if text.starts_with('+') && !text.starts_with("+++") {
                GOOD
            } else if text.starts_with('-') && !text.starts_with("---") {
                BAD
            } else if text.starts_with("@@") {
                WARN
            } else {
                DIM
            };
            out.extend(chunks(&text.replace('\t', "  "), width).into_iter().map(|part| line(part, style)));
        }
        out
    }

    pub(super) fn change_lines(&self, width: usize) -> Vec<Line> {
        if let Some(open) = &self.data.diff {
            return self.diff_lines(open, width);
        }
        if let Some(merging) = &self.data.merging {
            return self.merging_lines(merging, width);
        }
        let Some(repos) = &self.data.changes else { return vec![line(t!("changes.loading"), DIM)] };
        // One line on top whatever the merge check finds, so no button moves when it answers;
        // the candidates themselves are listed at the bottom.
        let mut out = vec![match self.data.merges.as_ref().map(Vec::len) {
            None => line(clip(t!("merge.checking"), width), DIM),
            Some(0) => line(clip(t!("merge.none"), width), DIM),
            Some(count) => link(clip(&format!("{} ↓", t!("merge.title", count = count)), width), ACCENT, |ui| ui.scroll = usize::MAX),
        }];
        out.push(gap());
        let mut clean = Vec::new();
        for repo in repos {
            if let Some(error) = &repo.error {
                out.push(line(clip(&repo.name, width), ACCENT));
                out.extend(wrapped(error, width, BAD));
                out.push(gap());
                continue;
            }
            if repo.files.is_empty() && repo.unpushed.is_empty() {
                clean.push(repo);
                continue;
            }
            out.push(line(clip(&repo.name, width), ACCENT));
            out.extend(wrapped(&t!("changes.branch", branch = repo.branch), width, WARN));
            if !repo.files.is_empty() {
                out.extend(wrapped(&t!("changes.uncommitted", count = repo.files.len()), width, DIM));
            }
            for f in &repo.files {
                let count = format!(" +{} -{}", f.added, f.removed);
                let name = crate::width::tail(&f.file, width.saturating_sub(cells(&count) + 2));
                let (path, title, file) = (repo.path.clone(), repo.name.clone(), f.clone());
                out.push(link(format!("{} {name}{count}", f.code), "0", move |ui| ui.open_diff(path.clone(), title.clone(), file.clone())));
            }
            if !repo.unpushed.is_empty() {
                out.extend(wrapped(t!("changes.unpushed"), width, DIM));
                for b in &repo.unpushed {
                    out.extend(wrapped(&format!("  {}: {}", b.branch, b.commits), width, if b.branch == repo.branch { WARN } else { DIM }));
                }
            }
            if !repo.files.is_empty() {
                let note = format!("Review {} ({})\nRepo: {}", repo.name, repo.branch, repo.path);
                out.push(button(t!("changes.askReview"), ACCENT, move |ui| {
                    ui.show("Inbox");
                    ui.start_note(&note, "review");
                }));
            }
            out.push(gap());
        }
        if !clean.is_empty() {
            out.push(line(t!("changes.clean"), ACCENT));
            for repo in clean {
                out.extend(wrapped(&format!("{} · {}", repo.name, repo.branch), width, DIM));
            }
            out.push(gap());
        }
        out.push(button(t!("common.reload"), DIM, Ui::reload));
        let merges = self.merge_lines(width);
        if !merges.is_empty() {
            out.push(gap());
            out.extend(merges);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_without_herdr_still_shows_the_rest() {
        let mut ui = Ui::new(std::sync::mpsc::channel().0, std::sync::mpsc::channel().0);
        let collected = Collected { waiting: Ok(None), created: Ok(None), tasks: Ok(None), work: Vec::new(), pull: "PR" };
        ui.data.summary = Some(Summary { collected, workers: Vec::new(), usage: "usage-line".into(), error: Some("herdr-down".into()) });
        let shown: Vec<String> = ui.summary_lines(40).into_iter().map(|l| l.text).collect();
        assert!(shown[0] == "herdr-down" && shown.iter().any(|l| l.contains("usage-line")) && shown.iter().any(|l| l.contains(t!("common.reload"))), "{shown:?}");
    }

    #[test]
    fn a_long_repo_name_leaves_the_number_and_draft_in_front() {
        assert_eq!(head_of("aplikasi-pembayaran#1204", true), "#1204 · draft · aplikasi-pembayaran");
        assert_eq!(head_of("web!7", false), "!7 · web");
        assert_eq!(head_of("#7", false), "#7");
        assert_eq!(head_of("ABC", false), "ABC");
    }

    #[test]
    fn a_conflicting_file_keeps_its_name_in_a_narrow_panel() {
        let mut ui = Ui::new(std::sync::mpsc::channel().0, std::sync::mpsc::channel().0);
        let file = "src/very/deeply/nested/features/checkout/payment/handler.ts";
        ui.data.merges = Some(vec![merge::Candidate {
            repo: "r".into(),
            path: "b".into(),
            branch: "b".into(),
            base: "main".into(),
            tip: "2".into(),
            commits: 1,
            conflicts: vec![file.into()],
            target: None,
            blocked: None,
        }]);
        assert!(ui.merge_lines(30).iter().any(|l| l.text.ends_with("payment/handler.ts") && crate::width::cells(&l.text) <= 30));
    }

    #[test]
    fn a_late_merge_of_another_candidate_is_dropped() {
        let candidate = merge::Candidate {
            repo: "r".into(),
            path: "b".into(),
            branch: "b".into(),
            base: "main".into(),
            tip: "2".into(),
            commits: 1,
            conflicts: Vec::new(),
            target: None,
            blocked: None,
        };
        let mut merging = Merging { candidate, result: Some(None) };
        merging.accept("a", "1", Ok("merged a".into()));
        assert!(matches!(merging.result, Some(None)));
        merging.accept("b", "2", Ok("merged b".into()));
        assert!(matches!(merging.result, Some(Some(Ok(ref said))) if said == "merged b"));
    }

    #[test]
    fn a_late_diff_of_another_repo_is_dropped() {
        let first = OpenDiff::new("a".into(), "package.json".into());
        let mut second = OpenDiff::new("b".into(), "package.json".into());
        second.accept(first.id, vec!["+from a".into()]);
        assert!(second.lines.is_none());
        second.accept(second.id, vec!["+from b".into()]);
        assert_eq!(second.lines, Some(vec!["+from b".to_string()]));
    }
}
