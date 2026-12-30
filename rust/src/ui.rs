//! The clickable rail: folded it is a column of items; a click widens it into a panel.
use crate::herdr::{self, layout_of, list, text};
use crate::text::{self, index};
use crate::{console, data, fellowship, music, wiki, worker};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// Icon and name of each view.
const ITEMS: [(&str, usize); 11] = [
    ("◈", index("menu.inbox")), ("⑂", index("menu.pr")), ("◎", index("menu.issue")), ("▦", index("menu.kanban")),
    ("▥", index("menu.summary")), ("▤", index("menu.files")), ("±", index("menu.changes")), ("☻", index("menu.worker")),
    ("❖", index("menu.wiki")), ("♪", index("menu.music")), ("⚙", index("menu.setting")),
];
const WORKER: usize = 7;
const WIKI: usize = 8;
const MUSIC: usize = 9;
const FOLDED: usize = 16;
const OPEN_SHARE: f64 = 0.45;
const ACCENT: &str = "1;38;2;224;102;46";
const DIM: &str = "38;2;160;142;118";
const WARN: &str = "38;2;224;166;64";
const BAD: &str = "38;2;217;80;46";
const GOOD: &str = "38;2;143;160;90";

#[derive(Clone)]
enum Act {
    Jump(String),
    /// Read a worker's last report, or go back to the board.
    Report(Option<String>),
    /// Open or close the "Lanjutkan semalam" list.
    Resume(bool),
    /// Tick or untick a worker in that list.
    Skip(String),
    GoOn,
    /// Show a wiki page: entry key and whether it is the rare edition.
    Wiki(&'static str, bool),
    WikiBack,
    WikiTab(&'static str, bool),
    /// Change fields of music.json.
    Set(serde_json::Value),
    AddSong,
    OpenSongs,
    Film(&'static str),
}

#[derive(Clone, Default)]
struct Line {
    text: String,
    style: &'static str,
    act: Option<Act>,
}

fn line(text: impl Into<String>, style: &'static str) -> Line {
    Line { text: text.into(), style, act: None }
}

enum Event {
    Input(String),
    Workers(Result<worker::Board, String>),
    Resumed(Vec<String>),
    Present(Vec<String>),
    Picked(Result<String, String>),
    Closed,
}

/// Work that talks to Herdr one call at a time, so resizes and focus don't race.
enum Job {
    Resize(bool),
    FocusBack,
    FocusAgent(String),
    OpenWiki(&'static str, bool),
    ExitIfAlone,
}

fn paint(style: &str, text: &str) -> String {
    format!("\x1b[{style}m{text}\x1b[0m")
}

fn clip(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().map(|c| if c < ' ' || c == '\x7f' { ' ' } else { c }).collect();
    if chars.len() <= width {
        return chars.iter().collect();
    }
    chars[..width.saturating_sub(1)].iter().chain(std::iter::once(&'…')).collect()
}

/// Word wrap by code points.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let mut current: Vec<char> = Vec::new();
        for word in raw.split(' ') {
            let chars: Vec<char> = word.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            if !current.is_empty() && current.len() + 1 + chars.len() > width {
                out.push(current.drain(..).collect());
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.extend(chars);
            while current.len() > width {
                out.push(current.drain(..width).collect());
            }
        }
        out.push(current.into_iter().collect());
    }
    out
}

fn resize(pane: &str, open: bool) -> Result<(), String> {
    // One resize can move less than asked, so repeat until the width is there.
    for _ in 0..4 {
        let layout = layout_of(Some(pane))?;
        let panes = list(&layout["panes"]);
        let Some(rect) = panes.iter().find(|p| text(&p["pane_id"]) == pane).map(|p| &p["rect"]) else { return Ok(()) };
        if panes.len() < 2 {
            return Ok(());
        }
        let number = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0);
        let (x, width) = (number(&rect["x"]), number(&rect["width"]));
        let target = if open { (number(&layout["area"]["width"]) * OPEN_SHARE).round() } else { (FOLDED + 2) as f64 };
        let Some(split) = list(&layout["splits"])
            .iter()
            .filter(|s| {
                let r = &s["rect"];
                text(&s["direction"]) == "right" && number(&r["x"]) < x && number(&r["x"]) + number(&r["width"]) >= x + width
            })
            .map(|s| number(&s["rect"]["width"]))
            .min_by(f64::total_cmp)
        else {
            return Ok(());
        };
        let delta = (width - target) / split;
        if delta.abs() * split < 1.0 {
            return Ok(());
        }
        let direction = if delta > 0.0 { "right" } else { "left" };
        herdr::run(&["pane", "resize", "--pane", pane, "--direction", direction, "--amount", &format!("{:.4}", delta.abs())])?;
    }
    Ok(())
}

fn open_wiki(pane: &str, key: &str, rare: bool) -> Result<(), String> {
    let layout = layout_of(Some(pane))?;
    let plugin = std::env::var("HERDR_PLUGIN_ID").unwrap_or_else(|_| "middle-earth".into());
    let (which, edition) = (format!("HME_WIKI={key}"), format!("HME_RARE={}", u8::from(rare)));
    let opened = herdr::api(&[
        "plugin", "pane", "open", "--plugin", &plugin, "--entrypoint", "wiki", "--placement", "tab",
        "--workspace", text(&layout["workspace_id"]), "--env", &which, "--env", &edition, "--focus",
    ])?;
    let entry = data::find(key).ok_or_else(|| t!("wiki.notFound", key = key))?;
    let title = entry.rare.as_ref().filter(|_| rare).unwrap_or(&entry.name);
    herdr::run(&["tab", "rename", text(&opened["plugin_pane"]["pane"]["tab_id"]), title]).map(drop)
}

fn work(pane: String, jobs: Receiver<Job>) {
    for job in jobs {
        let done = match job {
            Job::Resize(open) => resize(&pane, open),
            Job::FocusBack => herdr::run(&["pane", "focus", "--pane", &pane, "--direction", "left"]).map(drop),
            Job::FocusAgent(agent) => herdr::run(&["agent", "focus", &agent]).map(drop),
            // Each page opens as its own tab next to the terminals.
            Job::OpenWiki(key, rare) => open_wiki(&pane, key, rare),
            // A rail left alone in its tab has nothing to sit beside.
            Job::ExitIfAlone => layout_of(Some(&pane)).map(|layout| {
                if list(&layout["panes"]).len() < 2 {
                    std::process::exit(0);
                }
            }),
        };
        if let Err(error) = done {
            eprintln!("{error}");
        }
    }
}

/// "Lanjutkan semalam": first the list to confirm, then what happened to each.
#[derive(Default)]
struct Resuming {
    skip: HashSet<String>,
    results: Option<Vec<String>>,
}

fn ready(worker: &worker::Worker) -> bool {
    worker.status == "idle" || worker.status == "done"
}

/// The first words of an answer, without its markdown marks.
fn first_words(report: &str) -> Option<String> {
    report
        .lines()
        .map(|l| l.trim_start_matches(|c: char| c.is_whitespace() || "#>*|-".contains(c)).replace(['*', '`'], ""))
        .find(|l| !l.trim().is_empty())
}

struct Ui {
    active: Option<usize>,
    scroll: usize,
    step: usize,
    rows: HashMap<usize, Act>,
    board: Option<Result<worker::Board, String>>,
    /// Pane of the worker whose report is being read.
    report: Option<String>,
    resuming: Option<Resuming>,
    size: (usize, usize),
    page: Option<(&'static str, bool)>,
    present: Vec<String>,
    music_error: Option<String>,
    jobs: Sender<Job>,
    events: Sender<Event>,
}

impl Ui {
    fn load(&self) {
        let events = self.events.clone();
        match self.active {
            Some(WORKER) => drop(thread::spawn(move || {
                let _ = events.send(Event::Workers(worker::load()));
            })),
            Some(WIKI) => drop(thread::spawn(move || {
                if let Ok(reply) = herdr::agents() {
                    let names = list(&reply["agents"]).iter().filter_map(|a| a["display_agent"].as_str()).map(String::from);
                    let _ = events.send(Event::Present(names.collect()));
                }
            })),
            _ => {}
        }
    }

    fn wiki_lines(&self, width: usize) -> Vec<Line> {
        let pixels = data::pixel_icons();
        let button = |label: &str, act, style| Line { text: format!("[ {label} ]"), style, act: Some(act) };
        if let Some((key, rare)) = self.page {
            let mut out = vec![button(t!("common.back"), Act::WikiBack, DIM), button(t!("wiki.openTab"), Act::WikiTab(key, rare), DIM)];
            out.extend(wiki::page(key, rare, width, pixels).into_iter().map(|text| line(text, "0")));
            return out;
        }
        let link = |entry: &'static data::Entry, label: String, rare, style| Line { text: label, style, act: Some(Act::Wiki(&entry.key, rare)) };
        let mut out = Vec::new();
        let present: Vec<_> = self.present.iter().filter_map(|label| Some((label, data::hero_named(label)?))).collect();
        if !present.is_empty() {
            out.push(line(t!("wiki.yourAgents"), ACCENT));
            for (label, hero) in present {
                let rare = hero.rare.as_ref().is_some_and(|r| label.ends_with(r.as_str()));
                out.push(link(hero, clip(label, width), rare, "1"));
            }
            out.push(Line::default());
        }
        out.push(line(t!("wiki.characters"), ACCENT));
        for hero in data::heroes() {
            out.push(link(hero, clip(&format!("{} {}", data::icon(hero, false, pixels), hero.name), width), false, "0"));
        }
        out.push(Line::default());
        out.push(line(t!("wiki.places"), ACCENT));
        for realm in data::realms() {
            out.push(link(realm, clip(&format!("{} {}", data::icon(realm, false, pixels), realm.name), width), false, "0"));
        }
        out
    }

    fn music_lines(&self, width: usize) -> Vec<Line> {
        let state = music::state();
        let button = |label: String, act, style| Line { text: format!("[ {label} ]"), style, act: Some(act) };
        let volume = |step: i64| Act::Set(json!({ "volume": (state.volume + step).clamp(0, 100) }));
        let narrow = width.saturating_sub(4);
        let mut out = vec![
            button(if state.on { "■ Stop" } else { t!("music.play") }.into(), Act::Set(json!({ "on": !state.on })), if state.on { WARN } else { GOOD }),
            Line::default(),
            line(t!("music.songs"), ACCENT),
        ];
        for (file, name) in music::tracks() {
            let picked = file == state.track;
            let label = clip(&format!("{} {name}", if picked { "●" } else { "○" }), narrow);
            out.push(button(label, Act::Set(json!({ "on": true, "track": file })), if picked { GOOD } else { DIM }));
        }
        out.extend([
            Line::default(),
            line(format!("VOLUME {}%", state.volume), ACCENT),
            button(t!("music.quieter").into(), volume(-10), DIM),
            button(t!("music.louder").into(), volume(10), DIM),
            Line::default(),
            button(t!("music.add").into(), Act::AddSong, ACCENT),
            button(t!("music.folder").into(), Act::OpenSongs, DIM),
            Line::default(),
            line(t!("music.film"), ACCENT),
        ]);
        out.extend(wrap(t!("music.filmNote"), width).into_iter().map(|row| line(row, DIM)));
        for (title, id) in music::film() {
            out.push(button(clip(&format!("↗ {title}"), narrow), Act::Film(id), DIM));
        }
        if let Some(error) = &self.music_error {
            out.push(Line::default());
            out.extend(wrap(error, width).into_iter().map(|t| line(t, BAD)));
        }
        out
    }

    fn resume_lines(&self, width: usize, resuming: &Resuming, behind: &[&worker::Worker]) -> Vec<Line> {
        let button = |label: String, act, style| Line { text: format!("[ {label} ]"), style, act: Some(act) };
        if let Some(results) = &resuming.results {
            let mut out: Vec<Line> = results.iter().flat_map(|r| wrap(r, width).into_iter().map(|t| line(t, if r.starts_with('✓') { GOOD } else { WARN }))).collect();
            out.extend([Line::default(), button("Tutup".into(), Act::Resume(false), DIM)]);
            return out;
        }
        let mut out = vec![line("LANJUTKAN SEMALAM", ACCENT)];
        out.extend(wrap("Tiap yang dicentang disuruh meneruskan tugas terakhirnya. Klik untuk centang.", width).into_iter().map(|t| line(t, DIM)));
        out.push(Line::default());
        let mut chosen = 0;
        for w in behind {
            let picked = !resuming.skip.contains(&w.pane);
            let can = ready(w);
            chosen += usize::from(can && picked);
            let act = if can { Act::Skip(w.pane.clone()) } else { Act::Jump(w.pane.clone()) };
            let row = |text: String, style| Line { text: clip(&text, width), style, act: Some(act.clone()) };
            let (mark, style) = if !can { ("!", BAD) } else if picked { ("●", GOOD) } else { ("○", DIM) };
            out.push(row(format!("{mark} {} · {}", w.name, w.program), style));
            out.push(row(format!("  {}", w.card.task), DIM));
            if !can {
                out.push(row("  menunggu jawaban lu: klik, jawab sendiri".into(), BAD));
            }
            out.push(Line::default());
        }
        if chosen > 0 {
            out.push(button(format!("Ya, lanjutkan ({chosen})"), Act::GoOn, GOOD));
        }
        out.push(button("Batal".into(), Act::Resume(false), DIM));
        out
    }

    fn worker_lines(&self, width: usize) -> Vec<Line> {
        let board = match &self.board {
            None => return vec![line("Memuat…", DIM)],
            Some(Err(error)) => return wrap(error, width).into_iter().map(|t| line(t, BAD)).collect(),
            Some(Ok(board)) => board,
        };
        let behind: Vec<_> = board.workers.iter().filter(|w| w.card.behind).collect();
        if let Some(resuming) = &self.resuming {
            return self.resume_lines(width, resuming, &behind);
        }
        let button = |label: String, act, style| Line { text: format!("[ {label} ]"), style, act: Some(act) };
        if let Some(w) = self.report.as_ref().and_then(|pane| board.workers.iter().find(|w| &w.pane == pane)) {
            let mut out = vec![button("‹ Semua".into(), Act::Report(None), DIM), Line::default(), line(clip(&w.name, width), ACCENT)];
            out.extend(wrap(&w.card.task, width).into_iter().map(|t| line(t, "1")));
            out.extend([line(clip(&w.card.time, width), DIM), Line::default()]);
            let report = if w.card.report.is_empty() { "Belum ada laporan." } else { &w.card.report };
            out.extend(wrap(report, width).into_iter().map(|t| line(t, "0")));
            out.extend([Line::default(), button("Buka pane".into(), Act::Jump(w.pane.clone()), ACCENT)]);
            return out;
        }
        if board.workers.is_empty() {
            return vec![line("Belum ada worker.", DIM)];
        }
        let mut out = Vec::new();
        if !behind.is_empty() {
            out.extend([button(format!("⟲ Lanjutkan semalam ({})", behind.len()), Act::Resume(true), WARN), Line::default()]);
        }
        for clash in &board.clashes {
            let warning = format!("⚠ Tabrakan di {}: {} sama-sama mengubah repo ini.", clash.repo, clash.names.join(" & "));
            out.extend(wrap(&warning, width).into_iter().map(|t| line(t, BAD)));
            out.push(Line::default());
        }
        for w in &board.workers {
            let (icon, color) = match w.status.as_str() {
                "working" => ("●", WARN),
                "blocked" => ("!", BAD),
                "done" => ("✓", GOOD),
                _ => ("○", DIM),
            };
            let jump = |text: String, style| Line { text: clip(&text, width), style, act: Some(Act::Jump(w.pane.clone())) };
            out.push(jump(format!("{icon} {}", w.name), color));
            out.push(jump(format!("  {} · {}", w.state, w.space), DIM));
            out.push(jump(format!("  {}", w.info), DIM));
            out.push(jump(format!("  {}", w.card.task), "0"));
            if !w.card.time.is_empty() {
                out.push(jump(format!("  {}", w.card.time), DIM));
            }
            if let Some(said) = first_words(&w.card.report) {
                out.push(jump(format!("  “{said}”"), DIM));
                out.push(button("Lihat hasil".into(), Act::Report(Some(w.pane.clone())), ACCENT));
            }
            if let Some(hero) = data::hero_named(&w.name) {
                let rare = hero.rare.as_ref().is_some_and(|r| w.name.ends_with(r.as_str()));
                out.push(Line { text: format!("  {}", t!("worker.who")), style: DIM, act: Some(Act::Wiki(&hero.key, rare)) });
            }
            out.push(Line::default());
        }
        out
    }

    fn panel(&mut self, active: usize, width: usize, height: usize) -> Vec<Line> {
        let body = match active {
            WORKER => self.worker_lines(width),
            WIKI => self.wiki_lines(width),
            MUSIC => self.music_lines(width),
            _ => vec![line(t!("common.notConnected"), DIM)],
        };
        let mut out = vec![Line::default(), line(text::at(ITEMS[active].1), ACCENT), Line::default()];
        let visible = height.saturating_sub(out.len());
        self.scroll = self.scroll.min(body.len().saturating_sub(visible));
        out.extend(body.into_iter().skip(self.scroll).take(visible));
        out
    }

    fn draw(&mut self) {
        // Another language was picked: fetch and word everything afresh.
        if text::reload() {
            self.music_error = None;
            self.workers = None;
            self.load();
        }
        let (width, height) = self.size;
        let mut menu = vec![String::new()];
        self.step = if height > ITEMS.len() * 2 { 2 } else { 1 };
        for (i, (icon, name)) in ITEMS.iter().enumerate() {
            let label = format!("  {icon}  {}", text::at(*name));
            menu.push(if Some(i) == self.active {
                paint(&format!("{ACCENT};48;2;46;28;19"), &format!("{label:<w$}", w = FOLDED - 2))
            } else {
                paint(DIM, &label)
            });
            if self.step == 2 {
                menu.push(String::new());
            }
        }
        let side = match self.active {
            Some(active) if width > FOLDED + 10 => Some(self.panel(active, width - FOLDED - 2, height)),
            _ => None,
        };
        self.rows.clear();
        let mut out = String::new();
        for y in 0..height {
            out += &format!("\x1b[{};1H{}\x1b[K", y + 1, menu.get(y).map_or("", String::as_str));
            let Some(side) = &side else { continue };
            let entry = side.get(y);
            if let Some(act) = entry.and_then(|e| e.act.clone()) {
                self.rows.insert(y + 1, act);
            }
            let body = entry.filter(|e| !e.text.is_empty()).map_or(String::new(), |e| paint(if e.style.is_empty() { "0" } else { e.style }, &e.text));
            out += &format!("\x1b[{};{FOLDED}H{} {body}", y + 1, paint(DIM, "│"));
        }
        console::write(&out);
    }

    fn open(&mut self, item: Option<usize>) {
        self.active = item;
        self.scroll = 0;
        self.board = None;
        self.report = None;
        self.resuming = None;
        self.page = None;
        self.present.clear();
        self.music_error = None;
        self.draw();
        self.load();
        let _ = self.jobs.send(Job::Resize(item.is_some()));
    }

    fn go_on(&mut self) {
        let (Some(resuming), Some(Ok(board))) = (&mut self.resuming, &self.board) else { return };
        let chosen: Vec<(String, String)> = board
            .workers
            .iter()
            .filter(|w| w.card.behind && ready(w) && !resuming.skip.contains(&w.pane))
            .map(|w| (w.pane.clone(), w.name.clone()))
            .collect();
        resuming.results = Some(vec!["Mengirim…".into()]);
        let events = self.events.clone();
        // One at a time: each is checked right before its message goes in.
        thread::spawn(move || {
            let results = chosen
                .into_iter()
                .map(|(pane, name)| match fellowship::resume(&pane) {
                    Ok(None) => format!("✓ {name}: disuruh lanjut"),
                    Ok(Some(why)) => format!("– {name}: dilewati, {why}"),
                    Err(error) => format!("– {name}: dilewati, {error}"),
                })
                .collect();
            let _ = events.send(Event::Resumed(results));
        });
    }

    fn click(&mut self, x: usize, y: usize) {
        if x > FOLDED {
            match self.rows.get(&y).cloned() {
                Some(Act::Jump(agent)) => {
                    // Focus moves to the worker, so this panel folds behind it.
                    self.active = None;
                    let _ = self.jobs.send(Job::Resize(false));
                    let _ = self.jobs.send(Job::FocusAgent(agent));
                    self.draw();
                    return;
                }
                Some(Act::Report(pane)) => {
                    self.report = pane;
                    self.scroll = 0;
                    self.draw();
                }
                Some(Act::Resume(open)) => {
                    self.resuming = open.then(Resuming::default);
                    self.scroll = 0;
                    self.draw();
                }
                Some(Act::Skip(pane)) => {
                    if let Some(resuming) = &mut self.resuming
                        && !resuming.skip.remove(&pane)
                    {
                        resuming.skip.insert(pane);
                    }
                    self.draw();
                }
                Some(Act::GoOn) => {
                    self.go_on();
                    self.draw();
                }
                Some(Act::Wiki(key, rare)) => {
                    if self.active != Some(WIKI) {
                        self.open(Some(WIKI));
                    }
                    self.page = Some((key, rare));
                    self.scroll = 0;
                    self.draw();
                }
                Some(Act::WikiBack) => {
                    self.page = None;
                    self.scroll = 0;
                    self.draw();
                }
                Some(Act::WikiTab(key, rare)) => {
                    self.active = None;
                    let _ = self.jobs.send(Job::Resize(false));
                    let _ = self.jobs.send(Job::OpenWiki(key, rare));
                    self.draw();
                    return;
                }
                Some(Act::Set(patch)) => {
                    music::set(patch);
                    self.draw();
                }
                Some(Act::AddSong) => {
                    let events = self.events.clone();
                    thread::spawn(move || {
                        let _ = events.send(Event::Picked(music::pick_song()));
                    });
                    self.draw();
                }
                Some(Act::OpenSongs) => {
                    music::open_folder();
                    self.draw();
                }
                Some(Act::Film(id)) => {
                    music::set(json!({ "on": false }));
                    music::browse(&format!("https://www.youtube.com/watch?v={id}"));
                    self.draw();
                }
                None => self.draw(),
            }
        } else if x != FOLDED && y >= 2 && (y - 2) % self.step == 0 && (y - 2) / self.step < ITEMS.len() {
            let item = (y - 2) / self.step;
            self.open((self.active != Some(item)).then_some(item));
        }
        // The click focused the rail; hand the keyboard back.
        let _ = self.jobs.send(Job::FocusBack);
    }

    /// Handles SGR mouse reports: ESC [ < button ; x ; y (M press | m release).
    fn input(&mut self, chunk: &str) {
        for report in chunk.split("\x1b[<").skip(1) {
            let Some(end) = report.find(['M', 'm']) else { continue };
            let mut fields = report[..end].split(';').map(|f| f.parse::<usize>().ok());
            let (Some(Some(button)), Some(Some(x)), Some(Some(y))) = (fields.next(), fields.next(), fields.next()) else { continue };
            match button {
                64 | 65 => {
                    self.scroll = if button == 64 { self.scroll.saturating_sub(3) } else { self.scroll + 3 };
                    self.draw();
                }
                0 if report[end..].starts_with('M') => self.click(x, y),
                _ => {}
            }
        }
    }
}

pub fn run() {
    console::raw_mode();
    console::write("\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h\x1b[?2004h");
    let (events, inbox) = channel();
    let (jobs, queue) = channel();
    let pane = std::env::var("HERDR_PANE_ID").unwrap_or_default();
    thread::spawn(move || work(pane, queue));
    let reader = events.clone();
    thread::spawn(move || {
        while let Some(chunk) = console::read() {
            if reader.send(Event::Input(chunk)).is_err() {
                return;
            }
        }
        let _ = reader.send(Event::Closed);
    });

    let size = console::size().unwrap_or((FOLDED, 24));
    let mut ui = Ui { active: None, scroll: 0, step: 2, rows: HashMap::new(), board: None, report: None, resuming: None, size, page: None, present: Vec::new(), music_error: None, jobs, events };
    ui.draw();
    let _ = ui.jobs.send(Job::Resize(false));
    music::start(); // resume after a reboot if it was left on

    let (mut refresh, mut alone) = (Instant::now(), Instant::now());
    let mut settle: Option<Instant> = None;
    loop {
        match inbox.recv_timeout(Duration::from_millis(200)) {
            Ok(Event::Input(chunk)) => ui.input(&chunk),
            Ok(Event::Workers(board)) => {
                ui.board = Some(board);
                ui.draw();
            }
            Ok(Event::Resumed(results)) => {
                if let Some(resuming) = &mut ui.resuming {
                    resuming.results = Some(results);
                }
                ui.draw();
            }
            Ok(Event::Present(names)) => {
                ui.present = names;
                ui.draw();
            }
            Ok(Event::Picked(picked)) => {
                ui.music_error = None;
                match picked.and_then(|source| if source.is_empty() { Ok(None) } else { music::add(&source).map(Some) }) {
                    Ok(Some(file)) => {
                        music::set(json!({ "on": true, "track": file }));
                    }
                    Ok(None) => {}
                    Err(error) => ui.music_error = Some(error),
                }
                ui.draw();
            }
            Ok(Event::Closed) => return,
            Err(_) => {}
        }
        if let Some(size) = console::size().filter(|s| *s != ui.size) {
            ui.size = size;
            ui.draw();
            settle = Some(Instant::now() + Duration::from_millis(600));
        }
        // Herdr keeps split ratios, so another window size squeezes or widens the rail: steer it back.
        if settle.is_some_and(|at| Instant::now() >= at) {
            settle = None;
            let _ = ui.jobs.send(Job::Resize(ui.active.is_some()));
        }
        if refresh.elapsed() >= Duration::from_secs(3) {
            refresh = Instant::now();
            if ui.active == Some(WORKER) {
                ui.load();
            }
            ui.draw();
        }
        if alone.elapsed() >= Duration::from_secs(5) {
            alone = Instant::now();
            let _ = ui.jobs.send(Job::ExitIfAlone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clip, wrap};

    #[test]
    fn clips_and_wraps_by_code_point() {
        assert_eq!(clip("Éowyn\tRohan", 20), "Éowyn Rohan");
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(wrap("satu dua tiga", 8), ["satu dua", "tiga"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
    }
}
