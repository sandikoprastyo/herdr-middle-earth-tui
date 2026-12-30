//! Loading, plus the Worker, Wiki and Musik views.
use super::boards::{Board, Changes, OpenDiff, Summary};
use super::*;
use crate::sources::Fail;
use crate::{data, wiki, worker};
use serde_json::json;

/// What the loaders fetched; emptied when the view changes.
#[derive(Default)]
pub struct Data {
    pub workers: Option<Result<Vec<worker::Worker>, String>>,
    /// Display names of the running agents, for the Wiki.
    pub present: Vec<String>,
    pub board: Option<Result<Board, Fail>>,
    pub summary: Option<Summary>,
    pub changes: Option<Changes>,
    pub diff: Option<OpenDiff>,
}

impl Ui {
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
        let workers = match &self.data.workers {
            None => return vec![line("Memuat…", DIM)],
            Some(Err(error)) => return wrapped(error, width, BAD).collect(),
            Some(Ok(workers)) if workers.is_empty() => return vec![line("Belum ada worker.", DIM)],
            Some(Ok(workers)) => workers,
        };
        let mut out = Vec::new();
        for w in workers {
            let (icon, color) = match w.status.as_str() {
                "working" => ("●", WARN),
                "blocked" => ("!", BAD),
                "done" => ("✓", GOOD),
                _ => ("○", DIM),
            };
            let pane = w.pane.clone();
            // Focus moves to the worker, so this panel folds behind it.
            let jump = |text: String, style| {
                let pane = pane.clone();
                link(clip(&text, width), style, move |ui: &mut Ui| {
                    ui.active = None;
                    ui.moved = true;
                    let _ = ui.jobs.send(Job::Resize(false));
                    let _ = ui.jobs.send(Job::FocusAgent(pane.clone()));
                })
            };
            out.push(jump(format!("{icon} {}", w.name), color));
            out.push(jump(format!("  {} · {}", w.state, w.space), DIM));
            out.push(jump(format!("  {}", w.info), DIM));
            out.push(jump(format!("  {}", w.title), DIM));
            if let Some(hero) = data::hero_named(&w.name) {
                let rare = hero.rare.as_ref().is_some_and(|r| w.name.ends_with(r.as_str()));
                out.push(wiki_link(hero, "  ❖ Siapa dia?".into(), rare, DIM));
            }
            out.push(gap());
        }
        out
    }

    pub(super) fn wiki_lines(&self, width: usize) -> Vec<Line> {
        let pixels = data::pixel_icons();
        if let Some((key, rare)) = self.page {
            let mut out = vec![
                button("‹ Semua", DIM, |ui| {
                    ui.page = None;
                    ui.scroll = 0;
                }),
                button("Buka di tab", DIM, move |ui| {
                    ui.active = None;
                    ui.moved = true;
                    let _ = ui.jobs.send(Job::Resize(false));
                    let _ = ui.jobs.send(Job::OpenWiki(key, rare));
                }),
            ];
            out.extend(wiki::page(key, rare, width, pixels).into_iter().map(|text| line(text, "0")));
            return out;
        }
        let mut out = Vec::new();
        let present: Vec<_> = self.data.present.iter().filter_map(|label| Some((label, data::hero_named(label)?))).collect();
        if !present.is_empty() {
            out.push(line("AGENT KAMU", ACCENT));
            for (label, hero) in present {
                let rare = hero.rare.as_ref().is_some_and(|r| label.ends_with(r.as_str()));
                out.push(wiki_link(hero, clip(label, width), rare, "1"));
            }
            out.push(gap());
        }
        out.push(line("TOKOH", ACCENT));
        for hero in data::heroes() {
            out.push(wiki_link(hero, clip(&format!("{} {}", data::icon(hero, false, pixels), hero.name), width), false, "0"));
        }
        out.push(gap());
        out.push(line("TEMPAT (nama space)", ACCENT));
        for realm in data::realms() {
            out.push(wiki_link(realm, clip(&format!("{} {}", data::icon(realm, false, pixels), realm.name), width), false, "0"));
        }
        out
    }

    fn set_music(&mut self, patch: serde_json::Value) {
        music::set(patch);
    }

    fn add_song(&mut self) {
        self.background(music::pick_song, |ui, picked| {
            ui.music_error = None;
            match picked.and_then(|source| if source.is_empty() { Ok(None) } else { music::add(&source).map(Some) }) {
                Ok(Some(file)) => ui.set_music(json!({ "on": true, "track": file })),
                Ok(None) => {}
                Err(error) => ui.music_error = Some(error),
            }
        });
    }

    pub(super) fn music_lines(&self, width: usize) -> Vec<Line> {
        let state = music::state();
        let set = |label: String, style, patch: serde_json::Value| button(label, style, move |ui| ui.set_music(patch.clone()));
        let volume = |step: i64| json!({ "volume": (state.volume + step).clamp(0, 100) });
        let narrow = width.saturating_sub(4);
        let (label, color) = if state.on { ("■ Stop", WARN) } else { ("▶ Putar", GOOD) };
        let mut out = vec![set(label.into(), color, json!({ "on": !state.on })), gap(), line("LAGU", ACCENT)];
        for (file, name) in music::tracks() {
            let picked = file == state.track;
            let label = clip(&format!("{} {name}", if picked { "●" } else { "○" }), narrow);
            out.push(set(label, if picked { GOOD } else { DIM }, json!({ "on": true, "track": file })));
        }
        out.extend([
            gap(),
            line(format!("VOLUME {}%", state.volume), ACCENT),
            set("− Pelankan".into(), DIM, volume(-10)),
            set("+ Keraskan".into(), DIM, volume(10)),
            gap(),
            button("+ Tambah lagu sendiri", ACCENT, Ui::add_song),
            button("Buka folder lagu", DIM, |_| music::open_folder()),
            gap(),
            line("LAGU FILM (browser)", ACCENT),
        ]);
        out.extend(wrapped("Video resmi di YouTube. Musik di sini dimatikan; hentikan lagunya dari browser.", width, DIM));
        for (title, id) in music::film() {
            out.push(button(clip(&format!("↗ {title}"), narrow), DIM, move |ui| {
                ui.set_music(json!({ "on": false }));
                proc::browse(&format!("https://www.youtube.com/watch?v={id}"));
            }));
        }
        if let Some(error) = &self.music_error {
            out.push(gap());
            out.extend(wrapped(error, width, BAD));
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
