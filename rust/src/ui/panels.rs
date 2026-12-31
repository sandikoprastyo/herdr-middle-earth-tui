//! Loading, plus the Worker, Wiki and Musik views.
use super::boards::{Board, Changes, OpenDiff, Summary};
use super::*;
use crate::needs::Need;
use crate::sources::Fail;
use crate::{data, fellowship, merge, wiki, worker};
use serde_json::json;
use std::collections::HashSet;

/// What the loaders fetched; emptied when the view changes.
#[derive(Default)]
pub struct Data {
    pub workers: Option<Result<worker::Board, String>>,
    /// Display names of the running agents, for the Wiki.
    pub present: Vec<String>,
    pub board: Option<Result<Board, Fail>>,
    pub summary: Option<Summary>,
    pub changes: Option<Changes>,
    pub diff: Option<OpenDiff>,
    pub merges: Option<Vec<merge::Candidate>>,
    /// The merge awaiting a yes, and what came of it.
    pub merging: Option<Merging>,
}

pub struct Merging {
    pub candidate: merge::Candidate,
    /// `None` until confirmed; then empty while git runs.
    pub result: Option<Option<Result<String, String>>>,
}

impl Merging {
    /// Takes the outcome only when it answers this candidate's running merge.
    pub fn accept(&mut self, path: &str, tip: &str, result: Result<String, String>) {
        if self.candidate.path == path && self.candidate.tip == tip && matches!(self.result, Some(None)) {
            self.result = Some(Some(result));
        }
    }
}

impl Data {
    /// Drops what carries words, to be fetched again in another language.
    pub fn forget(&mut self) {
        let (diff, merging) = (self.diff.take(), self.merging.take());
        *self = Data { diff, merging, ..Data::default() };
    }
}

/// "Lanjutkan semalam": first the list to confirm, then what happened to each.
#[derive(Default)]
pub struct Resuming {
    skip: HashSet<String>,
    results: Option<Vec<String>>,
}

fn ready(worker: &worker::Worker) -> bool {
    worker.status == "idle" || worker.status == "done"
}

/// The first words of an answer, without its markdown marks; a heading only when it is all there is.
fn first_words(report: &str) -> Option<String> {
    let said = |l: &str| !l.trim_start().starts_with('#') && !l.trim_start().starts_with("```");
    report
        .lines()
        .filter(|l| said(l))
        .chain(report.lines())
        .map(|l| l.trim_start_matches(|c: char| c.is_whitespace() || "#>*|-`".contains(c)).replace(['*', '`'], ""))
        .find(|l| !l.trim().is_empty())
}

/// An agent's answer without the markdown marks the panel cannot draw; fenced code stays as is.
pub(super) fn plain(markdown: &str) -> String {
    let mut code = false;
    let mut out = Vec::new();
    for line in markdown.lines() {
        let bare = line.trim_start();
        if bare.starts_with("```") {
            code = !code;
            continue;
        }
        if code {
            out.push(line.to_string());
            continue;
        }
        let heading = bare.trim_start_matches('#');
        let line = if bare.starts_with('|') {
            // The rule under a table's head says nothing without the columns.
            if bare.chars().all(|c| "|-: ".contains(c)) {
                continue;
            }
            bare.trim_matches(['|', ' ']).split('|').map(str::trim).collect::<Vec<_>>().join(" · ")
        } else if heading.len() < bare.len() && heading.starts_with(' ') {
            heading.trim_start().to_string()
        } else {
            line.to_string()
        };
        // Every other piece is inline code, where stars are meant.
        out.push(line.split('`').enumerate().map(|(i, part)| if i % 2 == 0 { part.replace("**", "") } else { part.to_string() }).collect());
    }
    out.join("\n")
}

/// Focus moves to the worker, so this panel folds behind it.
fn jump(pane: String) -> impl Fn(&mut Ui) {
    move |ui| {
        ui.active = None;
        ui.moved = true;
        ui.fit();
        let _ = ui.jobs.send(Job::FocusAgent(pane.clone()));
    }
}

