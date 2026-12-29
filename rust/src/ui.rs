//! The clickable rail: folded it is a column of items; a click widens it into a panel.
use crate::herdr::{self, layout_of, list, text};
use crate::{console, worker};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

const ITEMS: [(&str, &str); 11] = [
    ("◈", "Inbox"), ("⑂", "PR"), ("◎", "Issue"), ("▦", "Kanban"), ("▥", "Ringkasan"), ("▤", "Files"),
    ("±", "Changes"), ("☻", "Worker"), ("❖", "Wiki"), ("♪", "Musik"), ("⚙", "Setting"),
];
const WORKER: usize = 7;
const WIKI: usize = 8;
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
    Wiki,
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
    Workers(Result<Vec<worker::Worker>, String>),
    Closed,
}

/// Work that talks to Herdr one call at a time, so resizes and focus don't race.
enum Job {
    Resize(bool),
    FocusBack,
    FocusAgent(String),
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

fn work(pane: String, jobs: Receiver<Job>) {
    for job in jobs {
        let done = match job {
            Job::Resize(open) => resize(&pane, open),
            Job::FocusBack => herdr::run(&["pane", "focus", "--pane", &pane, "--direction", "left"]).map(drop),
            Job::FocusAgent(agent) => herdr::run(&["agent", "focus", &agent]).map(drop),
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

struct Ui {
    active: Option<usize>,
    scroll: usize,
    step: usize,
    rows: HashMap<usize, Act>,
    workers: Option<Result<Vec<worker::Worker>, String>>,
    size: (usize, usize),
    jobs: Sender<Job>,
    events: Sender<Event>,
}

impl Ui {
    fn load(&self) {
        if self.active != Some(WORKER) {
            return;
        }
        let events = self.events.clone();
        thread::spawn(move || {
            let _ = events.send(Event::Workers(worker::load()));
        });
    }

    fn worker_lines(&self, width: usize) -> Vec<Line> {
        let workers = match &self.workers {
            None => return vec![line("Memuat…", DIM)],
            Some(Err(error)) => return wrap(error, width).into_iter().map(|t| line(t, BAD)).collect(),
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
            let jump = |text: String, style| Line { text: clip(&text, width), style, act: Some(Act::Jump(w.pane.clone())) };
            out.push(jump(format!("{icon} {}", w.name), color));
            out.push(jump(format!("  {} · {}", w.state, w.space), DIM));
            out.push(jump(format!("  {}", w.info), DIM));
            out.push(jump(format!("  {}", w.title), DIM));
            if worker::is_hero(&w.name) {
                out.push(Line { text: "  ❖ Siapa dia?".into(), style: DIM, act: Some(Act::Wiki) });
            }
            out.push(Line::default());
        }
        out
    }

    fn panel(&mut self, active: usize, width: usize, height: usize) -> Vec<Line> {
        let body = if active == WORKER { self.worker_lines(width) } else { vec![line("Belum terhubung.", DIM)] };
        let mut out = vec![Line::default(), line(ITEMS[active].1, ACCENT), Line::default()];
        let visible = height.saturating_sub(out.len());
        self.scroll = self.scroll.min(body.len().saturating_sub(visible));
        out.extend(body.into_iter().skip(self.scroll).take(visible));
        out
    }

    fn draw(&mut self) {
        let (width, height) = self.size;
        let mut menu = vec![String::new()];
        self.step = if height > ITEMS.len() * 2 { 2 } else { 1 };
        for (i, (icon, name)) in ITEMS.iter().enumerate() {
            let label = format!("  {icon}  {name}");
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
        self.workers = None;
        self.draw();
        self.load();
        let _ = self.jobs.send(Job::Resize(item.is_some()));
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
                Some(Act::Wiki) => self.open(Some(WIKI)),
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
    let mut ui = Ui { active: None, scroll: 0, step: 2, rows: HashMap::new(), workers: None, size, jobs, events };
    ui.draw();
    let _ = ui.jobs.send(Job::Resize(false));

    let (mut refresh, mut alone) = (Instant::now(), Instant::now());
    let mut settle: Option<Instant> = None;
    loop {
        match inbox.recv_timeout(Duration::from_millis(200)) {
            Ok(Event::Input(chunk)) => ui.input(&chunk),
            Ok(Event::Workers(workers)) => {
                ui.workers = Some(workers);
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
            ui.load();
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
