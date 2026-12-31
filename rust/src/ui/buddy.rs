//! The buddy, Gollum or Sméagol: floats in the menu column below the items, remarks on things from
//! built-in lines, and chats in the panel. Only the chat calls a model, through the brain, which
//! can't edit or run anything.
use super::*;
use crate::brain::Brain;
use crate::data::{self, Config};
use crate::fellowship;
use crate::pet;
use crate::sprite::sprite;
use crate::voice::{self, Cue};
use crate::text::{at, fill};
use crate::time;
use crate::width::{cells, unpainted};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::LazyLock;

/// The config values, and the names people see; Sméagol first, as the default.
const MODES: [(&str, &str); 2] = [("smeagol", "Sméagol"), ("gollum", "Gollum")];
/// Columns left of the divider.
const WIDTH: usize = FOLDED - 1;
const BUBBLE: usize = 5;
/// Rows kept for the window buddy: enough for its picture in cells of the usual height.
pub(super) const DEN: usize = 8;
/// Text rows of the drawing kept where the whole of it does not fit: the head, down to the eyes.
const HEAD: usize = 4;
/// Each mode's drawing as half-block rows.
static ART: LazyLock<[Vec<String>; 2]> = LazyLock::new(|| ["gollum", "gollum-mean"].map(|name| crate::wiki::blocks(&sprite(name))));
const STEP: Duration = Duration::from_millis(800);
const FIRST: Duration = Duration::from_secs(4);
const EVERY: Duration = Duration::from_secs(90);
const SHOWN: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_secs(10);
/// Turns the model is shown; older ones stay on screen only.
const REMEMBERED: usize = 20;
/// The Herdr agent a chat is handed to.
const COORDINATOR: &str = "gandalf";

const SYSTEM: [usize; 2] = [index("buddy.system.smeagol"), index("buddy.system.gollum")];
const IDLE: [[usize; 5]; 2] = [
    [index("buddy.idle.smeagol.1"), index("buddy.idle.smeagol.2"), index("buddy.idle.smeagol.3"), index("buddy.idle.smeagol.4"), index("buddy.idle.smeagol.5")],
    [index("buddy.idle.gollum.1"), index("buddy.idle.gollum.2"), index("buddy.idle.gollum.3"), index("buddy.idle.gollum.4"), index("buddy.idle.gollum.5")],
];
const LATE: [usize; 2] = [index("buddy.late.smeagol"), index("buddy.late.gollum")];
const BLOCKED: [usize; 2] = [index("buddy.blocked.smeagol"), index("buddy.blocked.gollum")];
const DONE: [usize; 2] = [index("buddy.done.smeagol"), index("buddy.done.gollum")];
const CLICK: [usize; 2] = [index("buddy.click.smeagol"), index("buddy.click.gollum")];

struct Turn {
    /// `None` is the person, else the mode that answered.
    who: Option<usize>,
    text: String,
}