fn close_resume(ui: &mut Ui) {
    ui.resuming = None;
    ui.scroll = 0;
}

impl Ui {
    fn go_on(&mut self) {
        let (Some(resuming), Some(Ok(board))) = (&mut self.resuming, &self.data.workers) else { return };
        let chosen: Vec<(String, String)> = board
            .workers
            .iter()
            .filter(|w| w.card.behind && ready(w) && !resuming.skip.contains(&w.pane))
            .map(|w| (w.pane.clone(), w.name.clone()))
            .collect();
        resuming.results = Some(vec![t!("resume.sending").into()]);
        // One at a time: each is checked right before its message goes in.
        self.background(
            move || {
                chosen
                    .into_iter()
                    .map(|(pane, name)| match fellowship::resume(&pane) {
                        Ok(None) => format!("✓ {}", t!("resume.sent", name = name)),
                        Ok(Some(why)) => format!("– {}", t!("resume.skipped", name = name, why = why)),
                        Err(error) => format!("– {}", t!("resume.skipped", name = name, why = error)),
                    })
                    .collect()
            },
            |ui, results| {
                if let Some(resuming) = &mut ui.resuming {
                    resuming.results = Some(results);
                }
            },
        );
    }

    fn resume_lines(&self, width: usize, resuming: &Resuming, behind: &[&worker::Worker]) -> Vec<Line> {
        if let Some(results) = &resuming.results {
            let mut out: Vec<Line> = results.iter().flat_map(|r| wrapped(r, width, if r.starts_with('✓') { GOOD } else { WARN })).collect();
            out.extend([gap(), button(t!("common.close"), DIM, close_resume)]);
            return out;
        }
        let mut out = vec![line(t!("resume.title"), ACCENT)];
        out.extend(wrapped(t!("resume.help"), width, DIM));
        out.push(gap());
        let mut chosen = 0;
        for w in behind {
            let picked = !resuming.skip.contains(&w.pane);
            let can = ready(w);
            chosen += usize::from(can && picked);
            let row = |text: String, style| {
                let (text, pane) = (clip(&text, width), w.pane.clone());
                if !can {
                    return link(text, style, jump(pane));
                }
                link(text, style, move |ui| {
                    if let Some(resuming) = &mut ui.resuming
                        && !resuming.skip.remove(&pane)
                    {
                        resuming.skip.insert(pane.clone());
                    }
                })
            };
            let (mark, style) = if !can { ("!", BAD) } else if picked { ("●", GOOD) } else { ("○", DIM) };
            out.push(row(format!("{mark} {} · {}", w.name, w.program), style));
            out.push(row(format!("  {}", w.card.task), DIM));
            if !can {
                out.push(row(t!("resume.answer").into(), BAD));
            }
            out.push(gap());
        }
        if chosen > 0 {
            out.push(button(t!("resume.yes", count = chosen), GOOD, Ui::go_on));
        }
        out.push(button(t!("common.cancel"), DIM, close_resume));
        out
    }

    /// Empties what is shown first: an unchanged answer would look like a dead button.
    pub(super) fn reload(&mut self) {
        match self.view() {
            "PR" | "Issue" | "Kanban" => self.data.board = None,
            "Ringkasan" => self.data.summary = None,
            "Changes" => (self.data.changes, self.data.merges) = (None, None),
            _ => {}
        }
        self.load();
    }

    /// Not queued behind the Herdr jobs: a slow server must not hold up resizing and focus.
    pub(super) fn load(&self) {
        match self.view() {
            "Worker" => self.background(worker::load, |ui, workers| ui.data.workers = Some(workers)),
            "Wiki" => self.background(herdr::agents, |ui, reply| {
                if let Ok(reply) = reply {
                    ui.data.present = list(&reply["agents"]).iter().filter_map(|a| a["display_agent"].as_str()).map(String::from).collect();
                }
            }),
            "PR" | "Issue" | "Kanban" => self.load_board(),
            "Ringkasan" => self.load_summary(),
            "Changes" => self.load_changes(),
            _ => {}
        }
    }

