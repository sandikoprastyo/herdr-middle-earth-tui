//! `hme-tui pet`: the buddy as a small window of its own, moving about the blank parts of the
//! terminal that shows Herdr, so it covers no text. It never takes the keyboard: clicks and drags
//! reach it without activating it, its see-through pixels let clicks past, and it hides unless
//! that terminal is in front, or when there is no blank room. It quits with Herdr, or once the
//! setting is off.
use crate::petart::{self, Anim};
use crate::petfloor::{self, Ledge};
use crate::petmove::{Doing, Mind};
use crate::screen::{self, Reading};
use crate::voice::{self, Cue};
use crate::{data, herdr, proc};
use serde_json::json;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

type Handle = *mut c_void;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: Point,
}

#[repr(C)]
struct Class {
    style: u32,
    proc: unsafe extern "system" fn(Handle, u32, usize, isize) -> isize,
    class_extra: i32,
    window_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}

#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}

#[repr(C)]
struct Process {
    size: u32,
    usage: u32,
    id: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}

#[link(name = "user32")]
unsafe extern "system" {
    fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    fn RegisterClassW(class: *const Class) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, title: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, instance: Handle, param: Handle) -> Handle;
    fn DefWindowProcW(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(window: Handle) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
    fn PostMessageW(window: Handle, message: u32, wparam: usize, lparam: isize) -> i32;
    fn GetMessageW(msg: *mut Msg, window: Handle, first: u32, last: u32) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn SetTimer(window: Handle, id: usize, millis: u32, proc: Handle) -> usize;
    fn LoadCursorW(instance: Handle, name: usize) -> Handle;
    fn GetForegroundWindow() -> Handle;
    fn GetClassNameW(window: Handle, out: *mut u16, len: i32) -> i32;
    fn GetWindowTextW(window: Handle, out: *mut u16, len: i32) -> i32;
    fn GetDpiForWindow(window: Handle) -> u32;
    fn IsIconic(window: Handle) -> i32;
    fn ShowWindow(window: Handle, how: i32) -> i32;
    fn SetWindowPos(window: Handle, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn UpdateLayeredWindow(window: Handle, screen: Handle, at: *const Point, size: *const Point, source: Handle, from: *const Point, key: u32, blend: *const [u8; 4], flags: u32) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetCapture(window: Handle) -> Handle;
    fn GetCapture() -> Handle;
    fn ReleaseCapture() -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateDIBSection(dc: Handle, info: *const BitmapInfo, usage: u32, bits: *mut *mut u32, section: Handle, offset: u32) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(security: Handle, owner: i32, name: *const u16) -> Handle;
    fn GetLastError() -> u32;
    fn CloseHandle(handle: Handle) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut Process) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut Process) -> i32;
}

const CLASS: &str = "middle-earth-pet";
const WM_CLOSE: u32 = 0x0010;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
/// Pixels the cursor travels before a press counts as a drag rather than a click.
const SLACK: i32 = 4;
/// Downward pull of a dropped buddy, in pixels per second per second.
const GRAVITY: f64 = 2600.0;
const HOP: f64 = -420.0;
/// Timer periods in milliseconds: in the air, walking, in place, hidden.
const BUSY: u32 = 15;
const WALKING: u32 = 30;
const POSING: u32 = 80;
const CALM: u32 = 150;
/// Picture heights in pixels at 96 DPI: the usual one, and the one for tight spots.
const SIZES: [usize; 2] = [90, 64];
/// A reading older than this says nothing about the screen any more.
const STALE: Duration = Duration::from_millis(1500);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn from_wide(text: &[u16]) -> String {
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// The pet of this data folder; its window is titled with the folder, so another setup's is left alone.
fn find(data: &Path) -> Handle {
    unsafe { FindWindowW(wide(CLASS).as_ptr(), wide(&data.to_string_lossy()).as_ptr()) }
}

/// Starts the pet unless it is up.
pub fn ensure() -> Result<(), String> {
    if !find(&data::dir()).is_null() {
        return Ok(());
    }
    proc::detach_self(&["pet"]).map_err(|e| format!("pet: {e}"))
}

/// Closes the pet, which would otherwise keep the program's file in use.
pub fn stop(data: &Path) {
    let window = find(data);
    if window.is_null() {
        return;
    }
    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(100));
        if find(data).is_null() {
            return;
        }
    }
}

