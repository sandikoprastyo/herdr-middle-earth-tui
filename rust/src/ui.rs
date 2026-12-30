//! The clickable rail: folded it is a column of items; a click widens it into a panel.
//! The views live in the submodules; this file owns the screen, the clicks and the typing.
mod boards;
mod inbox;
mod panels;
mod settings;

use crate::herdr::{self, layout_of, list, text};
use crate::text::{self, index};
use crate::{console, data, music, notes, proc};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

/// Icon, name and label of each view: the name is what the code calls it, the label what people read.
const ITEMS: [(&str, &str, usize); 11] = [
    ("◈", "Inbox", index("menu.inbox")), ("⑂", "PR", index("menu.pr")), ("◎", "Issue", index("menu.issue")),
    ("▦", "Kanban", index("menu.kanban")), ("▥", "Ringkasan", index("menu.summary")), ("▤", "Files", index("menu.files")),
    ("±", "Changes", index("menu.changes")), ("☻", "Worker", index("menu.worker")), ("❖", "Wiki", index("menu.wiki")),
    ("♪", "Musik", index("menu.music")), ("⚙", "Setting", index("menu.setting")),
];
const FOLDED: usize = 16;
const OPEN_SHARE: f64 = 0.45;
const ACCENT: &str = "1;38;2;224;102;46";
const DIM: &str = "38;2;160;142;118";
const WARN: &str = "38;2;224;166;64";
const BAD: &str = "38;2;217;80;46";
const GOOD: &str = "38;2;143;160;90";

/// What a click on a panel line does.
type Act = Rc<dyn Fn(&mut Ui)>;
/// Work that finished elsewhere, applied to the menu on its own thread.
type Apply = Box<dyn FnOnce(&mut Ui) + Send>;

#[derive(Clone, Default)]
struct Line {
    text: String,
    style: &'static str,
    act: Option<Act>,
}

fn line(text: impl Into<String>, style: &'static str) -> Line {
    Line { text: text.into(), style, act: None }
}

fn link(text: impl Into<String>, style: &'static str, act: impl Fn(&mut Ui) + 'static) -> Line {
    Line { text: text.into(), style, act: Some(Rc::new(act)) }
}

fn button(label: impl std::fmt::Display, style: &'static str, act: impl Fn(&mut Ui) + 'static) -> Line {
    link(format!("[ {label} ]"), style, act)
}

fn gap() -> Line {
    Line::default()
}

fn wrapped(text: &str, width: usize, style: &'static str) -> impl Iterator<Item = Line> {
    wrap(text, width).into_iter().map(move |t| line(t, style))
}

enum Event {
    Input(String),
    Apply(Apply),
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

struct Input {
    label: String,
    text: String,
    submit: Rc<dyn Fn(&mut Ui, &str)>,
}

struct Ui {
    active: Option<usize>,
    scroll: usize,
    step: usize,
    rows: HashMap<usize, Act>,
    size: (usize, usize),
    input: Option<Input>,
    /// The pasted text still arriving.
    paste: Option<String>,
    /// A click handed focus to another pane, so don't pull it back.
    moved: bool,
    inbox: Vec<notes::Note>,
    open_note: Option<PathBuf>,
    /// The open note awaits delete confirmation.
    deleting: bool,
    file_error: Option<String>,
    music_error: Option<String>,
    vpn: Option<inbox::Vpn>,
    page: Option<(&'static str, bool)>,
    /// Pane of the worker whose report is being read.
    report: Option<String>,
    resuming: Option<panels::Resuming>,
    /// What the loaders fetched for the views.
    data: panels::Data,
    setting: settings::State,
    jobs: Sender<Job>,
    events: Sender<Event>,
}

impl Ui {
    fn view(&self) -> &'static str {
        self.active.map_or("", |i| ITEMS[i].1)
    }

    /// Runs `job` off the menu's thread and applies its answer when it arrives.
    fn background<T: Send + 'static>(&self, job: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut Ui, T) + Send + 'static) {
        let events = self.events.clone();
        thread::spawn(move || {
            let result = job();
            let _ = events.send(Event::Apply(Box::new(move |ui| then(ui, result))));
        });
    }

