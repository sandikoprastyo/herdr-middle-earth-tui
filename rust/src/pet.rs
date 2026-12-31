//! `hme-tui pet`: the buddy as a small window of its own, standing on the bottom edge of the
//! terminal that shows Herdr. It never takes the keyboard: clicks and drags reach it without
//! activating it, its see-through pixels let clicks past, and it hides unless that terminal is in
//! front. It quits with Herdr, or once the setting is off.
use crate::sprite::sprite;
use crate::voice::{self, Cue};
use crate::{data, herdr, proc};
use serde_json::json;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

type Handle = *mut c_void;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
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
    fn GetWindowRect(window: Handle, rect: *mut Rect) -> i32;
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
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> Handle;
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
/// Cells of the drawing on each side.
const ART: usize = 14;
/// Pixels the cursor travels before a press counts as a drag rather than a click.
const SLACK: i32 = 4;
/// Downward pull of a dropped buddy, in pixels per second per second.
const GRAVITY: f64 = 2600.0;
const HOP: f64 = -420.0;
const BUSY: u32 = 15;
const CALM: u32 = 150;

/// Thousandths of the terminal's width the menu column takes on the right.
static RESERVED: AtomicU32 = AtomicU32::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);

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

/// The terminal in front, when it is the one showing Herdr: its visible frame and its DPI.
/// Herdr titles its terminal "{computer}: {workspace}".
fn terminal(host: &str, frame_of: Option<FrameOf>) -> Option<(Rect, u32)> {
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
        let mut frame = Rect::default();
        // The window rectangle takes in an invisible border; the compositor knows the drawn one.
        let drawn = frame_of.is_some_and(|ask| ask(window, 9, &mut frame, size_of::<Rect>() as u32) == 0);
        if !drawn && GetWindowRect(window, &mut frame) == 0 {
            return None;
        }
        Some((frame, GetDpiForWindow(window).max(96)))
    }
}

type FrameOf = unsafe extern "system" fn(Handle, u32, *mut Rect, u32) -> i32;

