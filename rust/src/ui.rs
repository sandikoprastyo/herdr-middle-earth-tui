//! The clickable rail: folded it is a column of items; a click widens it into a panel.
//! The views live in the submodules; this file owns the screen, the clicks and the typing.
mod boards;
mod buddy;
mod inbox;
mod panels;
mod settings;
mod update;

use crate::herdr::{self, layout_of, list, text};
use crate::text::{self, index};
use crate::width::{cells, cut as clip, unpainted, wrap};
use crate::{console, data, music, notes, proc};
use serde_json::json;
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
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
/// The menu folded to its icons, when the whole menu would leave the panel under `ROOMY` columns.
const ICONS: usize = 5;
const ROOMY: usize = 28;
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
    /// The text carries colours of our own making; any other text shows its escapes.
    painted: bool,
}

impl Line {
    /// What the panel writes for it.
    fn shown(&self, width: usize) -> String {
        if self.text.is_empty() {
            return String::new();
        }
        // A file name, title or diff line may carry escapes of its own.
        let text = if self.painted { Cow::Borrowed(self.text.as_str()) } else { unpainted(&self.text) };
        paint(if self.style.is_empty() { "0" } else { self.style }, &clip(&text, width))
    }
}

fn line(text: impl Into<String>, style: &'static str) -> Line {
    Line { text: text.into(), style, act: None, painted: false }
}