/// When the buddy next mutters to itself: minutes away, so it does not chatter.
fn next_mutter() -> Instant {
    Instant::now() + Duration::from_secs(240 + voice::random() % 300)
}

fn herdr_runs() -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(2, 0);
        if snapshot as isize == -1 {
            return true;
        }
        let mut entry: Process = std::mem::zeroed();
        entry.size = size_of::<Process>() as u32;
        let mut found = false;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 && !found {
            found = from_wide(&entry.exe).eq_ignore_ascii_case("herdr.exe");
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

/// The terminal in front, when it is the one showing Herdr: its window and DPI.
/// Herdr titles its terminal "{computer}: {workspace}".
fn terminal(host: &str) -> Option<(isize, u32)> {
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null() || IsIconic(window) != 0 {
            return None;
        }
        let mut name = [0u16; 256];
        GetClassNameW(window, name.as_mut_ptr(), name.len() as i32);
        if from_wide(&name) != "CASCADIA_HOSTING_WINDOW_CLASS" {
            return None;
        }
        GetWindowTextW(window, name.as_mut_ptr(), name.len() as i32);
        if !from_wide(&name).to_lowercase().starts_with(host) {
            return None;
        }
        Some((window as isize, GetDpiForWindow(window).max(96)))
    }
}

/// The focused tab's menu pane, if it has one.
fn focused_menu() -> Option<String> {
    let reply = herdr::call("pane.list", json!({}), &["pane", "list"]).ok()?;
    let panes = herdr::list(&reply["panes"]);
    let tab = &panes.iter().find(|p| p["focused"].as_bool() == Some(true))?["tab_id"];
    let menu = panes.iter().find(|p| &p["tab_id"] == tab && herdr::text(&p["label"]) == herdr::LABEL)?;
    Some(herdr::text(&menu["pane_id"]).into())
}

/// Where a click asks the menu to open the chat; it holds the pane that should.
pub fn chat_request() -> std::path::PathBuf {
    data::dir().join("pet-chat")
}

fn place_file() -> std::path::PathBuf {
    data::dir().join("pet.json")
}

/// A drawing copied into premultiplied BGRA rows, mirrored to face left.
fn blit(art: &[u32], width: usize, mirrored: bool, out: &mut [u32]) {
    for (from, to) in art.chunks(width).zip(out.chunks_mut(width)) {
        to.copy_from_slice(from);
        if mirrored {
            to.reverse();
        }
    }
}