    fn start_input(&mut self, label: &str, text: &str, submit: impl Fn(&mut Ui, &str) + 'static) {
        self.input = Some(Input { label: label.into(), text: text.into(), submit: Rc::new(submit) });
        self.scroll = usize::MAX;
    }

    fn refresh_inbox(&mut self) {
        self.inbox = notes::list();
    }

    /// Forgets everything the previous view held.
    fn reset_view(&mut self) {
        self.scroll = 0;
        self.input = None;
        self.paste = None;
        self.open_note = None;
        self.page = None;
        self.report = None;
        self.resuming = None;
        self.vpn = None;
        self.deleting = false;
        self.data = panels::Data::default();
        self.setting = settings::State::default();
    }

    /// Jump to another menu item, as if it had been clicked.
    fn show(&mut self, name: &str) {
        self.active = ITEMS.iter().position(|(_, n, _)| *n == name);
        self.reset_view();
        self.load();
    }

    fn open(&mut self, item: Option<usize>) {
        self.active = item;
        self.reset_view();
        (self.file_error, self.music_error) = (None, None);
        self.refresh_inbox();
        self.draw();
        self.load();
        let _ = self.jobs.send(Job::Resize(item.is_some()));
    }

    fn panel(&mut self, width: usize, height: usize) -> Vec<Line> {
        let mut body = match self.view() {
            "Inbox" => self.inbox_lines(width),
            "PR" | "Issue" | "Kanban" => self.board_lines(width),
            "Ringkasan" => self.summary_lines(width),
            "Files" => self.file_lines(width),
            "Changes" => self.change_lines(width),
            "Worker" => self.worker_lines(width),
            "Wiki" => self.wiki_lines(width),
            "Musik" => self.music_lines(width),
            "Setting" => self.setting_lines(width),
            _ => Vec::new(),
        };
        if let Some(input) = &self.input {
            body.push(gap());
            body.push(line(format!("{}  {}", input.label, t!("input.hint")), WARN));
            body.extend(wrapped(&format!("{}▌", input.text), width, "0"));
        }
        let mut out = vec![gap(), line(self.active.map_or("", |i| text::at(ITEMS[i].2)), ACCENT), gap()];
        let visible = height.saturating_sub(out.len());
        self.scroll = self.scroll.min(body.len().saturating_sub(visible));
        out.extend(body.into_iter().skip(self.scroll).take(visible));
        out
    }