fn link(text: impl Into<String>, style: &'static str, act: impl Fn(&mut Ui) + 'static) -> Line {
    Line { text: text.into(), style, act: Some(Rc::new(act)), painted: false }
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

fn is_wide_button(line: &Line, width: usize) -> bool {
    line.act.is_some() && line.text.starts_with("[ ") && cells(&line.text) > width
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

/// The line above a folded menu about a newer release; short, so the version is never cut.
fn update_notice(latest: &str, rail: usize) -> String {
    if rail == ICONS { " ↑•".into() } else { format!("  ↑ v{latest}") }
}

fn paint(style: &str, text: &str) -> String {
    format!("\x1b[{style}m{text}\x1b[0m")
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
        let amount = delta.abs();
        herdr::report(
            "pane.resize",
            json!({ "pane_id": pane, "direction": direction, "amount": amount }),
            &["pane", "resize", "--pane", pane, "--direction", direction, "--amount", &format!("{amount:.4}")],
        )?;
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

/// The next job to do, and how many resizes were dropped on the way: only the last one queued counts.
fn next_job(queue: &mut VecDeque<Job>) -> (Option<Job>, usize) {
    let mut stale = 0;
    while let Some(job) = queue.pop_front() {
        if matches!(job, Job::Resize(_)) && queue.iter().any(|later| matches!(later, Job::Resize(_))) {
            stale += 1;
        } else {
            return (Some(job), stale);
        }
    }
    (None, stale)
}

fn work(pane: String, jobs: Receiver<Job>, events: Sender<Event>) {
    let mut queue = VecDeque::new();
    let resized = |count: usize| {
        if count > 0 {
            let _ = events.send(Event::Apply(Box::new(move |ui| ui.resizing -= count)));
        }
    };
    loop {
        if queue.is_empty() {
            let Ok(job) = jobs.recv() else { return };
            queue.push_back(job);
        }
        queue.extend(jobs.try_iter());
        let (job, stale) = next_job(&mut queue);
        resized(stale);
        let Some(job) = job else { continue };
        let resizes = usize::from(matches!(job, Job::Resize(_)));
        // These two fold the rail first, so a failure has to open it again to be read.
        let view = match job {
            Job::FocusAgent(_) => Some("Worker"),
            Job::OpenWiki(..) => Some("Wiki"),
            _ => None,
        };
        let done = match job {
            Job::Resize(open) => resize(&pane, open),
            Job::FocusBack => herdr::report(
                "pane.focus_direction",
                json!({ "pane_id": pane, "direction": "left" }),
                &["pane", "focus", "--pane", &pane, "--direction", "left"],
            ),
            Job::FocusAgent(agent) => herdr::report("agent.focus", json!({ "target": agent }), &["agent", "focus", &agent]),
            // Each page opens as its own tab next to the terminals.
            Job::OpenWiki(key, rare) => open_wiki(&pane, key, rare),
            // A rail left alone in its tab has nothing to sit beside.
            Job::ExitIfAlone => layout_of(Some(&pane)).map(|layout| {
                if list(&layout["panes"]).len() < 2 {
                    std::process::exit(0);
                }
            }),
        };
        match (done, view) {
            (Err(error), Some(view)) => {
                let _ = events.send(Event::Apply(Box::new(move |ui| ui.failed_away(view, error))));
            }
            // Written to the console it would scroll the menu away.
            (Err(error), None) => {
                let _ = events.send(Event::Apply(Box::new(move |ui| ui.say(error, BAD))));
            }
            (Ok(()), _) => {}
        }
        resized(resizes);
    }
}

struct Input {
    label: String,
    text: String,
    submit: Rc<dyn Fn(&mut Ui, &str)>,
    /// Where the panel was scrolled to before the box took it to the bottom.
    back: usize,
}

struct Ui {
    active: Option<usize>,
    scroll: usize,
    step: usize,
    /// The first menu item shown, for a pane too short for all of them.
    menu_top: usize,
    rows: HashMap<usize, Act>,
    size: (usize, usize),
    /// The column of the divider as last drawn: `FOLDED`, or `ICONS` in a narrow pane.
    rail: usize,
    input: Option<Input>,
    /// The pasted text still arriving.
    paste: Option<String>,
    /// A click handed focus to another pane, so don't pull it back.
    moved: bool,
    inbox: Vec<notes::Note>,
    open_note: Option<PathBuf>,
    /// The open note awaits delete confirmation.
    deleting: bool,
    /// What the last click did, or why it failed: (text, style), shown above the panel's title.
    notice: Option<(String, &'static str)>,
    vpn: Option<inbox::Vpn>,
    page: Option<(&'static str, bool)>,
    /// Pane of the worker whose report is being read.
    report: Option<String>,
    resuming: Option<panels::Resuming>,
    /// What the loaders fetched for the views.
    data: panels::Data,
    setting: settings::State,
    update: update::State,
    /// Outlives the views: the chat is still there when opened again.
    buddy: buddy::Buddy,
    jobs: Sender<Job>,
    events: Sender<Event>,
    /// Resizes asked for and not yet done.
    resizing: usize,
}

impl Ui {
    fn new(jobs: Sender<Job>, events: Sender<Event>) -> Ui {
        Ui {
            active: None,
            scroll: 0,
            step: 2,
            menu_top: 0,
            rows: HashMap::new(),
            size: (FOLDED, 24),
            rail: FOLDED,
            input: None,
            paste: None,
            moved: false,
            inbox: notes::list(),
            open_note: None,
            deleting: false,
            notice: None,
            vpn: None,
            page: None,
            report: None,
            resuming: None,
            data: panels::Data::default(),
            setting: settings::State::default(),
            update: update::State::default(),
            buddy: buddy::Buddy::default(),
            jobs,
            events,
            resizing: 0,
        }
    }

    /// Asks for the width that fits what is open.
    fn fit(&mut self) {
        self.resizing += 1;
        let _ = self.jobs.send(Job::Resize(self.widened()));
    }

    /// A panel was asked for and the pane has not widened for it yet.
    fn opening(&self) -> bool {
        self.widened() && self.resizing > 0 && self.size.0 <= FOLDED + 10
    }

    fn view(&self) -> &'static str {
        if self.buddy.chat {
            return "Buddy";
        }
        self.active.map_or("", |i| ITEMS[i].1)
    }

    /// Whether the panel is out: a menu item's, or the buddy's chat.
    fn widened(&self) -> bool {
        self.active.is_some() || self.buddy.chat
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
        self.input = Some(Input { label: label.into(), text: text.into(), submit: Rc::new(submit), back: self.scroll });
        self.scroll = usize::MAX;
    }

    fn say(&mut self, text: impl Into<String>, style: &'static str) {
        self.notice = Some((text.into(), style));
    }

    /// For clicks whose effect is outside the menu, or nowhere to be seen.
    fn report(&mut self, result: Result<(), String>, done: &str) {
        match result {
            Ok(()) => self.say(done, GOOD),
            Err(error) => self.say(error, BAD),
        }
    }

    fn failed_away(&mut self, view: &str, error: String) {
        if self.active.is_none() {
            self.open(ITEMS.iter().position(|(_, name, _)| *name == view));
        }
        self.say(error, BAD);
    }

    fn refresh_inbox(&mut self) {
        self.inbox = notes::list();
    }

    /// Rows left blank at the menu's foot for the buddy's window, which only stands where there
    /// is no text. A pane too short to list every item besides keeps none.
    fn den(&self) -> usize {
        if self.buddy.den() && self.size.1 > ITEMS.len() + buddy::DEN { buddy::DEN } else { 0 }
    }

    /// The installed version, for the menu's last row: whole, and only where the menu's `used`
    /// rows and the buddy leave that row free.
    fn version_row(&self, used: usize) -> Option<String> {
        let label = format!("  v{}", crate::update::CURRENT);
        let kept = if self.den() > 0 { buddy::DEN } else { usize::from(self.buddy.floats()) };
        let fits = used + kept < self.size.1 && label.len() < self.rail && label.len() <= self.size.0;
        fits.then(|| paint(DIM, &label))
    }

    /// Menu items that fit, one every `step` rows below the first.
    fn menu_shown(&self) -> usize {
        (self.size.1.saturating_sub(1 + self.den()) / self.step).min(ITEMS.len())
    }

    /// Forgets everything the previous view held.
    fn reset_view(&mut self) {
        // The item being opened stays in sight. Not `clamp`: a pane one row high shows none.
        if let Some(item) = self.active {
            self.menu_top = self.menu_top.max((item + 1).saturating_sub(self.menu_shown())).min(item);
        }
        self.scroll = 0;
        self.input = None;
        self.paste = None;
        self.open_note = None;
        self.page = None;
        self.report = None;
        self.resuming = None;
        self.vpn = None;
        self.deleting = false;
        self.notice = None;
        self.data = panels::Data::default();
        self.setting = settings::State::default();
        self.buddy.chat = false;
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
        self.refresh_inbox();
        // Before drawing, so a slow resize shows as opening.
        self.fit();
        self.draw();
        self.load();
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
            "Buddy" => self.buddy_lines(width),
            _ => Vec::new(),
        };
        if let Some(input) = &self.input {
            body.push(gap());
            body.extend(wrapped(&format!("{}  {}", input.label, t!("input.hint")), width, WARN));
            body.extend(wrapped(&format!("{}▌", input.text), width, "0"));
        }
        // Outside the scrolled body, so it is seen wherever the clicked button was.
        let mut out = match &self.notice {
            Some((text, style)) => wrapped(text, width, style).collect(),
            None => vec![gap()],
        };
        // A button's label is read in full: a narrow panel gets it on more lines, each clickable.
        if body.iter().any(|l| is_wide_button(l, width)) {
            body = body
                .into_iter()
                .flat_map(|l| {
                    if !is_wide_button(&l, width) {
                        return vec![l];
                    }
                    wrap(&l.text, width).into_iter().map(|text| Line { text, ..l.clone() }).collect()
                })
                .collect();
        }
        let title = if self.buddy.chat { "BUDDY" } else { self.active.map_or("", |i| text::at(ITEMS[i].2)) };
        let visible = height.saturating_sub(out.len() + 2);
        self.scroll = self.scroll.min(body.len().saturating_sub(visible));
        // Says there is more than fits, and which way.
        let above = if self.scroll > 0 { " ▲" } else { "" };
        let below = if self.scroll + visible < body.len() { " ▼" } else { "" };
        out.extend([line(format!("{title}{above}{below}"), ACCENT), gap()]);
        out.extend(body.into_iter().skip(self.scroll).take(visible));
        out
    }

    fn draw(&mut self) {
        // Another language was picked, here or in another menu: fetch and word everything afresh.
        if text::reload() {
            self.data.forget();
            (self.vpn, self.notice) = (None, None);
            self.load();
        }
        let (width, height) = self.size;
        self.buddy.follow(&data::config());
        // Turned off, here or in another menu, while its chat was out.
        if self.buddy.chat && !self.buddy.on {
            self.buddy.chat = false;
            self.fit();
        }
        // A pane that cannot widen any further still shows its panel, beside the icons.
        let shown_side = self.widened() && width >= FOLDED && (width > FOLDED + 10 || !self.opening());
        self.rail = if shown_side && width < FOLDED + 2 + ROOMY { ICONS } else { FOLDED };
        let rail = self.rail;
        // Built first: reading a note marks it read, which the badges must reflect.
        let side = shown_side.then(|| self.panel(width - rail - 2, height));
        let unread = |files: bool| self.inbox.iter().filter(|n| n.unread && n.attachments.is_empty() != files).count();
        let head = if self.opening() {
            Some(format!("  {}", t!("menu.opening")))
        } else {
            self.update.latest.as_ref().map(|latest| update_notice(latest, rail))
        };
        let mut menu = vec![head.map_or_else(String::new, |head| paint(WARN, &clip(&head, rail - 1)))];
        self.step = if height > ITEMS.len() * 2 + self.den() { 2 } else { 1 };
        let shown = self.menu_shown();
        self.menu_top = self.menu_top.min(ITEMS.len() - shown);
        for (i, (icon, name, label)) in ITEMS.iter().enumerate().skip(self.menu_top).take(shown) {
            let count = match *name {
                "Inbox" => unread(false),
                "Files" => unread(true),
                _ => 0,
            };
            let label = if rail == ICONS {
                format!(" {icon}{}", if count > 0 { "•" } else { "" })
            } else {
                let badge = if count > 0 { format!(" •{count}") } else { String::new() };
                format!("  {icon}  {}{badge}", text::at(*label))
            };
            // On the first and last item shown: more of the menu is a wheel turn away.
            let more = if i == self.menu_top && i > 0 {
                "▲"
            } else if i + 1 == self.menu_top + shown && i + 1 < ITEMS.len() {
                "▼"
            } else {
                ""
            };
            let pad = " ".repeat((rail - 2).saturating_sub(cells(&label)));
            menu.push(if Some(i) == self.active {
                format!("{}{}", paint(&format!("{ACCENT};48;2;46;28;19"), &format!("{label}{pad}")), paint(DIM, more))
            } else {
                paint(DIM, &format!("{label}{pad}{more}"))
            });
            if self.step == 2 {
                menu.push(String::new());
            }
        }
        self.rows.clear();
        let version = self.version_row(menu.len());
        let floating = self.buddy.place(height - usize::from(version.is_some()), menu.len(), rail - 1);
        let mut out = String::new();
        for y in 0..height {
            // Nothing is written past the pane's edge: a long last line would scroll the screen and
            // every click would land one row off.
            let item = floating.iter().find(|(row, _)| *row == y + 1).map(|(_, text)| text).or_else(|| menu.get(y));
            let item = item.or(version.as_ref().filter(|_| y + 1 == height));
            out += &format!("\x1b[{};1H{}\x1b[K", y + 1, item.map_or_else(String::new, |item| clip(item, width)));
            let Some(side) = &side else { continue };
            let entry = side.get(y);
            if let Some(act) = entry.and_then(|e| e.act.clone()) {
                self.rows.insert(y + 1, act);
            }
            let body = entry.map_or(String::new(), |e| e.shown(width - rail - 2));
            out += &format!("\x1b[{};{rail}H{} {body}", y + 1, paint(DIM, "│"));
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
        // The next click ends the last one's notice.
        let before = self.notice.take();
        if x > self.rail {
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
        if x < self.rail && self.buddy.hit(y) {
            // As with the menu items: a second click before the chat shows does not close it.
            if !self.buddy.chat || !self.opening() {
                self.buddy.voice();
                self.poke();
            }
        } else if x < self.rail && y == 1 && self.update.latest.is_some() && !self.opening() {
            self.open(ITEMS.iter().position(|item| item.1 == "Setting"));
        } else if x != self.rail && y >= 2 && (y - 2) % self.step == 0 && (y - 2) / self.step < self.menu_shown() {
            let item = (y - 2) / self.step + self.menu_top;
            // A second click before the panel shows means "open", not "close it again".
            if self.active != Some(item) || !self.opening() {
                self.open((self.active != Some(item)).then_some(item));
            }
        } else {
            self.notice = before;
        }
        self.release();
    }

    fn typed(&mut self, chunk: &str) {
        if self.input.is_none() {
            return;
        }
        self.feed(chunk);
        // Only while a box is open is the panel held at the bottom.
        if self.input.is_some() {
            self.scroll = usize::MAX;
        }
        self.draw();
        self.release();
    }

    /// Applies one read of the console to the box. Held or fast keys arrive batched, Enter among
    /// them when the menu was busy, so they are taken one at a time.
    fn feed(&mut self, chunk: &str) {
        let mut rest = chunk;
        while !rest.is_empty() {
            let Some(input) = &mut self.input else { return };
            // A long paste arrives in pieces: collect it until its end marker.
            if let Some(paste) = &mut self.paste {
                paste.push_str(rest);
                let Some(end) = paste.find("\x1b[201~") else { return };
                input.text += &paste[..end].replace("\r\n", "\n").replace('\r', "\n");
                let after = paste.split_off(end + "\x1b[201~".len());
                self.paste = None;
                return self.feed(&after);
            }
            let Some(key) = console::keys(rest).next() else { return };
            rest = &rest[key.len()..];
            match key {
                "\x1b[200~" => self.paste = Some(String::new()),
                "\x1b" => {
                    self.scroll = input.back;
                    self.input = None;
                }
                "\r" => {
                    let value = input.text.trim().to_string();
                    if !value.is_empty() {
                        let submit = input.submit.clone();
                        self.scroll = input.back;
                        (self.input, self.notice) = (None, None);
                        submit(self, &value);
                        self.refresh_inbox();
                    }
                }
                "\x7f" | "\x08" => {
                    input.text.pop();
                }
                // Arrows, function keys and other control characters type nothing.
                key => input.text.extend(key.chars().next().filter(|c| *c >= ' ')),
            }
        }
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
                    // Over a menu that does not fit, the wheel moves the menu.
                    if x < self.rail && self.menu_shown() < ITEMS.len() {
                        self.menu_top = if button == 64 { self.menu_top.saturating_sub(1) } else { self.menu_top + 1 };
                    } else {
                        self.scroll = if button == 64 { self.scroll.saturating_sub(3) } else { self.scroll.saturating_add(3) };
                    }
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
    // Autowrap off as well: should a terminal count a character wider than we do, it is clipped.
    console::write("\x1b[?1049h\x1b[?7l\x1b[?25l\x1b[?1000h\x1b[?1006h\x1b[?2004h");
    let (events, incoming) = channel();
    let (jobs, queue) = channel();
    let pane = std::env::var("HERDR_PANE_ID").unwrap_or_default();
    let failures = events.clone();
    let own = pane.clone();
    thread::spawn(move || work(pane, queue, failures));
    let reader = events.clone();
    thread::spawn(move || {
        while let Some(chunk) = console::read() {
            if reader.send(Event::Input(chunk)).is_err() {
                return;
            }
        }
        let _ = reader.send(Event::Closed);
    });

    let mut ui = Ui::new(jobs, events);
    ui.size = console::size().unwrap_or((FOLDED, 24));
    ui.update_tick();
    ui.draw();
    ui.fit();
    // Resume after a reboot if it was left on.
    if let Err(error) = music::start() {
        ui.say(error, BAD);
    }

    let (mut refresh, mut alone) = (Instant::now(), Instant::now());
    let mut settle: Option<Instant> = None;
    loop {
        match incoming.recv_timeout(Duration::from_millis(200)) {
            Ok(Event::Input(chunk)) => ui.input(&chunk),
            Ok(Event::Apply(apply)) => {
                apply(&mut ui);
                ui.draw();
            }
            Ok(Event::Closed) => return console::write("\x1b[?7h"),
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
            ui.fit();
        }
        ui.buddy_tick(Instant::now());
        ui.answer_pet(&own);
        if refresh.elapsed() >= Duration::from_secs(3) {
            refresh = Instant::now();
            ui.refresh_inbox();
            ui.update_tick();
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
    use super::{ITEMS, Job, Ui, VecDeque, channel, line, next_job};

    #[test]
    fn a_wiki_page_keeps_its_colours_and_outside_text_does_not() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.active = ITEMS.iter().position(|item| item.1 == "Wiki");
        ui.page = Some(("gimli", false));
        let screen: String = ui.panel(53, 200).iter().map(|l| l.shown(53)).collect();
        assert!(!screen.contains('␛') && screen.contains(['▀', '▄']));
        assert!(line("\x1b[8mhidden", "0").shown(40).contains("␛[8mhidden"));
    }

    #[test]
    fn a_second_click_closes_only_once_the_panel_could_be_seen() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.size = (18, 30);
        ui.click(3, 2);
        ui.click(3, 2);
        assert_eq!(ui.active, Some(0));
        ui.resizing = 0; // the resize is done, or failed
        ui.click(3, 2);
        assert_eq!(ui.active, None);
    }

    #[test]
    fn every_resize_asked_for_is_counted() {
        let (jobs, asked) = channel();
        let mut ui = Ui::new(jobs, channel().0);
        ui.size = (18, 30);
        ui.toggle_chat();
        ui.toggle_chat();
        ui.click(3, 2);
        let resizes = asked.try_iter().filter(|job| matches!(job, Job::Resize(_))).count();
        assert_eq!(ui.resizing, resizes);
    }

    #[test]
    fn only_the_last_queued_resize_is_done_and_the_rest_keep_their_order() {
        let mut queue = VecDeque::from([Job::Resize(true), Job::FocusBack, Job::Resize(false)]);
        assert!(matches!(next_job(&mut queue), (Some(Job::FocusBack), 1)));
        assert!(matches!(next_job(&mut queue), (Some(Job::Resize(false)), 0)));
        assert!(matches!(next_job(&mut queue), (None, 0)));
    }

    #[test]
    fn a_click_result_is_seen_however_far_the_panel_is_scrolled() {
        let mut ui = Ui::new(channel().0, channel().0);
        for (result, said) in [(Ok(()), "done"), (Err("clip is gone".to_string()), "clip is gone")] {
            ui.report(result, "done");
            ui.scroll = usize::MAX;
            assert_eq!(ui.panel(40, 5)[0].text, said);
        }
        ui.click(20, 9);
        assert_eq!(ui.panel(40, 5)[0].text, "");
    }

    #[test]
    fn a_short_pane_reaches_every_menu_item() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.size = (46, 9);
        ui.step = 1;
        assert_eq!(ui.menu_shown(), 8);
        ui.input("\x1b[<65;3;3M\x1b[<65;3;3M\x1b[<65;3;3M");
        assert_eq!(ui.menu_top, 3);
        ui.input("\x1b[<64;3;3M");
        assert_eq!(ui.menu_top, 2);
    }

    #[test]
    fn keys_read_together_are_each_applied() {
        use std::{cell::RefCell, rc::Rc};
        let sent = Rc::new(RefCell::new(Vec::new()));
        let mut ui = Ui::new(channel().0, channel().0);
        let ask = |ui: &mut Ui| {
            let sent = sent.clone();
            ui.start_input("label", "", move |_, text| sent.borrow_mut().push(text.to_string()));
        };
        ask(&mut ui);
        ui.input("abd\x7fc\x1bOP\x1b[A\r");
        ask(&mut ui);
        ui.input("\x1b[200~one\r\ntwo\x1b[20");
        ui.input("1~!\r");
        assert_eq!(*sent.borrow(), ["abc", "one\ntwo!"]);
        ask(&mut ui);
        ui.input("x\x1b");
        assert!(ui.input.is_none());
    }

    #[test]
    fn a_pane_one_row_high_does_not_panic() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.size = (18, 1);
        ui.active = Some(3);
        ui.reset_view();
        assert!(ui.menu_top <= 3);
    }

    #[test]
    fn a_narrow_pane_folds_the_menu_to_icons_and_keeps_every_label() {
        let mut ui = Ui::new(channel().0, channel().0);
        for (width, rail) in [(18, 5), (27, 5), (36, 5), (54, 16)] {
            ui.size = (width, 30);
            ui.active = Some(0);
            ui.draw();
            assert_eq!(ui.rail, rail, "{width}");
            assert!(!ui.rows.is_empty(), "{width}");
        }
        ui.active = None;
        ui.draw();
        assert_eq!(ui.rail, 16);
        ui.active = Some(0);
        let lines = ui.panel(12, 40);
        let buttons: Vec<_> = lines.iter().filter(|l| l.act.is_some()).map(|l| l.text.as_str()).collect();
        assert!(buttons.len() > 2 && buttons.iter().all(|t| super::cells(t) <= 12), "{buttons:?}");
    }

    #[test]
    fn a_cut_off_panel_says_which_way_there_is_more() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.active = Some(10);
        let title = |ui: &mut Ui| ui.panel(36, 8)[1].text.clone();
        assert!(title(&mut ui).ends_with(" ▼"));
        ui.scroll = 3;
        assert!(title(&mut ui).ends_with(" ▲ ▼"));
        ui.scroll = usize::MAX;
        assert!(title(&mut ui).ends_with(" ▲"));
    }

    #[test]
    fn the_update_notice_opens_settings_on_the_install_button() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.size = (60, 30);
        ui.click(3, 1);
        assert_eq!(ui.active, None, "no release, nothing to click");
        ui.update.latest = Some("999.0.0".into());
        ui.click(3, 1);
        assert_eq!(ui.view(), "Setting");
        assert!(ui.panel(40, 30).iter().any(|l| l.act.is_some() && l.text.contains("999.0.0")));
    }

    #[test]
    fn the_update_notice_fits_the_folded_menu_whole() {
        let notice = super::update_notice("10.12.14", super::FOLDED);
        assert!(super::clip(&notice, super::FOLDED - 1).ends_with("v10.12.14"), "{notice}");
    }

    #[test]
    fn leaving_an_input_box_goes_back_to_where_the_panel_was() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.scroll = 4;
        ui.start_input("label", "", |_, _| {});
        ui.input("x");
        assert_eq!(ui.scroll, usize::MAX);
        ui.input("\x1b");
        assert_eq!(ui.scroll, 4);
    }
}