    pub(super) fn worker_lines(&self, width: usize) -> Vec<Line> {
        let board = match &self.data.workers {
            None => return vec![line(t!("common.loading"), DIM)],
            Some(Err(error)) => return wrapped(error, width, BAD).collect(),
            Some(Ok(board)) => board,
        };
        let behind: Vec<_> = board.workers.iter().filter(|w| w.card.behind).collect();
        if let Some(resuming) = &self.resuming {
            return self.resume_lines(width, resuming, &behind);
        }
        if let Some(w) = self.report.as_ref().and_then(|pane| board.workers.iter().find(|w| &w.pane == pane)) {
            let back = button(t!("common.back"), DIM, |ui| {
                ui.report = None;
                ui.scroll = 0;
            });
            let mut out = vec![back, gap(), line(clip(&w.name, width), ACCENT)];
            out.extend(wrapped(&w.card.task, width, "1"));
            out.extend([line(clip(&w.card.time, width), DIM), gap()]);
            let report = if w.card.report.is_empty() { t!("result.none").to_string() } else { plain(&w.card.report) };
            out.extend(wrapped(&report, width, "0"));
            out.extend([gap(), button(t!("result.open"), ACCENT, jump(w.pane.clone()))]);
            return out;
        }
        if board.workers.is_empty() {
            return vec![line(t!("worker.none"), DIM)];
        }
        let mut out = Vec::new();
        let waiting: Vec<_> = board.workers.iter().filter_map(|w| Some((w, w.needs.as_ref()?))).collect();
        if !waiting.is_empty() {
            out.push(line(t!("needs.title", count = waiting.len()), BAD));
            for (w, need) in waiting {
                let (why, style) = match need {
                    Need::Answer => (t!("needs.answer").into(), BAD),
                    Need::Unsent(words) => (t!("needs.unsent", words = words), WARN),
                };
                out.push(link(clip(&format!("{} · {}", w.name, w.space), width), "1", jump(w.pane.clone())));
                out.push(link(clip(&format!("  {why}"), width), style, jump(w.pane.clone())));
            }
            out.push(gap());
        }
        if !behind.is_empty() {
            out.push(button(t!("resume.button", count = behind.len()), WARN, |ui| {
                ui.resuming = Some(Resuming::default());
                ui.scroll = 0;
            }));
            out.push(gap());
        }
        for clash in &board.clashes {
            out.extend(wrapped(&t!("clash", repo = clash.repo, names = clash.names.join(" & ")), width, BAD));
            out.push(gap());
        }
        for w in &board.workers {
            let (icon, color) = match w.status.as_str() {
                "working" => ("●", WARN),
                "blocked" => ("!", BAD),
                "done" => ("✓", GOOD),
                _ => ("○", DIM),
            };
            let row = |text: String, style| link(clip(&text, width), style, jump(w.pane.clone()));
            out.push(row(format!("{icon} {}", w.name), color));
            out.push(row(format!("  {} · {}", w.state, w.space), DIM));
            out.push(row(format!("  {}", w.info), DIM));
            out.push(row(format!("  {}", w.card.task), "0"));
            if !w.card.time.is_empty() {
                out.push(row(format!("  {}", w.card.time), DIM));
            }
            if let Some(said) = first_words(&w.card.report) {
                out.push(row(format!("  “{said}”"), DIM));
                let pane = w.pane.clone();
                out.push(button(t!("result.see"), ACCENT, move |ui| {
                    ui.report = Some(pane.clone());
                    ui.scroll = 0;
                }));
            }
            if let Some(hero) = data::hero_named(&w.name) {
                let rare = hero.rare.as_ref().is_some_and(|r| w.name.ends_with(r.as_str()));
                out.push(wiki_link(hero, format!("  {}", t!("worker.who")), rare, DIM));
            }
            out.push(gap());
        }
        out
    }