    fn draw(&mut self) {
        // Another language was picked, here or in another menu: fetch and word everything afresh.
        if text::reload() {
            self.data.forget();
            (self.vpn, self.file_error, self.music_error) = (None, None, None);
            self.load();
        }
        let (width, height) = self.size;
        // Built first: reading a note marks it read, which the badges must reflect.
        let side = (self.active.is_some() && width > FOLDED + 10).then(|| self.panel(width - FOLDED - 2, height));
        let unread = |files: bool| self.inbox.iter().filter(|n| n.unread && n.attachments.is_empty() != files).count();
        let mut menu = vec![String::new()];
        self.step = if height > ITEMS.len() * 2 { 2 } else { 1 };
        for (i, (icon, name, label)) in ITEMS.iter().enumerate() {
            let count = match *name {
                "Inbox" => unread(false),
                "Files" => unread(true),
                _ => 0,
            };
            let badge = if count > 0 { format!(" •{count}") } else { String::new() };
            let label = format!("  {icon}  {}{badge}", text::at(*label));
            menu.push(if Some(i) == self.active {
                paint(&format!("{ACCENT};48;2;46;28;19"), &format!("{label:<w$}", w = FOLDED - 2))
            } else {
                paint(DIM, &label)
            });
            if self.step == 2 {
                menu.push(String::new());
            }
        }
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

    /// The click focused the rail; hand the keyboard back unless something is being typed.
    fn release(&self) {
        if self.input.is_none() {
            let _ = self.jobs.send(Job::FocusBack);
        }
    }

    fn click(&mut self, x: usize, y: usize) {
        if x > FOLDED {
            self.moved = false;
            if let Some(act) = self.rows.get(&y).cloned() {
                act(self);
            }
            self.draw();
            if !self.moved {
                self.release();
            }
            return;
        }
        if x != FOLDED && y >= 2 && (y - 2) % self.step == 0 && (y - 2) / self.step < ITEMS.len() {
            let item = (y - 2) / self.step;
            self.open((self.active != Some(item)).then_some(item));
        }
        self.release();
    }

    fn typed(&mut self, chunk: &str) {
        let Some(input) = &mut self.input else { return };
        // A long paste arrives in pieces: collect it until its end marker.
        if let Some(rest) = chunk.strip_prefix("\x1b[200~") {
            self.paste = Some(rest.into());
        } else if let Some(paste) = &mut self.paste {
            paste.push_str(chunk);
        }
        if let Some(paste) = &self.paste {
            let Some((body, _)) = paste.split_once("\x1b[201~") else { return };
            input.text += &body.replace("\r\n", "\n").replace('\r', "\n");
            self.paste = None;
        } else if chunk == "\x1b" {
            self.input = None;
        } else if chunk == "\r" {
            let value = input.text.trim().to_string();
            if value.is_empty() {
                return;
            }
            let submit = input.submit.clone();
            self.input = None;
            submit(self, &value);
            self.refresh_inbox();
        } else if !chunk.starts_with('\x1b') {
            // Held or fast keys arrive batched, so apply them one at a time.
            for c in chunk.chars() {
                if c == '\x7f' || c == '\x08' {
                    input.text.pop();
                } else if c >= ' ' {
                    input.text.push(c);
                }
            }
        }
        self.scroll = usize::MAX;
        self.draw();
        self.release();
    }

    /// Mouse reports are SGR: ESC [ < button ; x ; y (M press | m release). The rest is typing.
    fn input(&mut self, chunk: &str) {
        let mut mouse = false;
        for report in chunk.split("\x1b[<").skip(1) {
            let Some(end) = report.find(['M', 'm']) else { continue };
            let mut fields = report[..end].split(';').map(|f| f.parse::<usize>().ok());
            let (Some(Some(button)), Some(Some(x)), Some(Some(y))) = (fields.next(), fields.next(), fields.next()) else { continue };
            mouse = true;
            match button {
                64 | 65 => {
                    self.scroll = if button == 64 { self.scroll.saturating_sub(3) } else { self.scroll.saturating_add(3) };
                    self.draw();
                }
                0 if report[end..].starts_with('M') => self.click(x, y),
                _ => {}
            }
        }
        if !mouse {
            self.typed(chunk);
        }
    }
}

pub fn run() {
    console::raw_mode();
    console::write("\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1006h\x1b[?2004h");
    let (events, incoming) = channel();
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

    let mut ui = Ui {
        active: None,
        scroll: 0,
        step: 2,
        rows: HashMap::new(),
        size: console::size().unwrap_or((FOLDED, 24)),
        input: None,
        paste: None,
        moved: false,
        inbox: notes::list(),
        open_note: None,
        deleting: false,
        file_error: None,
        music_error: None,
        vpn: None,
        page: None,
        report: None,
        resuming: None,
        data: panels::Data::default(),
        setting: settings::State::default(),
        jobs,
        events,
    };
    ui.draw();
    let _ = ui.jobs.send(Job::Resize(false));
    music::start(); // resume after a reboot if it was left on

    let (mut refresh, mut alone) = (Instant::now(), Instant::now());
    let mut settle: Option<Instant> = None;
    loop {
        match incoming.recv_timeout(Duration::from_millis(200)) {
            Ok(Event::Input(chunk)) => ui.input(&chunk),
            Ok(Event::Apply(apply)) => {
                apply(&mut ui);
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
            ui.refresh_inbox();
            if ui.view() == "Worker" {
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