fn frame_query() -> Option<FrameOf> {
    unsafe {
        let library = LoadLibraryW(wide("dwmapi.dll").as_ptr());
        let found = GetProcAddress(library, c"DwmGetWindowAttribute".as_ptr().cast());
        (!found.is_null()).then(|| std::mem::transmute::<Handle, FrameOf>(found))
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

/// Thousandths of the tab's width its menu takes; 0 without one.
fn menu_share() -> u32 {
    let Some(menu) = focused_menu() else { return 0 };
    let Ok(layout) = herdr::layout_of(Some(&menu)) else { return 0 };
    let width = |v: &serde_json::Value| v["width"].as_f64().unwrap_or(0.0);
    let area = width(&layout["area"]);
    let pane = herdr::list(&layout["panes"]).iter().find(|p| herdr::text(&p["pane_id"]) == menu);
    match pane {
        Some(pane) if area > 0.0 => (width(&pane["rect"]) / area * 1000.0).min(1000.0) as u32,
        _ => 0,
    }
}

/// Where a click asks the menu to open the chat; it holds the pane that should.
pub fn chat_request() -> std::path::PathBuf {
    data::dir().join("pet-chat")
}

fn place_file() -> std::path::PathBuf {
    data::dir().join("pet.json")
}

/// The left edges the buddy can stand at: the terminal, less the menu column.
fn span(frame: &Rect, reserved: u32, width: i32) -> (i32, i32) {
    let menu = (i64::from(frame.right - frame.left) * i64::from(reserved) / 1000) as i32;
    let left = frame.left + 8;
    (left, (frame.right - menu - 8 - width).max(left))
}

/// The drawing, each cell `scale` pixels wide, as premultiplied BGRA rows.
fn picture(mode: usize, scale: usize, out: &mut [u32]) {
    let art = sprite(["gollum", "gollum-mean"][mode]);
    let side = ART * scale;
    for (y, row) in out.chunks_mut(side).enumerate() {
        for (x, pixel) in row.iter_mut().enumerate() {
            let color = art.get(y / scale).and_then(|row| row.get(x / scale)).and_then(Option::as_ref);
            *pixel = color.map_or(0, |color| {
                color.split(';').fold(0xff, |all, part| all << 8 | u32::from(part.parse::<u8>().unwrap_or(0)))
            });
        }
    }
}

/// What the buddy is doing. Walking and reacting will be more of these.
enum Act {
    Rest,
    /// The button is down: where the cursor and the window were, and whether it moved yet.
    Held { cursor: Point, window: Point, dragged: bool },
    /// Off the floor after a drop or a click: height above it, downward speed, and whether it
    /// was dropped, which it complains about on landing.
    Falling { height: f64, speed: f64, dropped: bool },
}

struct Pet {
    window: Handle,
    dc: Handle,
    bitmap: Handle,
    /// Pixels per cell and mode the bitmap was drawn for.
    drawn: (usize, usize),
    mode: usize,
    /// Where it stands, 0 the far left and 1 the far right.
    place: f64,
    at: Point,
    frame: Rect,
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

    fn side(&self) -> i32 {
        (ART * self.drawn.0) as i32
    }

    fn floor(&self) -> i32 {
        self.frame.bottom - self.side() - 4
    }

    fn home(&self) -> i32 {
        let (left, right) = span(&self.frame, RESERVED.load(Ordering::Relaxed), self.side());
        left + (f64::from(right - left) * self.place).round() as i32
    }

    fn redraw(&mut self, scale: usize) {
        if self.drawn == (scale, self.mode) {
            return;
        }
        let side = (ART * scale) as i32;
        // A negative height makes the first row the top one.
        let info = BitmapInfo { size: 40, width: side, height: -side, planes: 1, bits: 32, rest: [0; 6] };
        let mut bits = null_mut();
        unsafe {
            let bitmap = CreateDIBSection(self.dc, &info, 0, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                return;
            }
            picture(self.mode, scale, std::slice::from_raw_parts_mut(bits, (side * side) as usize));
            SelectObject(self.dc, bitmap);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            self.bitmap = bitmap;
            self.drawn = (scale, self.mode);
            let size = Point { x: side, y: side };
            // Source-over with the pixels' own alpha.
            UpdateLayeredWindow(self.window, null_mut(), null(), &size, self.dc, &Point::default(), 0, &[0, 0, 255, 1], 2);
        }
    }

    fn move_to(&mut self, x: i32, y: i32) {
        if (x, y) != (self.at.x, self.at.y) {
            self.at = Point { x, y };
            // No resize, no z-order change, no activation.
            unsafe { SetWindowPos(self.window, 0, x, y, 0, 0, 0x0001 | 0x0004 | 0x0010) };
        }
    }

    fn show(&mut self, visible: bool) {
        if visible == self.visible {
            return;
        }
        self.visible = visible;
        SHOWN.store(visible, Ordering::Relaxed);
        unsafe {
            // SW_SHOWNOACTIVATE or SW_HIDE; shown, it goes back on top, still without the focus.
            ShowWindow(self.window, if visible { 4 } else { 0 });
            if visible {
                SetWindowPos(self.window, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
            }
        }
    }

    /// Follows the terminal and moves what is in the air.
    fn tick(&mut self, terminal: Option<(Rect, u32)>) {
        let passed = self.last.elapsed().as_secs_f64().min(0.05);
        self.last = Instant::now();
        let Some((frame, dpi)) = terminal else {
            if matches!(self.act, Act::Held { .. }) {
                unsafe { ReleaseCapture() };
            }
            self.act = Act::Rest;
            return self.show(false);
        };
        self.frame = frame;
        self.redraw(((dpi as usize * 5 + 48) / 96).max(2));
        match self.act {
            Act::Rest => {
                self.move_to(self.home(), self.floor());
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
            Act::Falling { ref mut height, ref mut speed, dropped } => {
                *speed += GRAVITY * passed;
                *height -= *speed * passed;
                let height = *height;
                if height <= 0.0 {
                    self.act = Act::Rest;
                    if dropped {
                        self.say(Cue::Land);
                    }
                }
                self.move_to(self.home(), self.floor() - height.max(0.0) as i32);
            }
        }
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
            self.say(Cue::Grab);
        }
    }

    /// Remembers the column it was let go over and lets it fall.
    fn drop_here(&mut self) {
        let (left, right) = span(&self.frame, RESERVED.load(Ordering::Relaxed), self.side());
        if right > left {
            self.place = (f64::from(self.at.x - left) / f64::from(right - left)).clamp(0.0, 1.0);
            let _ = data::write_atomic(&place_file(), json!({ "at": self.place }).to_string());
        }
        self.act = Act::Falling { height: f64::from((self.floor() - self.at.y).max(0)), speed: 0.0, dropped: true };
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
        self.act = Act::Falling { height: 0.0, speed: HOP, dropped: false };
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

/// Settings the pet follows: whether it should be there at all, and who it is.
fn wanted() -> Option<usize> {
    let config = data::config();
    (config.buddy && config.buddy_window).then(|| usize::from(config.buddy_mode == "gollum"))
}

pub fn run() -> Result<(), String> {
    let data_dir = data::dir();
    let Some(mode) = wanted() else { return Err(t!("pet.off").into()) };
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
    let mut pet = Pet {
        window,
        dc: unsafe { CreateCompatibleDC(null_mut()) },
        bitmap: null_mut(),
        drawn: (0, 0),
        mode,
        place: data::read_json(&place_file()).and_then(|v| v["at"].as_f64()).map_or(1.0, |at| at.clamp(0.0, 1.0)),
        at: Point::default(),
        frame: Rect::default(),
        act: Act::Rest,
        visible: false,
        last: Instant::now(),
        mutter: next_mutter(),
    };
    voice::prepare();
    std::thread::spawn(|| {
        loop {
            if SHOWN.load(Ordering::Relaxed) {
                RESERVED.store(menu_share(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_secs(2));
            } else {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    });
    let host = format!("{}: ", std::env::var("COMPUTERNAME").unwrap_or_default()).to_lowercase();
    let frame_of = frame_query();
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
                    let Some(mode) = wanted() else { break };
                    pet.mode = mode;
                }
                if server.elapsed() >= Duration::from_secs(10) {
                    server = Instant::now();
                    if !herdr_runs() {
                        break;
                    }
                }
                pet.tick(terminal(&host, frame_of));
            }
            _ => unsafe {
                DispatchMessageW(&msg);
            },
        }
        let next = if matches!(pet.act, Act::Falling { .. }) { BUSY } else { CALM };
        if next != period {
            period = next;
            pet.last = Instant::now();
            unsafe { SetTimer(window, 1, period, null_mut()) };
        }
    }
    unsafe { DestroyWindow(window) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_in_the_terminal_and_clear_of_the_menu() {
        let frame = Rect { left: 100, top: 0, right: 1100, bottom: 700 };
        assert_eq!(span(&frame, 0, 84), (108, 1008));
        assert_eq!(span(&frame, 100, 84), (108, 908));
        // A menu wider than what is left pins it to the left edge.
        assert_eq!(span(&frame, 990, 84), (108, 108));
    }

    #[test]
    fn the_picture_is_opaque_where_drawn_and_clear_elsewhere() {
        for mode in 0..2 {
            let mut pixels = vec![1; ART * ART * 4];
            picture(mode, 2, &mut pixels);
            assert!(pixels.iter().all(|p| *p == 0 || p >> 24 == 0xff), "{mode}");
            assert!(pixels.contains(&0) && pixels.iter().any(|p| *p != 0), "{mode}");
        }
    }
}