    pub(super) fn wiki_lines(&self, width: usize) -> Vec<Line> {
        let pixels = data::pixel_icons();
        if let Some((key, rare)) = self.page {
            let mut out = vec![
                button(t!("common.back"), DIM, |ui| {
                    ui.page = None;
                    ui.scroll = 0;
                }),
                button(t!("wiki.openTab"), DIM, move |ui| {
                    ui.active = None;
                    ui.moved = true;
                    ui.fit();
                    let _ = ui.jobs.send(Job::OpenWiki(key, rare));
                }),
            ];
            out.extend(wiki::page(key, rare, width, pixels).into_iter().map(|text| Line { painted: true, ..line(text, "0") }));
            return out;
        }
        let mut out = Vec::new();
        let present: Vec<_> = self.data.present.iter().filter_map(|label| present_agent(label, pixels)).collect();
        if !present.is_empty() {
            out.push(line(t!("wiki.yourAgents"), ACCENT));
            for (hero, rare, text) in present {
                out.push(wiki_link(hero, clip(&text, width), rare, "1"));
            }
            out.push(gap());
        }
        let (skilled, others) = listed_heroes();
        for (title, group) in [(t!("wiki.skilled"), skilled), (t!("wiki.others"), others)] {
            out.push(line(title, ACCENT));
            for hero in group {
                out.push(wiki_link(hero, clip(&format!("{} {}", data::icon(hero, false, pixels), hero.name), width), false, "0"));
            }
            out.push(gap());
        }
        out.push(line(t!("wiki.places"), ACCENT));
        for realm in data::realms() {
            out.push(wiki_link(realm, clip(&format!("{} {}", data::icon(realm, false, pixels), realm.name), width), false, "0"));
        }
        out
    }

    fn set_music(&mut self, patch: serde_json::Value) {
        if let Err(error) = music::set(patch) {
            self.say(error, BAD);
        }
    }

    fn add_song(&mut self) {
        self.say(t!("notice.picker"), DIM);
        self.background(music::pick_song, |ui, picked| {
            ui.notice = None;
            match picked.and_then(|source| if source.is_empty() { Ok(None) } else { music::add(&source).map(Some) }) {
                Ok(Some(file)) => ui.set_music(json!({ "on": true, "track": file })),
                Ok(None) => {}
                Err(error) => ui.say(error, BAD),
            }
        });
    }

    pub(super) fn music_lines(&self, width: usize) -> Vec<Line> {
        let state = music::state();
        let set = |label: String, style, patch: serde_json::Value| button(label, style, move |ui| ui.set_music(patch.clone()));
        let volume = |step: i64| json!({ "volume": (state.volume + step).clamp(0, 100) });
        let narrow = width.saturating_sub(4);
        let (label, color) = if state.on { ("■ Stop", WARN) } else { (t!("music.play"), GOOD) };
        let mut out = vec![set(label.into(), color, json!({ "on": !state.on })), gap(), line(t!("music.songs"), ACCENT)];
        let tracks = music::tracks();
        if tracks.is_empty() {
            out.extend(wrapped(t!("music.none"), width, DIM));
        }
        for (file, name) in tracks {
            let picked = file == state.track;
            let label = clip(&format!("{} {name}", if picked { "●" } else { "○" }), narrow);
            out.push(set(label, if picked { GOOD } else { DIM }, json!({ "on": true, "track": file })));
        }
        out.extend([
            gap(),
            line(format!("VOLUME {}%", state.volume), ACCENT),
            set(t!("music.quieter").into(), DIM, volume(-10)),
            set(t!("music.louder").into(), DIM, volume(10)),
            gap(),
            button(t!("music.add"), ACCENT, Ui::add_song),
            button(t!("music.folder"), DIM, |ui| ui.report(music::open_folder(), t!("notice.folder"))),
            gap(),
            line(t!("music.film"), ACCENT),
        ]);
        out.extend(wrapped(t!("music.filmNote"), width, DIM));
        for (title, id) in music::film() {
            out.push(button(clip(&format!("↗ {title}"), narrow), DIM, move |ui| {
                ui.set_music(json!({ "on": false }));
                ui.report(proc::browse(&format!("https://www.youtube.com/watch?v={id}")), t!("notice.browser"));
            }));
        }
        out
    }
}

