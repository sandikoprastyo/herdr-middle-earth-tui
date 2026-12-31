//! Reads what Windows Terminal is showing, through Windows UI Automation: read-only, and only
//! while asked for a window. What comes out is which cells are blank; the text is dropped at once.
use crate::petfloor::Screen;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Object = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

/// A VARIANT holding a BSTR.
#[repr(C)]
struct Variant {
    kind: u16,
    reserved: [u16; 3],
    text: *mut u16,
    rest: usize,
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Object, kind: u32) -> i32;
    fn CoCreateInstance(class: *const Guid, outer: Object, context: u32, interface: *const Guid, out: *mut Object) -> i32;
}

#[link(name = "oleaut32")]
unsafe extern "system" {
    fn SysAllocString(text: *const u16) -> *mut u16;
    fn SysStringLen(text: *const u16) -> u32;
    fn SysFreeString(text: *mut u16);
    fn SafeArrayGetUBound(array: Object, dimension: u32, bound: *mut i32) -> i32;
    fn SafeArrayAccessData(array: Object, data: *mut *mut f64) -> i32;
    fn SafeArrayUnaccessData(array: Object) -> i32;
    fn SafeArrayDestroy(array: Object) -> i32;
}

const AUTOMATION_CLASS: Guid = Guid(0xff48_dba4, 0x60ef, 0x4201, [0xaa, 0x87, 0x54, 0x10, 0x3e, 0xef, 0x59, 0x4e]);
const AUTOMATION: Guid = Guid(0x30cb_e57d, 0xd9d0, 0x452a, [0xab, 0x13, 0x7a, 0xc5, 0xac, 0x48, 0x25, 0xee]);
const TEXT_PATTERN: Guid = Guid(0x32eb_a289, 0x3583, 0x42c9, [0x9c, 0x59, 0x3b, 0x6d, 0x9a, 0x1e, 0x9b, 0x6a]);
const CLASS_NAME_PROPERTY: i32 = 30012;
const TEXT_PATTERN_ID: i32 = 10014;
const DESCENDANTS: i32 = 4;
const BSTR: u16 = 8;

/// A COM interface pointer, released when dropped.
struct Com(Object);

impl Com {
    /// The method in `slot` of the interface's table.
    unsafe fn method<F: Copy>(&self, slot: usize) -> F {
        unsafe {
            let table = *self.0.cast::<*const Object>();
            std::mem::transmute_copy::<Object, F>(&*table.add(slot))
        }
    }

    /// Takes the interface a call wrote, if it succeeded and wrote one.
    fn from(call: impl FnOnce(*mut Object) -> i32) -> Option<Com> {
        let mut out = null_mut();
        (call(&mut out) >= 0 && !out.is_null()).then(|| Com(out))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { self.method::<unsafe extern "system" fn(Object) -> u32>(2)(self.0) };
    }
}

type Get = unsafe extern "system" fn(Object, *mut Object) -> i32;

/// The terminal control of a Windows Terminal window.
fn terminal_of(automation: &Com, window: isize) -> Option<Com> {
    unsafe {
        let root = Com::from(|out| automation.method::<unsafe extern "system" fn(Object, isize, *mut Object) -> i32>(6)(automation.0, window, out))?;
        let name: Vec<u16> = "TermControl\0".encode_utf16().collect();
        let value = Variant { kind: BSTR, reserved: [0; 3], text: SysAllocString(name.as_ptr()), rest: 0 };
        let text = value.text;
        let condition = Com::from(|out| automation.method::<unsafe extern "system" fn(Object, i32, Variant, *mut Object) -> i32>(23)(automation.0, CLASS_NAME_PROPERTY, value, out));
        SysFreeString(text);
        let condition = condition?;
        Com::from(|out| root.method::<unsafe extern "system" fn(Object, i32, Object, *mut Object) -> i32>(5)(root.0, DESCENDANTS, condition.0, out))
    }
}