pub struct Buddy {
    pub on: bool,
    /// It stands in its own window, so the column stays empty.
    window: bool,
    den: bool,
    sound: bool,
    mode: usize,
    icon: String,
    /// The chat is what the panel shows.
    pub chat: bool,
    history: Vec<Turn>,
    /// The conversation an answer is awaited for; clearing the chat starts the next one.
    pending: Option<usize>,
    conversation: usize,
    failed: Option<String>,
    /// The conversation on its way to the coordinator.
    handing: Option<usize>,
    /// How the last hand-over went, and its style.
    handed: Option<(String, &'static str)>,
    /// The remark in the bubble, and until when.
    said: Option<(String, Instant)>,
    next: Instant,
    remarks: usize,
    frame: usize,
    stepped: Instant,
    polled: Option<Instant>,
    /// Each agent's status at the last look; `None` before the first one.
    agents: Option<HashMap<String, String>>,
    /// Screen rows it may stand in, from the last full draw.
    height: usize,
    /// Screen rows the menu items take, from the last full draw.
    used: usize,
    /// Columns it may take, left of the divider as last drawn.
    width: usize,
    /// What is on screen now: (row from 1, painted text).
    rows: Vec<(usize, String)>,
}

impl Default for Buddy {
    fn default() -> Self {
        let now = Instant::now();
        Buddy {
            on: false,
            window: false,
            den: false,
            sound: false,
            mode: 0,
            icon: String::new(),
            chat: false,
            history: Vec::new(),
            pending: None,
            conversation: 0,
            failed: None,
            handing: None,
            handed: None,
            said: None,
            next: now + FIRST,
            remarks: 0,
            frame: 0,
            stepped: now,
            polled: None,
            agents: None,
            height: 0,
            used: 0,
            width: WIDTH,
            rows: Vec::new(),
        }
    }
}

/// Where the buddy goes: only rows the menu leaves empty, or else the blank top row. Every free row
/// is returned, so the previous position is wiped. The drawing gives way to the words.
fn float(height: usize, used: usize, art: &[String], face: &str, said: Option<&str>, frame: usize, width: usize) -> Vec<(usize, String)> {
    let pad = |text: String, style: &str| {
        let text = clip(&text, width);
        let space = " ".repeat(width.saturating_sub(cells(&text)));
        format!("{}{space}", paint(style, &text))
    };
    // The remark is the model's words.
    let said = said.map(unpainted);
    let said = said.as_deref();
    let free = height.saturating_sub(used);
    if free < 2 {
        // One line: the icon, then the remark.
        let icon = face.split(' ').next().unwrap_or_default();
        let text = said.map_or_else(|| face.to_string(), |said| format!("{icon} {said}"));
        let row = if free == 1 { height } else { 1 };
        return if height == 0 { Vec::new() } else { vec![(row, pad(text, ACCENT))] };
    }
    let mut bubble = said.map_or_else(Vec::new, |said| wrap(said, width - 1));
    let room = BUBBLE.min(free - 1);
    if bubble.len() > room {
        bubble.truncate(room);
        if let Some(last) = bubble.last_mut() {
            *last = format!("{}…", clip(last, width - 2).trim_end_matches('…'));
        }
    }
    let drawn = [art.len(), HEAD.min(art.len())].into_iter().find(|rows| rows + 1 + bubble.len() <= free).unwrap_or(0);
    let block = drawn + 1 + bubble.len();
    // It drifts sideways, and up a row when there is one to spare.
    let lift = if free > block { frame / 2 % 2 } else { 0 };
    let top = height + 1 - block - lift;
    let mut rows: Vec<(usize, String)> = (used + 1..=height).map(|row| (row, " ".repeat(width))).collect();
    let drift = [0, 1, 2, 1][frame % 4];
    for (i, line) in art.iter().take(drawn).enumerate() {
        let spare = WIDTH.saturating_sub(cells(line));
        let left = drift.min(spare);
        // The leading reset marks the row as painted, for `hit`.
        rows[top - used - 1 + i].1 = format!("\x1b[0m{}{line}{}", " ".repeat(left), " ".repeat(spare - left));
    }
    let name = top - used - 1 + drawn;
    rows[name].1 = pad(format!("{}{face}", " ".repeat(drift)), ACCENT);
    for (i, line) in bubble.into_iter().enumerate() {
        rows[name + 1 + i].1 = pad(format!(" {line}"), DIM);
    }
    rows
}

/// What changed since the last look that is worth a remark: a newly blocked agent before a done one.
fn news(before: &HashMap<String, String>, agents: &[Value]) -> Option<(bool, String)> {
    let changed = |status: &str| {
        agents
            .iter()
            .find(|a| text(&a["agent_status"]) == status && before.get(text(&a["pane_id"])).is_some_and(|was| was != status))
            .map(|a| a["display_agent"].as_str().unwrap_or_else(|| text(&a["agent"])).to_string())
    };
    changed("blocked").map(|name| (true, name)).or_else(|| changed("done").map(|name| (false, name)))
}

fn transcript(history: &[Turn]) -> String {
    history
        .iter()
        .map(|turn| format!("{}: {}", turn.who.map_or(t!("note.you"), |mode| MODES[mode].1), turn.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Writes `chat` to a file in `folder` and asks the coordinator among `agents` to read it, so none
/// of it is on a command line. Returns what to tell the person, and its style.
fn hand_over(agents: &[Value], folder: &Path, chat: &str) -> Result<(String, &'static str), String> {
    let Some(agent) = agents.iter().find(|a| text(&a["name"]) == COORDINATOR) else { return Ok((t!("buddy.send.none").into(), WARN)) };
    let held = fellowship::prompt(agent, || {
        let file = folder.join(format!("{}.md", time::now_ms()));
        std::fs::create_dir_all(folder)
            .and_then(|()| data::write_atomic(&file, format!("{}\n\n{chat}\n", t!("buddy.send.file"))))
            .map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(t!("buddy.send.prompt", path = file.display()))
    })?;
    Ok(held.map_or_else(|| (t!("buddy.send.sent").into(), GOOD), |why| (t!("buddy.send.held", why = why), WARN)))
}

impl Buddy {
    fn name(&self) -> &'static str {
        MODES[self.mode].1
    }

    /// Takes the settings, before anything is drawn from them.
    pub fn follow(&mut self, config: &Config) {
        self.on = config.buddy;
        if config.buddy_window && !self.window {
            // Start the window at the next tick rather than at the next poll.
            self.polled = None;
        }
        self.window = config.buddy_window;
        self.den = config.buddy && config.buddy_window && config.buddy_den;
        if config.buddy && config.buddy_sound && !self.sound {
            // The column's buddy has no other chance to make them before the first click.
            if !cfg!(test) {
                voice::prepare();
            }
        }
        self.sound = config.buddy && config.buddy_sound;
        self.mode = MODES.iter().position(|(value, _)| *value == config.buddy_mode).unwrap_or(0);
        // The font keeps Gollum's face where a hero's rare edition would be.
        self.icon = data::find("gollum").map_or_else(String::new, |entry| data::icon(entry, self.mode == 1, config.pixel_icons));
    }

    /// Whether the menu keeps room for the buddy's window.
    pub fn den(&self) -> bool {
        self.den
    }

    /// Whether it is drawn in the menu's own rows.
    pub fn floats(&self) -> bool {
        self.on && !self.window
    }

    /// Puts it on screen for a full draw, in the first `height` rows; `used` is how many of them
    /// the menu takes.
    pub fn place(&mut self, height: usize, used: usize, width: usize) -> &[(usize, String)] {
        (self.height, self.used, self.width) = (height, used, width);
        self.rows = self.frame_rows();
        &self.rows
    }

    fn frame_rows(&self) -> Vec<(usize, String)> {
        let height = self.height;
        if !self.floats() {
            return Vec::new();
        }
        let face = format!("{} {}", self.icon, self.name());
        let said = if self.pending.is_some() { Some(t!("buddy.thinking")) } else { self.said.as_ref().map(|(text, _)| text.as_str()) };
        // Beside the icons there is room for the icon only; a remark would run into the panel.
        if self.width < WIDTH {
            return float(height, self.used, &[], &self.icon, None, self.frame, self.width);
        }
        float(height, self.used, &ART[self.mode], &face, said, self.frame, self.width)
    }

    /// Whether a click on `row` is on the buddy. A row either side counts, as it drifts up and
    /// down; the rest of the empty space does nothing.
    pub fn hit(&self, row: usize) -> bool {
        let painted = || self.rows.iter().filter(|(_, text)| text.starts_with('\x1b')).map(|(y, _)| *y);
        let (Some(first), Some(last)) = (painted().min(), painted().max()) else { return false };
        (first - 1..=last + 1).contains(&row) && self.rows.iter().any(|(y, _)| *y == row)
    }

    fn remark(&mut self, text: String, now: Instant) {
        self.said = Some((text, now + SHOWN));
        self.next = now + EVERY;
    }

    pub(super) fn voice(&self) {
        if self.sound {
            voice::play(self.mode, Cue::Click);
        }
    }

    /// A built-in line, chosen by the clock and the turn; no model is asked.
    fn idle(&mut self, hour: u16, now: Instant) {
        let late = !(5..23).contains(&hour) && self.remarks % 2 == 0;
        let key = if late { LATE[self.mode] } else { IDLE[self.mode][self.remarks % IDLE[self.mode].len()] };
        self.remarks += 1;
        self.remark(at(key).to_string(), now);
    }
}

impl Ui {
    /// Moves the buddy and lets it speak, repainting only its own rows.
    pub(super) fn buddy_tick(&mut self, now: Instant) {
        if !self.buddy.on {
            return;
        }
        if self.buddy.polled.is_none_or(|at| now - at >= POLL) {
            self.buddy.polled = Some(now);
            if self.buddy.window {
                self.background(pet::ensure, |ui, started| {
                    if let Err(error) = started {
                        ui.say(error, BAD);
                    }
                });
                return;
            }
            self.background(herdr::agents, |ui, reply| {
                let Ok(reply) = reply else { return };
                let agents = list(&reply["agents"]);
                let buddy = &mut ui.buddy;
                if let Some((blocked, name)) = buddy.agents.as_ref().and_then(|before| news(before, agents)) {
                    let key = if blocked { BLOCKED } else { DONE }[buddy.mode];
                    buddy.remark(fill(at(key), &[("name", &name)]), Instant::now());
                }
                buddy.agents = Some(agents.iter().map(|a| (text(&a["pane_id"]).to_string(), text(&a["agent_status"]).to_string())).collect());
            });
        }
        if self.buddy.window || now - self.buddy.stepped < STEP {
            return;
        }
        self.buddy.stepped = now;
        self.buddy.frame += 1;
        if self.buddy.said.as_ref().is_some_and(|(_, until)| now >= *until) {
            self.buddy.said = None;
        }
        if now >= self.buddy.next && !self.buddy.chat && self.buddy.pending.is_none() {
            self.buddy.idle(time::hour(), now);
        }
        let rows = self.buddy.frame_rows();
        if rows != self.buddy.rows {
            let out: String = rows.iter().map(|(y, row)| format!("\x1b[{y};1H{}", clip(row, self.size.0))).collect();
            console::write(&out);
            self.buddy.rows = rows;
        }
    }

    pub(super) fn toggle_chat(&mut self) {
        let open = !self.buddy.chat;
        self.active = None;
        self.reset_view();
        self.buddy.chat = open;
        if open {
            (self.buddy.said, self.scroll) = (None, usize::MAX);
        }
        // Before drawing, so a slow resize shows as opening.
        self.fit();
        self.draw();
    }

    /// A click on the buddy, here or on its window: the chat opens or closes, and it says hello.
    pub(super) fn poke(&mut self) {
        self.toggle_chat();
        if self.buddy.chat {
            let key = CLICK[self.buddy.mode];
            self.buddy.remark(at(key).to_string(), Instant::now());
            self.draw();
        }
    }

    /// Takes up a click on the buddy's window that was meant for this menu's `pane`.
    pub(super) fn answer_pet(&mut self, pane: &str) {
        let request = pet::chat_request();
        if std::fs::read_to_string(&request).is_ok_and(|asked| asked == pane) {
            let _ = std::fs::remove_file(request);
            if self.buddy.on {
                self.poke();
            }
        }
    }

    fn type_chat(&mut self, text: &str) {
        let label = t!("buddy.label", name = self.buddy.name());
        self.start_input(&label, text, |ui, said| ui.send_chat(said));
    }

    fn send_chat(&mut self, said: &str) {
        if self.buddy.pending.is_some() {
            // The words stay in the box until the last answer is in.
            self.say(t!("buddy.wait"), WARN);
            return self.type_chat(said);
        }
        self.buddy.history.push(Turn { who: None, text: said.into() });
        self.buddy.handed = None;
        self.ask_buddy();
        // The box stays for the next line; Esc closes it.
        self.type_chat("");
    }

    fn ask_buddy(&mut self) {
        let (mode, conversation) = (self.buddy.mode, self.buddy.conversation);
        self.buddy.pending = Some(conversation);
        self.buddy.failed = None;
        let system = at(SYSTEM[mode]);
        let history = &self.buddy.history;
        let prompt = t!("buddy.prompt", history = transcript(&history[history.len().saturating_sub(REMEMBERED)..]), name = MODES[mode].1);
        let config = data::config();
        self.background(
            move || {
                let dir = data::dir();
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                Brain::named(&config.brain).ask_as(&config.light_model, &config.light_effort, system, &prompt, &[], &dir)
            },
            move |ui, reply| ui.answered(mode, conversation, reply),
        );
    }

    fn answered(&mut self, mode: usize, conversation: usize, reply: Result<String, String>) {
        if self.buddy.pending != Some(conversation) {
            return;
        }
        self.buddy.pending = None;
        match reply {
            Ok(text) => self.buddy.history.push(Turn { who: Some(mode), text }),
            Err(why) => self.buddy.failed = Some(why),
        }
        if self.buddy.chat {
            self.scroll = usize::MAX;
        } else {
            self.buddy.remark(t!("buddy.replied").into(), Instant::now());
        }
    }

    /// Only a click gets here: the model has no way to send anything.
    fn send_to_coordinator(&mut self) {
        let conversation = self.buddy.conversation;
        (self.buddy.handing, self.buddy.handed) = (Some(conversation), None);
        self.scroll = usize::MAX;
        let chat = transcript(&self.buddy.history);
        self.background(
            move || hand_over(list(&herdr::agents()?["agents"]), &data::dir().join("handoff").join("chat"), &chat),
            move |ui, result| {
                if ui.buddy.handing != Some(conversation) {
                    return;
                }
                ui.buddy.handing = None;
                ui.buddy.handed = Some(result.unwrap_or_else(|why| (why, BAD)));
                if ui.buddy.chat {
                    ui.scroll = usize::MAX;
                }
            },
        );
    }

    fn clear_chat(&mut self) {
        let buddy = &mut self.buddy;
        buddy.history.clear();
        (buddy.pending, buddy.failed) = (None, None);
        (buddy.handing, buddy.handed) = (None, None);
        buddy.conversation += 1;
    }

    /// The newest turn is at the bottom, next to the buttons.
    pub(super) fn buddy_lines(&self, width: usize) -> Vec<Line> {
        let buddy = &self.buddy;
        let mut out = Vec::new();
        if buddy.history.is_empty() {
            out.extend(wrapped(t!("buddy.help"), width, DIM));
            out.push(gap());
        }
        for turn in &buddy.history {
            let (who, style) = turn.who.map_or((t!("note.you"), DIM), |mode| (MODES[mode].1, ACCENT));
            out.push(line(who, style));
            out.extend(wrapped(&turn.text, width, "0"));
            out.push(gap());
        }
        if buddy.pending.is_some() {
            out.extend([line(t!("buddy.thinking"), WARN), gap()]);
        }
        // In the column its bubble shows this; the window has none yet.
        if let Some((said, _)) = buddy.said.as_ref().filter(|_| buddy.window) {
            out.extend(wrapped(said, width, ACCENT));
            out.push(gap());
        }
        if let Some(why) = &buddy.failed {
            out.extend(wrapped(why, width, BAD));
            out.push(button(t!("buddy.retry"), WARN, Ui::ask_buddy));
            out.push(gap());
        }
        if buddy.handing.is_some() {
            out.extend([line(t!("resume.sending"), WARN), gap()]);
        } else if let Some((said, style)) = &buddy.handed {
            out.extend(wrapped(said, width, style));
            out.push(gap());
        }
        if self.input.is_none() {
            out.push(button(t!("buddy.chat"), ACCENT, |ui| ui.type_chat("")));
        }
        for (i, (value, name)) in MODES.iter().enumerate() {
            let (mark, style) = if buddy.mode == i { ("●", GOOD) } else { ("○", DIM) };
            out.push(button(format!("{mark} {name}"), style, move |ui| {
                if let Err(error) = data::save(json!({ "buddyMode": value })) {
                    ui.say(error, BAD);
                }
                ui.scroll = usize::MAX;
            }));
        }
        if buddy.pending.is_none() && buddy.handing.is_none() && buddy.history.iter().any(|turn| turn.who.is_some()) {
            out.push(button(t!("buddy.send"), ACCENT, Ui::send_to_coordinator));
        }
        if !buddy.history.is_empty() {
            out.push(button(t!("buddy.clear"), DIM, Ui::clear_chat));
        }
        out.push(button(t!("common.close"), DIM, Ui::toggle_chat));
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_window_buddys_rows_stay_blank_without_hiding_menu_items() {
        let mut ui = super::Ui::new(std::sync::mpsc::channel().0, std::sync::mpsc::channel().0);
        let items = super::super::ITEMS.len();
        // Exactly tall enough for every item above his rows.
        ui.size = (18, items + super::DEN + 1);
        (ui.buddy.den, ui.step) = (true, 1);
        assert_eq!((ui.den(), ui.menu_shown()), (super::DEN, items));
        // One row less: the menu keeps the room.
        ui.size.1 -= 1;
        assert_eq!((ui.den(), ui.menu_shown()), (0, items));
        // Turned off, he has none.
        (ui.size.1, ui.buddy.den) = (60, false);
        assert_eq!(ui.den(), 0);
    }

    #[test]
    fn the_version_takes_the_last_row_only_when_menu_and_buddy_leave_it() {
        let mut ui = super::Ui::new(std::sync::mpsc::channel().0, std::sync::mpsc::channel().0);
        let used = super::super::ITEMS.len() + 1;
        let shown = |ui: &mut super::Ui, height| {
            ui.size.1 = height;
            ui.version_row(used).is_some_and(|row| row.contains(concat!("v", env!("CARGO_PKG_VERSION"))))
        };
        (ui.size.0, ui.buddy.on) = (18, false);
        assert!(!shown(&mut ui, used) && shown(&mut ui, used + 1));
        // The column's buddy keeps a row of its own under the menu.
        ui.buddy.on = true;
        assert!(!shown(&mut ui, used + 1) && shown(&mut ui, used + 2));
        // The window buddy's rows stay blank above it.
        (ui.buddy.window, ui.buddy.den) = (true, true);
        assert!(!shown(&mut ui, used + super::DEN) && shown(&mut ui, used + super::DEN + 1));
        // Never cut: not beside the icons, nor in a pane narrower than it.
        ui.rail = super::super::ICONS;
        assert!(!shown(&mut ui, 60));
        (ui.rail, ui.size.0) = (super::super::FOLDED, 5);
        assert!(!shown(&mut ui, 60));
    }
    use super::*;

    #[test]
    fn floats_only_where_the_menu_is_not() {
        let said = "yakin, deadline? kalau datanya kosong gimana? terus kalau servernya mati juga?";
        for height in 1..60 {
            let step = if height > 22 { 2 } else { 1 };
            let used = 1 + ((height - 1) / step).min(11) * step;
            for (art, said) in ART.iter().flat_map(|art| [(art, None), (art, Some(said))]) {
                for frame in 0..8 {
                    let rows = float(height, used, art, "🐟 Sméagol", said, frame, WIDTH);
                    assert!(!rows.is_empty(), "{height}");
                    for (y, row) in rows {
                        assert!((1..=height).contains(&y) && (y > used || y == 1), "{height}: row {y}");
                        assert_eq!(cells(&row), WIDTH, "{height}: {row:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn shows_all_of_the_drawing_or_the_head_or_none() {
        let drawn = |height| float(height, 23, &ART[0], "Sméagol", None, 0, WIDTH).iter().filter(|(_, row)| row.contains(['▀', '▄'])).count();
        assert_eq!(ART[0].len(), 7);
        assert_ne!(ART[0], ART[1]);
        assert_eq!((drawn(31), drawn(30), drawn(28), drawn(27), drawn(25)), (7, HEAD, HEAD, 0, 0));
    }

    #[test]
    fn every_built_in_line_fits_the_bubble_whole() {
        let keys = IDLE.iter().flatten().chain(&LATE).chain(&BLOCKED).chain(&DONE);
        for key in keys {
            for text in crate::text::TEXT[*key].1 {
                let lines = wrap(&fill(text, &[("name", &"Galadriel")]), WIDTH - 1);
                assert!(lines.len() <= BUBBLE, "{text}: {lines:?}");
            }
        }
    }

    #[test]
    fn only_a_click_on_or_beside_it_counts() {
        let mut buddy = Buddy { on: true, ..Buddy::default() };
        buddy.place(40, 23, WIDTH);
        assert!(buddy.hit(40) && buddy.hit(39));
        assert!(!buddy.hit(30) && !buddy.hit(23));
        // No free row: the blank top one is it, and the menu under it stays the menu's.
        buddy.place(12, 12, WIDTH);
        assert!(buddy.hit(1) && !buddy.hit(2));
    }

    #[test]
    fn remarks_on_a_change_and_never_on_what_was_already_so() {
        let agent = |status: &str| [json!({ "pane_id": "p1", "display_agent": "Sam", "agent_status": status })];
        let before = |status: &str| HashMap::from([("p1".to_string(), status.to_string())]);
        assert_eq!(news(&before("working"), &agent("blocked")), Some((true, "Sam".into())));
        assert_eq!(news(&before("working"), &agent("done")), Some((false, "Sam".into())));
        assert_eq!(news(&before("blocked"), &agent("blocked")), None);
        assert_eq!(news(&HashMap::new(), &agent("done")), None);
    }

    #[test]
    fn offers_the_coordinator_only_a_chat_with_a_reply_and_nothing_pending() {
        let mut ui = Ui::new(channel().0, channel().0);
        let offered = |ui: &Ui| ui.buddy_lines(40).iter().any(|line| line.text == format!("[ {} ]", t!("buddy.send")));
        assert!(!offered(&ui));
        ui.buddy.history.push(Turn { who: None, text: "ide".into() });
        assert!(!offered(&ui), "no reply yet");
        ui.buddy.history.push(Turn { who: Some(0), text: "yesss".into() });
        assert!(offered(&ui));
        ui.buddy.pending = Some(0);
        assert!(!offered(&ui), "a call is pending");
        (ui.buddy.pending, ui.buddy.handing) = (None, Some(0));
        assert!(!offered(&ui), "already on its way");
    }

    #[test]
    fn sends_nothing_without_a_free_coordinator() {
        let folder = std::env::temp_dir().join(format!("hme-hand-over-{}", std::process::id()));
        let agent = |name: &str, status: &str| [json!({ "pane_id": "p1", "name": name, "agent_status": status })];
        assert_eq!(hand_over(&agent("aragorn", "idle"), &folder, "chat"), Ok((t!("buddy.send.none").into(), WARN)));
        for (status, why) in [("working", t!("resume.running")), ("blocked", t!("resume.waiting")), ("unknown", t!("resume.waiting"))] {
            assert_eq!(hand_over(&agent("gandalf", status), &folder, "chat"), Ok((t!("buddy.send.held", why = why), WARN)));
        }
        assert!(!folder.exists(), "no file for a chat that was not sent");
    }

    #[test]
    fn an_answer_to_a_cleared_chat_is_dropped() {
        let mut ui = Ui::new(channel().0, channel().0);
        ui.buddy.pending = Some(0);
        ui.clear_chat();
        ui.answered(0, 0, Ok("lama".into()));
        assert!(ui.buddy.history.is_empty());
    }
}
