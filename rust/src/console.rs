//! The few Windows console calls the menu needs: VT input, VT output and the size.
use std::ffi::c_void;

type Handle = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct Coord {
    x: i16,
    y: i16,
}

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i16,
    top: i16,
    right: i16,
    bottom: i16,
}

#[repr(C)]
#[derive(Default)]
struct BufferInfo {
    size: Coord,
    cursor: Coord,
    attributes: u16,
    window: Rect,
    maximum: Coord,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetStdHandle(id: u32) -> Handle;
    fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> i32;
    fn GetConsoleMode(handle: Handle, mode: *mut u32) -> i32;
    fn SetConsoleMode(handle: Handle, mode: u32) -> i32;
    fn ReadConsoleW(handle: Handle, buffer: *mut u16, len: u32, read: *mut u32, control: *const c_void) -> i32;
    fn WriteConsoleW(handle: Handle, buffer: *const u16, len: u32, written: *mut u32, reserved: *const c_void) -> i32;
    fn GetConsoleScreenBufferInfo(handle: Handle, info: *mut BufferInfo) -> i32;
}

const STDIN: u32 = -10i32 as u32;
const STDOUT: u32 = -11i32 as u32;
// Input: no line editing, echo or Ctrl+C handling; keys and mouse arrive as VT sequences.
const COOKED: u32 = 0x0001 | 0x0002 | 0x0004;
const QUICK_EDIT: u32 = 0x0040;
const EXTENDED_FLAGS: u32 = 0x0080;
const VT_INPUT: u32 = 0x0200;
// Output: VT sequences.
const VT_OUTPUT: u32 = 0x0001 | 0x0004;
const NO_AUTO_RETURN: u32 = 0x0008;

fn add_mode(id: u32, flags: u32) {
    unsafe {
        let handle = GetStdHandle(id);
        let mut mode = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleMode(handle, mode | flags);
        }
    }
}

/// Lets the output take VT sequences, colors and cursor moves, with "\n" still starting a line.
pub fn colors() {
    add_mode(STDOUT, VT_OUTPUT);
}

fn raw_input() {
    unsafe {
        let input = GetStdHandle(STDIN);
        let mut mode = 0;
        if GetConsoleMode(input, &mut mode) != 0 {
            SetConsoleMode(input, (mode & !(COOKED | QUICK_EDIT)) | EXTENDED_FLAGS | VT_INPUT);
        }
    }
}

/// For the rail, which places everything it draws itself.
pub fn raw_mode() {
    raw_input();
    add_mode(STDOUT, VT_OUTPUT | NO_AUTO_RETURN);
}

/// Runs `work` with keys arriving as they are pressed, then gives the input back as it was: what
/// runs next, an installer or a typed answer, expects whole lines.
pub fn with_raw<T>(work: impl FnOnce() -> T) -> T {
    let mut mode = 0;
    let had = unsafe { GetConsoleMode(GetStdHandle(STDIN), &mut mode) } != 0;
    raw_input();
    colors();
    let out = work();
    if had {
        unsafe { SetConsoleMode(GetStdHandle(STDIN), mode | EXTENDED_FLAGS) };
    }
    out
}

/// Stops children from inheriting our standard handles.
pub fn keep_handles_private() {
    for id in [STDIN, STDOUT, -12i32 as u32] {
        unsafe {
            SetHandleInformation(GetStdHandle(id), 1, 0);
        }
    }
}

/// Columns and rows of the visible window.
pub fn size() -> Option<(usize, usize)> {
    let mut info = BufferInfo::default();
    if unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STDOUT), &mut info) } == 0 {
        return None;
    }
    let w = info.window;
    Some(((w.right - w.left + 1).max(0) as usize, (w.bottom - w.top + 1).max(0) as usize))
}

pub fn write(text: &str) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    let mut rest = &wide[..];
    while !rest.is_empty() {
        let mut written = 0;
        let ok = unsafe { WriteConsoleW(GetStdHandle(STDOUT), rest.as_ptr(), rest.len() as u32, &mut written, std::ptr::null()) };
        if ok == 0 || written == 0 {
            break;
        }
        rest = &rest[written as usize..];
    }
}

/// The keys in one read of the console: a sequence such as an arrow or Page Down is one key,
/// anything else one character.
pub fn keys(mut chunk: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        let first = chunk.chars().next()?;
        let sequence = chunk.strip_prefix("\x1b[").and_then(|rest| rest.find(|c: char| c.is_ascii_alphabetic() || c == '~'));
        let (key, rest) = chunk.split_at(sequence.map_or(first.len_utf8(), |end| end + 3));
        chunk = rest;
        Some(key)
    })
}

/// Blocks until input arrives; `None` once the console is gone.
pub fn read() -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut len = 0;
    let ok = unsafe { ReadConsoleW(GetStdHandle(STDIN), buffer.as_mut_ptr(), buffer.len() as u32, &mut len, std::ptr::null()) };
    (ok != 0 && len > 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
}