fn wiki_link(entry: &'static data::Entry, label: String, rare: bool, style: &'static str) -> Line {
    link(label, style, move |ui| {
        if ui.view() != "Wiki" {
            ui.show("Wiki");
        }
        ui.page = Some((&entry.key, rare));
        ui.scroll = 0;
    })
}

/// The Wiki's row for an agent Herdr calls `label`, when that is a character. The label already
/// starts with an icon (`status::update_agent`), so only the name is taken from it.
fn present_agent(label: &str, pixels: bool) -> Option<(&'static data::Entry, bool, String)> {
    let hero = data::hero_named(label)?;
    let rare = hero.rare.as_deref().filter(|name| label.ends_with(name));
    let text = format!("{} {}", data::icon(hero, rare.is_some(), pixels), rare.unwrap_or(&hero.name));
    Some((hero, rare.is_some(), text))
}

/// The order the Wiki lists those with a skill in; one not named here follows them.
const SKILLED_ORDER: [&str; 12] = ["gandalf", "aragorn", "legolas", "gimli", "sam", "elrond", "galadriel", "saruman", "bilbo", "merry", "arwen", "faramir"];

/// The characters as the Wiki lists them: those with a skill, then the rest as they are stored.
/// Only for showing: names are drawn from `data::heroes` itself.
fn listed_heroes() -> (Vec<&'static data::Entry>, Vec<&'static data::Entry>) {
    let (mut skilled, others): (Vec<_>, Vec<_>) = data::heroes().iter().partition(|h| h.has_role());
    skilled.sort_by_key(|h| SKILLED_ORDER.iter().position(|key| *key == h.key).unwrap_or(SKILLED_ORDER.len()));
    (skilled, others)
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn an_agent_in_the_wiki_has_one_icon() {
        let sam = data::find("sam").unwrap();
        for pixels in [true, false] {
            for (rare, name) in [(false, sam.name.as_str()), (true, sam.rare.as_deref().unwrap())] {
                // What Herdr holds as display_agent.
                let row = format!("{} {name}", data::icon(sam, rare, pixels));
                let (_, was_rare, text) = present_agent(&row, pixels).unwrap();
                assert_eq!((was_rare, text), (rare, row));
            }
        }
    }

    #[test]
    fn markdown_marks_go_and_code_stays() {
        let report = "## Selesai\n\n**tapi** `a/**/b`\n| a | b |\n|---|---|\n```rust\n    let x = **y;\n```";
        assert_eq!(plain(report), "Selesai\n\ntapi a/**/b\na · b\n    let x = **y;");
        assert_eq!(first_words(report).as_deref(), Some("tapi a//b"));
        assert_eq!(first_words("## Selesai").as_deref(), Some("Selesai"));
    }

    #[test]
    fn the_wiki_lists_skilled_characters_first_with_gandalf_leading() {
        let (skilled, others) = listed_heroes();
        let keys = |list: &[&'static data::Entry]| list.iter().map(|h| h.key.as_str()).collect::<Vec<_>>();
        assert_eq!(keys(&skilled), SKILLED_ORDER);
        let stored: Vec<_> = data::heroes().iter().filter(|h| !h.has_role()).map(|h| h.key.as_str()).collect();
        assert_eq!(keys(&others), stored);
    }
}