/// Writes every frame of both buddies as PAM images, for looking at the art outside the terminal.
pub fn frames(dir: &str, height: usize) -> Result<(), String> {
    let dir = Path::new(dir);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let width = petart::width_for(height);
    for (mode, name) in ["smeagol", "gollum"].into_iter().enumerate() {
        for anim in Anim::ALL {
            for frame in 0..anim.frames() {
                let started = Instant::now();
                let art = petart::render(mode, anim, frame, height);
                let took = started.elapsed().as_millis();
                let mut file = format!("P7\nWIDTH {width}\nHEIGHT {height}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
                for pixel in &art {
                    // PAM wants straight alpha.
                    let [b, g, r, a] = pixel.to_le_bytes();
                    let straight = |c: u8| (u32::from(c) * 255 / u32::from(a.max(1))).min(255) as u8;
                    file.extend([straight(r), straight(g), straight(b), a]);
                }
                let name = format!("{name}-{}-{frame}", format!("{anim:?}").to_lowercase());
                println!("{name} {took} ms");
                std::fs::write(dir.join(format!("{name}.pam")), file).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}

/// What the buddy is doing: on the floor his mind decides, otherwise the mouse or gravity.
enum Act {
    Rest,
    /// The button is down: where the cursor and the window were, and whether it moved yet.
    Held { cursor: Point, window: Point, dragged: bool },
    /// Off the floor after a drop or a click: where his bottom edge is, downward speed, where it
    /// comes down, and whether it was dropped, which it complains about on landing.
    Falling { y: f64, speed: f64, floor: i32, dropped: bool },
}

/// The spots on the screen for one picture height, from one reading.
struct Room {
    reading: Arc<Reading>,
    height: usize,
    ledges: Vec<Ledge>,
}

struct Pet {
    window: Handle,
    dc: Handle,
    bitmap: Handle,
    /// The bitmap's pixels, and the picture height it was made for.
    bits: *mut u32,
    height: usize,
    /// Mode, pose, frame, height and mirroring now on screen.
    drawn: Option<(usize, Anim, usize, usize, bool)>,
    /// Frames drawn so far, by mode, pose, frame and height.
    art: HashMap<(usize, Anim, usize, usize), Vec<u32>>,
    mind: Mind,
    walk: bool,
    /// Seconds since he left the floor, which paces the kicking.
    airborne: f64,
    mode: usize,
    /// Where he stands: the left edge of his window and its bottom, in screen pixels.
    x: f64,
    floor: i32,
    at: Point,
    room: Option<Room>,
    /// Readings in a row with room for the usual size while he is small.
    spacious: u32,
    act: Act,
    visible: bool,
    last: Instant,
    mutter: Instant,
}

impl Pet {
    fn say(&self, cue: Cue) {
        if data::config().buddy_sound {
            voice::play(self.mode, cue);
        }
    }

    fn width(&self) -> i32 {
        petart::width_for(self.height) as i32
    }

    /// Makes the bitmap for a new picture height.
    fn resize(&mut self, height: usize) {
        if self.height == height {
            return;
        }
        let width = petart::width_for(height);
        // A negative height makes the first row the top one.
        let info = BitmapInfo { size: 40, width: width as i32, height: -(height as i32), planes: 1, bits: 32, rest: [0; 6] };
        let mut bits = null_mut();
        unsafe {
            let bitmap = CreateDIBSection(self.dc, &info, 0, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                return;
            }
            SelectObject(self.dc, bitmap);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            (self.bitmap, self.bits, self.height, self.drawn) = (bitmap, bits, height, None);
        }
    }

    /// Puts the current pose on screen, if it is not there already.
    fn paint(&mut self) {
        let (anim, frame) = match self.act {
            Act::Rest => self.mind.frame(),
            Act::Held { dragged: false, .. } => self.mind.frame(),
            Act::Held { .. } | Act::Falling { dropped: true, .. } => (Anim::Held, (self.airborne / 0.12) as usize % Anim::Held.frames()),
            Act::Falling { .. } => (Anim::Startle, (self.airborne / 0.12) as usize % Anim::Startle.frames()),
        };
        let (mode, height, left) = (self.mode, self.height, self.mind.facing_left);
        let pose = (mode, anim, frame, height, left);
        if self.drawn == Some(pose) || self.bits.is_null() {
            return;
        }
        let art = self.art.entry((mode, anim, frame, height)).or_insert_with(|| petart::render(mode, anim, frame, height));
        let width = petart::width_for(height);
        let size = Point { x: width as i32, y: height as i32 };
        unsafe {
            blit(art, width, left, std::slice::from_raw_parts_mut(self.bits, width * height));
            // Source-over with the pixels' own alpha.
            UpdateLayeredWindow(self.window, null_mut(), null(), &size, self.dc, &Point::default(), 0, &[0, 0, 255, 1], 2);
        }
        self.drawn = Some(pose);
    }

    /// How soon the next tick is due.
    fn period(&self) -> u32 {
        match self.act {
            _ if !self.visible => CALM,
            Act::Falling { .. } => BUSY,
            Act::Held { .. } => POSING,
            Act::Rest if self.mind.walking() => WALKING,
            Act::Rest => POSING,
        }
    }

    fn move_to(&mut self, x: i32, y: i32) {
        if (x, y) != (self.at.x, self.at.y) {
            self.at = Point { x, y };
            // No resize, no z-order change, no activation.
            unsafe { SetWindowPos(self.window, 0, x, y, 0, 0, 0x0001 | 0x0004 | 0x0010) };
        }
    }

    /// Puts the window where he stands.
    fn follow(&mut self) {
        self.move_to(self.x.round() as i32, self.floor - self.height as i32);
    }

    fn show(&mut self, visible: bool) {
        if visible == self.visible {
            return;
        }
        self.visible = visible;
        unsafe {
            // SW_SHOWNOACTIVATE or SW_HIDE; shown, it goes back on top, still without the focus.
            ShowWindow(self.window, if visible { 4 } else { 0 });
            if visible {
                SetWindowPos(self.window, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            }
        }
    }

    /// Takes a new reading of the screen: the usual size if there is room for it, else the small
    /// one. False when there is room for neither.
    fn survey(&mut self, reading: Arc<Reading>, dpi: u32) -> bool {
        if self.room.as_ref().is_some_and(|room| room.reading.number == reading.number) {
            return !self.room.as_ref().is_some_and(|room| room.ledges.is_empty());
        }
        let [usual, small] = SIZES.map(|size| size * dpi as usize / 96);
        let ledges = |height: usize| reading.screen.ledges(petart::width_for(height) as i32, height as i32);
        let fits = ledges(usual);
        // Shrinking is at once; growing back waits, so he does not pulse as text scrolls.
        self.spacious = if fits.is_empty() { 0 } else { self.spacious + 1 };
        let (height, ledges) = if !fits.is_empty() && (self.height != small || !self.visible || self.spacious >= 4) {
            (usual, fits)
        } else {
            (small, ledges(small))
        };
        let room = !ledges.is_empty();
        if room {
            self.resize(height);
        }
        self.room = Some(Room { reading, height, ledges });
        room
    }

    /// Keeps him on blank cells: stays where he is while that is clear, else moves.
    fn stand(&mut self) {
        let Some(room) = &self.room else { return };
        let (x, width) = (self.x.round() as i32, petart::width_for(room.height) as i32);
        let Some((ledge, to)) = petfloor::settle(&room.reading.screen, &room.ledges, x, self.floor, width) else { return };
        // A step is nothing; a move across the screen is a landing.
        let jumped = (to - x).abs() > width / 4 || (ledge.floor - self.floor).abs() > self.height as i32 / 4;
        if to != x {
            self.x = f64::from(to);
        }
        self.floor = ledge.floor;
        if jumped && self.visible {
            self.mind.start(Doing::Land, 0.5);
        }
    }

    /// The ledge under him, as last read.
    fn ledge(&self) -> Option<Ledge> {
        let x = self.x.round() as i32;
        self.room.as_ref()?.ledges.iter().copied().find(|l| l.floor == self.floor && (l.left - 1..=l.right + 1).contains(&x))
    }

    /// Lives a moment on the floor, walking along it and turning back at either end.
    fn roam(&mut self, passed: f64) {
        let Some(ledge) = self.ledge() else { return };
        // Hemmed in, he squats rather than treading one spot.
        let room_to_walk = ledge.right - ledge.left >= self.width() / 4;
        let moved = self.mind.advance(passed, self.mode == 1, self.walk && room_to_walk, voice::random);
        if moved != 0.0 {
            let x = self.x + moved * petart::unit(self.height);
            let (left, right) = (f64::from(ledge.left), f64::from(ledge.right));
            if !(left..=right).contains(&x) {
                self.mind.turn();
            }
            self.x = x.clamp(left, right);
        }
    }

    /// Follows the terminal and moves what is in the air.
    fn tick(&mut self, terminal: Option<(isize, u32)>) {
        let passed = self.last.elapsed().as_secs_f64().min(0.2);
        self.last = Instant::now();
        screen::watch(terminal.map_or(0, |(window, _)| window));
        let seen = terminal.and_then(|(window, dpi)| {
            let reading = screen::latest()?;
            (reading.window == window && reading.at.elapsed() < STALE).then_some((reading, dpi))
        });
        // Held, he goes where the hand takes him; otherwise only where nothing is written.
        let clear = match seen {
            Some((reading, dpi)) => self.survey(reading, dpi) || matches!(self.act, Act::Held { .. }),
            None => false,
        };
        if !clear {
            if matches!(self.act, Act::Held { .. }) {
                unsafe { ReleaseCapture() };
            }
            self.act = Act::Rest;
            return self.show(false);
        }
        self.airborne += passed;
        match self.act {
            Act::Rest => {
                self.stand();
                // Coming back into view he does not leap ahead.
                if self.visible {
                    self.roam(passed);
                }
                self.follow();
                if Instant::now() >= self.mutter {
                    self.mutter = next_mutter();
                    self.say(Cue::Idle);
                }
            }
            Act::Held { .. } => {
                // Another window took the mouse: put it down where it is.
                if unsafe { GetCapture() } != self.window {
                    self.drop_here();
                }
            }
            Act::Falling { ref mut y, ref mut speed, floor, dropped } => {
                // A long gap between ticks must not throw him through the floor in one step.
                let passed = passed.min(0.05);
                *speed += GRAVITY * passed;
                *y += *speed * passed;
                let y = *y;
                if *speed > 0.0 && y >= f64::from(floor) {
                    self.act = Act::Rest;
                    self.floor = floor;
                    if dropped {
                        self.say(Cue::Land);
                        self.mind.start(Doing::Land, 0.7);
                    } else {
                        self.mind.start(Doing::Startle, 0.5);
                    }
                    self.follow();
                } else {
                    self.move_to(self.x.round() as i32, y as i32 - self.height as i32);
                }
            }
        }
        self.paint();
        self.show(true);
    }

    fn press(&mut self) {
        let mut cursor = Point::default();
        unsafe {
            GetCursorPos(&mut cursor);
            SetCapture(self.window);
        }
        self.act = Act::Held { cursor, window: self.at, dragged: false };
    }

    fn drag(&mut self) {
        let Act::Held { cursor, window, ref mut dragged } = self.act else { return };
        let mut now = Point::default();
        unsafe { GetCursorPos(&mut now) };
        let (dx, dy) = (now.x - cursor.x, now.y - cursor.y);
        let started = !*dragged && (dx.abs() > SLACK || dy.abs() > SLACK);
        *dragged |= started;
        if *dragged {
            self.move_to(window.x + dx, window.y + dy);
        }
        if started {
            self.airborne = 0.0;
            self.say(Cue::Grab);
            self.paint();
        }
    }

    /// Lets him fall from where he was let go to the first clear floor beneath; with none there,
    /// he turns up at the nearest one.
    fn drop_here(&mut self) {
        let (x, y) = (self.at.x, self.at.y + self.height as i32);
        self.x = f64::from(x);
        match self.room.as_ref().and_then(|room| petfloor::beneath(&room.ledges, x, y)) {
            Some(ledge) => self.act = Act::Falling { y: f64::from(y), speed: 0.0, floor: ledge.floor, dropped: true },
            None => {
                (self.floor, self.act) = (y, Act::Rest);
                self.stand();
                self.say(Cue::Land);
                self.mind.start(Doing::Land, 0.7);
            }
        }
    }

    fn release(&mut self) {
        let Act::Held { dragged, .. } = self.act else { return };
        // Changed first: letting go of the mouse must not read as losing it.
        self.act = Act::Rest;
        unsafe { ReleaseCapture() };
        if dragged {
            return self.drop_here();
        }
        self.say(Cue::Click);
        self.airborne = 0.0;
        // He hops only where the air above him is blank too.
        let rise = (HOP * HOP / (2.0 * GRAVITY)).ceil() as i32;
        let x = self.x.round() as i32;
        let headroom = self.room.as_ref().is_some_and(|room| {
            let taller = room.reading.screen.ledges(self.width(), self.height as i32 + rise);
            taller.iter().any(|l| l.floor == self.floor && (l.left..=l.right).contains(&x))
        });
        if headroom {
            self.act = Act::Falling { y: f64::from(self.floor), speed: HOP, floor: self.floor, dropped: false };
        } else {
            self.mind.start(Doing::Startle, 0.5);
        }
        // Asking Herdr takes a moment; the hop does not wait for it.
        std::thread::spawn(|| {
            if let Some(menu) = focused_menu() {
                let _ = data::write_atomic(&chat_request(), menu);
            }
        });
    }
}

unsafe extern "system" fn window_proc(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize {
    // MA_NOACTIVATE: the click arrives and the keyboard stays where it was.
    if message == WM_MOUSEACTIVATE {
        return 3;
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

/// Settings the pet follows: whether it should be there at all, who it is and whether it roams.
fn wanted() -> Option<(usize, bool)> {
    let config = data::config();
    (config.buddy && config.buddy_window).then(|| (usize::from(config.buddy_mode == "gollum"), config.buddy_walk))
}

pub fn run() -> Result<(), String> {
    let data_dir = data::dir();
    let Some((mode, walk)) = wanted() else { return Err(t!("pet.off").into()) };
    if !herdr_runs() {
        return Err(t!("pet.noHerdr").into());
    }
    // One for the whole logon; the handle lives as long as the process.
    let _only = unsafe { CreateMutexW(null_mut(), 0, wide(r"Local\middle-earth-pet").as_ptr()) };
    if unsafe { GetLastError() } == 183 {
        return Err(t!("pet.running").into());
    }
    // Holding the folder it was started in would keep an uninstall from removing it.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    let _ = std::fs::create_dir_all(&data_dir);
    let (class_name, title) = (wide(CLASS), wide(&data_dir.to_string_lossy()));
    let window = unsafe {
        // Per monitor, version 2: the coordinates are real pixels everywhere.
        SetProcessDpiAwarenessContext(-4);
        let class = Class {
            style: 0,
            proc: window_proc,
            class_extra: 0,
            window_extra: 0,
            instance: null_mut(),
            icon: null_mut(),
            cursor: LoadCursorW(null_mut(), 32649),
            background: null_mut(),
            menu: null(),
            name: class_name.as_ptr(),
        };
        RegisterClassW(&class);
        // Layered, topmost, not in the taskbar, never activated; a bare popup.
        CreateWindowExW(0x0008_0000 | 0x0008 | 0x0080 | 0x0800_0000, class_name.as_ptr(), title.as_ptr(), 0x8000_0000, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null_mut())
    };
    if window.is_null() {
        return Err(format!("pet: CreateWindowExW {}", unsafe { GetLastError() }));
    }
    // Where he last stood; settled onto blank cells at the first look.
    let place = data::read_json(&place_file());
    let saved = |key: &str| place.as_ref().and_then(|v| v[key].as_i64()).and_then(|v| i32::try_from(v).ok());
    let mut pet = Pet {
        window,
        dc: unsafe { CreateCompatibleDC(null_mut()) },
        bitmap: null_mut(),
        bits: null_mut(),
        height: 0,
        drawn: None,
        art: HashMap::new(),
        mind: Mind::new(),
        walk,
        airborne: 0.0,
        mode,
        // With nothing saved: as far right and low as the screen goes.
        x: f64::from(saved("x").unwrap_or(i32::MAX / 4)),
        floor: saved("floor").unwrap_or(i32::MAX / 4),
        at: Point::default(),
        room: None,
        spacious: 0,
        act: Act::Rest,
        visible: false,
        last: Instant::now(),
        mutter: next_mutter(),
    };
    voice::prepare();
    screen::start();
    let host = format!("{}: ", std::env::var("COMPUTERNAME").unwrap_or_default()).to_lowercase();
    let (mut settings, mut server) = (Instant::now(), Instant::now());
    let mut period = CALM;
    unsafe { SetTimer(window, 1, period, null_mut()) };
    let mut msg: Msg = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        match msg.message {
            WM_CLOSE => break,
            WM_LBUTTONDOWN => pet.press(),
            WM_MOUSEMOVE => pet.drag(),
            WM_LBUTTONUP => pet.release(),
            WM_TIMER => {
                if settings.elapsed() >= Duration::from_secs(1) {
                    settings = Instant::now();
                    let Some((mode, walk)) = wanted() else { break };
                    (pet.mode, pet.walk) = (mode, walk);
                }
                if server.elapsed() >= Duration::from_secs(10) {
                    server = Instant::now();
                    if !herdr_runs() {
                        break;
                    }
                }
                pet.tick(terminal(&host));
            }
            _ => unsafe {
                DispatchMessageW(&msg);
            },
        }
        let next = pet.period();
        if next != period {
            period = next;
            unsafe { SetTimer(window, 1, period, null_mut()) };
        }
    }
    // Where he wandered to is where he starts next time.
    if pet.room.is_some() {
        let _ = data::write_atomic(&place_file(), json!({ "x": pet.x.round() as i64, "floor": pet.floor }).to_string());
    }
    unsafe { DestroyWindow(window) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_mirrored_only_when_facing_left() {
        let art = [1, 2, 3, 4, 5, 6];
        let mut out = [0; 6];
        blit(&art, 3, false, &mut out);
        assert_eq!(out, art);
        blit(&art, 3, true, &mut out);
        assert_eq!(out, [3, 2, 1, 6, 5, 4]);
    }
}