fn read(terminal: &Com) -> Option<Screen> {
    unsafe {
        let unknown = Com::from(|out| terminal.method::<unsafe extern "system" fn(Object, i32, *mut Object) -> i32>(16)(terminal.0, TEXT_PATTERN_ID, out))?;
        let pattern = Com::from(|out| unknown.method::<unsafe extern "system" fn(Object, *const Guid, *mut Object) -> i32>(0)(unknown.0, &TEXT_PATTERN, out))?;
        let ranges = Com::from(|out| pattern.method::<Get>(6)(pattern.0, out))?;
        let range = Com::from(|out| ranges.method::<unsafe extern "system" fn(Object, i32, *mut Object) -> i32>(4)(ranges.0, 0, out))?;

        // One rectangle per row: left, top, width, height.
        let mut array = null_mut();
        if range.method::<Get>(10)(range.0, &mut array) < 0 || array.is_null() {
            return None;
        }
        let (mut last, mut data) = (-1, null_mut());
        let mut first_and_last = None;
        if SafeArrayGetUBound(array, 1, &mut last) >= 0 && last >= 7 && SafeArrayAccessData(array, &mut data) >= 0 {
            let values = std::slice::from_raw_parts(data, last as usize + 1);
            let rows = values.len() / 4;
            first_and_last = Some(([values[0], values[1], values[2], values[3]], values[(rows - 1) * 4 + 1], rows));
            SafeArrayUnaccessData(array);
        }
        SafeArrayDestroy(array);
        let ([left, top, width, _], bottom_row, rows) = first_and_last?;

        let mut text: *mut u16 = null_mut();
        if range.method::<unsafe extern "system" fn(Object, i32, *mut *mut u16) -> i32>(12)(range.0, -1, &mut text) < 0 || text.is_null() {
            return None;
        }
        let owned = String::from_utf16_lossy(std::slice::from_raw_parts(text, SysStringLen(text) as usize));
        SysFreeString(text);
        let screen = Screen::new(left, top, width, (bottom_row - top) / (rows - 1) as f64, &owned)?;
        // Rows that do not match their rectangles cannot be placed.
        (screen.rows == rows).then_some(screen)
    }
}

/// One look at a window.
pub struct Reading {
    pub window: isize,
    pub number: u64,
    pub at: Instant,
    pub screen: Screen,
}

static WANTED: AtomicIsize = AtomicIsize::new(0);
static LATEST: Mutex<Option<Arc<Reading>>> = Mutex::new(None);
const EVERY: Duration = Duration::from_millis(250);

/// The window to keep reading; 0 to rest.
pub fn watch(window: isize) {
    WANTED.store(window, Ordering::Relaxed);
}

pub fn latest() -> Option<Arc<Reading>> {
    LATEST.lock().ok()?.clone()
}

/// Reads on a thread of its own: a busy terminal may take its time to answer.
pub fn start() {
    std::thread::spawn(|| {
        // Multithreaded apartment; in-process server.
        if unsafe { CoInitializeEx(null_mut(), 0) } < 0 {
            return;
        }
        let Some(automation) = Com::from(|out| unsafe { CoCreateInstance(&AUTOMATION_CLASS, null_mut(), 1, &AUTOMATION, out) }) else { return };
        let mut terminal: Option<(isize, Com)> = None;
        let mut number = 0;
        loop {
            let window = WANTED.load(Ordering::Relaxed);
            if window == 0 {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            if terminal.as_ref().is_none_or(|(of, _)| *of != window) {
                terminal = terminal_of(&automation, window).map(|found| (window, found));
            }
            let started = Instant::now();
            let screen = terminal.as_ref().and_then(|(_, control)| read(control));
            if screen.is_none() {
                terminal = None;
            }
            number += 1;
            if let Ok(mut latest) = LATEST.lock() {
                *latest = screen.map(|screen| Arc::new(Reading { window, number, at: started, screen }));
            }
            std::thread::sleep(EVERY);
        }
    });
}
