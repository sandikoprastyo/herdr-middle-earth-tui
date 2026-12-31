//! Running other programs: captured with a time limit, or left to run on their own.
use std::ffi::c_void;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long the pipes of a program that has exited are still read.
const DRAIN: Duration = Duration::from_millis(500);
/// The most kept of one pipe; a program that says more than this has failed.
const PIPE_BYTES: usize = 64 * 1024 * 1024;
const DETACHED_PROCESS: u32 = 0x0008;
const NEW_PROCESS_GROUP: u32 = 0x0200;

pub struct Output {
    pub ok: bool,
    /// The exit code, when the program ended by itself.
    pub code: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

fn windows() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
}

/// The program's file in the first of `dirs` that has it, batch shims included. A relative entry
/// would mean whatever folder we happen to be in, so it is not looked at.
pub fn find_in(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    let named = Path::new(name).extension().is_some_and(|end| ["exe", "cmd", "bat", "com"].iter().any(|e| end.eq_ignore_ascii_case(e)));
    dirs.iter()
        .filter(|dir| dir.is_absolute())
        .flat_map(|dir| if named { vec![dir.join(name)] } else { ["exe", "cmd", "bat"].map(|end| dir.join(format!("{name}.{end}"))).to_vec() })
        .find(|file| file.is_file())
}

/// Windows' own folders, then `PATH`. Never the folder of our own exe or the current one, which
/// Windows searches first for a bare name: a file left in Downloads would be run.
pub fn find(name: &str) -> Option<PathBuf> {
    if Path::new(name).components().count() > 1 {
        return Path::new(name).is_file().then(|| name.into());
    }
    let system = windows().join("System32");
    let own = [system.join(r"WindowsPowerShell\v1.0"), system, windows()];
    let path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    find_in(name, &own).or_else(|| find_in(name, &path))
}

/// Every program is started by this full path. One that is nowhere gets a path that does not
/// exist, so starting it says "not found" instead of searching.
pub fn program(name: &str) -> PathBuf {
    if Path::new(name).components().count() > 1 {
        return name.into();
    }
    find(name).unwrap_or_else(|| windows().join("System32").join(format!("{name}.exe")))
}

pub fn command(name: &str) -> Command {
    Command::new(program(name))
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> RawHandle;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    fn TerminateJobObject(job: RawHandle, code: u32) -> i32;
}

/// A job holding `child` and what it starts from now on, so a timeout can end them all. Closing
/// it ends nothing: what a program that finished leaves running stays.
fn job_of(child: &std::process::Child) -> Option<OwnedHandle> {
    // SAFETY: an unnamed job with default security; the handle is owned from here.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return None;
        }
        let job = OwnedHandle::from_raw_handle(job);
        (AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0).then_some(job)
    }
}

/// Runs without a window, feeding `input`, and kills the program, and what it started, once
/// `limit` passes.
pub fn output(command: &mut Command, input: &[u8], limit: Duration) -> std::io::Result<Output> {
    output_capped(command, input, limit, PIPE_BYTES)
}

fn output_capped(command: &mut Command, input: &[u8], limit: Duration, cap: usize) -> std::io::Result<Output> {
    collect(command, input, limit, cap, false)
}

/// The argument of the relay that only hands over to `APART_RUN` and exits.
pub const APART: &str = "apart";
/// The argument of the relay that runs the program.
pub const APART_RUN: &str = "apart-run";
/// Ends what `APART_RUN` writes to stderr once the program is over; its exit code stands before it,
/// after `APART_CODE`.
const APART_END: &[u8] = b":hme-apart\x1e";
const APART_CODE: char = '\x1e';
/// How long past the program's limit the relay, which enforces it, is waited for.
const APART_GRACE: Duration = Duration::from_secs(10);

/// Like `output`, but the program does not descend from this process. Herdr takes every agent CLI
/// below a pane's own process for an agent in that pane and lists it in the sidebar. So a first
/// relay of ours starts a second one and exits, which leaves the second, and the program under it,
/// with no living parent to be traced through. Only the pipes still lead back here.
pub fn output_apart(command: &Command, input: &[u8], limit: Duration) -> std::io::Result<Output> {
    // The relay could only report this as text, and callers tell a missing program apart.
    if !Path::new(command.get_program()).is_file() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let mut relay = Command::new(std::env::current_exe()?);
    relay.arg(APART).arg(limit.as_millis().to_string()).arg(command.get_program()).args(command.get_args());
    for (key, value) in command.get_envs() {
        match value {
            Some(value) => relay.env(key, value),
            None => relay.env_remove(key),
        };
    }
    if let Some(dir) = command.get_current_dir() {
        relay.current_dir(dir);
    }
    collect(&mut relay, input, limit + APART_GRACE, PIPE_BYTES, true)
}

/// `hme-tui apart <limit> <program> <args>`: starts the second relay on our own pipes and leaves.
pub fn apart(args: impl Iterator<Item = std::ffi::OsString>) -> std::io::Result<()> {
    Command::new(std::env::current_exe()?).arg(APART_RUN).arg(std::process::id().to_string()).args(args).spawn().map(drop)
}

/// `hme-tui apart-run <first relay> <limit> <program> <args>`.
pub fn apart_run(mut args: impl Iterator<Item = std::ffi::OsString>) {
    let mut number = || args.next().and_then(|a| a.to_str()?.parse::<u64>().ok());
    let (Some(first), Some(limit), Some(program)) = (number(), number(), args.next()) else { std::process::exit(2) };
    // Started while the first relay lives, the program could still be traced through it.
    wait_for_exit(first as u32);
    let code = match Command::new(program).args(args).spawn() {
        Ok(mut child) => {
            let job = job_of(&child);
            let deadline = Instant::now() + Duration::from_millis(limit);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.code().unwrap_or(-1).to_string(),
                    Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
                    _ => {
                        if let Some(job) = &job {
                            // SAFETY: a job handle we own.
                            unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
                        }
                        let _ = child.kill();
                        break "timeout".to_string();
                    }
                }
            }
        }
        Err(error) => {
            eprintln!("{error}");
            "1".to_string()
        }
    };
    let mut stderr = std::io::stderr();
    let _ = write!(stderr, "{APART_CODE}{code}");
    let _ = stderr.write_all(APART_END);
}

/// Takes the relay's closing words off `stderr` and gives the program's exit code, or "timeout".
fn take_code(stderr: &mut Vec<u8>) -> Option<String> {
    let end = stderr.windows(APART_END.len()).rposition(|w| w == APART_END)?;
    let start = stderr[..end].iter().rposition(|&b| b == APART_CODE as u8)?;
    let code = String::from_utf8_lossy(&stderr[start + 1..end]).into_owned();
    stderr.drain(start..end + APART_END.len());
    Some(code)
}

/// `apart` says the child is only the first relay: the program is over when the second one says so.
fn collect(command: &mut Command, input: &[u8], limit: Duration, cap: usize, apart: bool) -> std::io::Result<Output> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW).spawn()?;
    let job = job_of(&child);
    let flooded = Arc::new(AtomicBool::new(false));
    // Written from its own thread: a program that answers before reading it all must not lock up.
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let (send, done) = channel();
    let mut pipes: [Option<Box<dyn Read + Send>>; 2] = [None, None];
    pipes[0] = child.stdout.take().map(|p| Box::new(p) as _);
    pipes[1] = child.stderr.take().map(|p| Box::new(p) as _);
    // Collected as it arrives: what was said is kept even when the pipe never closes.
    let read = pipes.map(|pipe| {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let (into, send, flooded) = (bytes.clone(), send.clone(), flooded.clone());
        std::thread::spawn(move || {
            let mut chunk = [0; 8192];
            if let Some(mut pipe) = pipe {
                // Read to the end whatever is kept, so the program is not stuck writing.
                while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                    let mut into = into.lock().expect("pipe bytes");
                    let keep = n.min(cap - into.len());
                    into.extend_from_slice(&chunk[..keep]);
                    if keep < n {
                        flooded.store(true, Ordering::Relaxed);
                    }
                }
            }
            let _ = send.send(());
        });
        bytes
    });
    let mut open = read.len();
    let (mut exited, mut timed_out) = (false, false);
    let mut deadline = Instant::now() + limit;
    while open > 0 {
        let left = deadline.saturating_duration_since(Instant::now());
        if done.recv_timeout(left.min(Duration::from_millis(50))).is_ok() {
            open -= 1;
        } else if !exited && if apart { read[1].lock().expect("pipe bytes").ends_with(APART_END) } else { child.try_wait()?.is_some() } {
            // A process it left running may hold the pipes for ever.
            (exited, deadline) = (true, Instant::now() + DRAIN);
        } else if Instant::now() >= deadline {
            break;
        }
    }
    // A program may close its pipes and stay, so the limit holds for its exit too.
    while !exited && child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            timed_out = true;
            if let Some(job) = &job {
                // SAFETY: a job handle we own.
                unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
            }
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let status = child.wait()?;
    let [stdout, mut stderr] = read.map(|bytes| std::mem::take(&mut *bytes.lock().expect("pipe bytes")));
    let mut code = status.code();
    if apart {
        let said = take_code(&mut stderr);
        code = said.as_deref().and_then(|code| code.parse().ok());
        // Nothing said and pipes still open: the second relay is stuck, and the job may hold it.
        timed_out = said.as_deref() == Some("timeout") || (said.is_none() && open > 0);
        if let Some(job) = job.as_ref().filter(|_| said.is_none() && open > 0) {
            // SAFETY: a job handle we own.
            unsafe { TerminateJobObject(job.as_raw_handle(), 1) };
        }
    }
    let [stdout, stderr] = [stdout, stderr].map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    let ok = code == Some(0) && !timed_out && !flooded.load(Ordering::Relaxed);
    Ok(Output { ok, code: code.filter(|_| !timed_out), timed_out, stdout, stderr })
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, id: u32) -> RawHandle;
    fn WaitForSingleObject(handle: RawHandle, milliseconds: u32) -> u32;
}

const SYNCHRONIZE: u32 = 0x0010_0000;

/// Returns once process `id` is gone, or after a few seconds. One that cannot be opened is gone.
fn wait_for_exit(id: u32) {
    // SAFETY: the handle is owned from here.
    unsafe {
        let process = OpenProcess(SYNCHRONIZE, 0, id);
        if !process.is_null() {
            let process = OwnedHandle::from_raw_handle(process);
            WaitForSingleObject(process.as_raw_handle(), 5000);
        }
    }
}

static FROM_STATUS_LINE: AtomicBool = AtomicBool::new(false);

/// Herdr runs the status line in a job that ends every child with it, and none may break away.
/// After this, `detach_self` asks Windows' management service to start the program instead.
pub fn leave_job() {
    FROM_STATUS_LINE.store(true, Ordering::Relaxed);
}

/// One argument as a Windows program reads it back from its command line.
fn quoted(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in arg.chars() {
        // Backslashes count double only before a quote.
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

/// Starts a program with no console, as a child of nobody here. It gets `shell`'s environment and
/// working directory, as a child of ours would.
fn start_outside(shell: &mut Command, line: &str) -> std::io::Result<()> {
    // Without Stop a failed call leaves no result, and `exit $null` would pass for success.
    // CreateFlags 8 is DETACHED_PROCESS. WMI passes on none of our environment unless it is told.
    let script = "$ErrorActionPreference = 'Stop'
        $startup = ([wmiclass]'Win32_ProcessStartup').CreateInstance()
        $startup.CreateFlags = 8
        $line = $env:HME_CMD
        Remove-Item Env:HME_CMD
        $vars = [Environment]::GetEnvironmentVariables()
        $startup.EnvironmentVariables = [string[]]@($vars.Keys | ForEach-Object { $_ + '=' + $vars[$_] })
        $made = ([wmiclass]'Win32_Process').Create($line, [Environment]::CurrentDirectory, $startup)
        if ($made.ReturnValue -ne 0) { [Console]::Error.WriteLine('Win32_Process.Create returned ' + $made.ReturnValue) }
        exit $made.ReturnValue";
    // The line travels in a variable, so nothing in it is read as PowerShell.
    shell.args(["-NoProfile", "-NonInteractive", "-Command", script]).env("HME_CMD", line);
    // It takes about a second; Herdr gives the whole status line 20.
    let out = output(shell, b"", Duration::from_secs(10))?;
    if out.ok {
        return Ok(());
    }
    let why = if out.timed_out { "timed out" } else { out.stderr.trim() };
    Err(std::io::Error::other(format!("could not start in the background: {why}")))
}

/// Starts this same binary as nobody's child here, so closing our pane or job leaves it running.
pub fn detach_outside(args: &[&str]) -> std::io::Result<()> {
    crate::console::keep_handles_private();
    let exe = std::env::current_exe()?;
    let line: Vec<String> = std::iter::once(exe.to_string_lossy().as_ref()).chain(args.iter().copied()).map(quoted).collect();
    start_outside(&mut command("powershell"), &line.join(" "))
}

/// Starts this same binary as a background job that outlives the menu.
pub fn detach_self(args: &[&str]) -> std::io::Result<()> {
    if FROM_STATUS_LINE.load(Ordering::Relaxed) {
        return detach_outside(args);
    }
    crate::console::keep_handles_private();
    Command::new(std::env::current_exe()?)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | NEW_PROCESS_GROUP)
        .spawn()
        .map(drop)
}

#[cfg(test)]
mod quoting_tests {
    use super::quoted;

    #[test]
    fn quotes_an_argument_the_way_windows_reads_it_back() {
        assert_eq!(quoted("a b"), r#""a b""#);
        assert_eq!(quoted(r#"{"who":"x"}"#), r#""{\"who\":\"x\"}""#);
        assert_eq!(quoted(r"C:\dir\"), r#""C:\dir\\""#);
        assert_eq!(quoted(r#"a\"b"#), r#""a\\\"b""#);
    }
}

/// Opens a program the person will use; a missing one must not take the menu down.
pub fn launch(program: &str, args: &[&str]) -> Result<(), String> {
    let spawned = command(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NEW_PROCESS_GROUP).spawn();
    spawned.map(drop).map_err(|error| format!("{program}: {error}"))
}

pub fn browse(url: &str) -> Result<(), String> {
    if url.starts_with("http://") || url.starts_with("https://") {
        launch("rundll32", &["url.dll,FileProtocolHandler", url])
    } else {
        Err(t!("notice.badLink", url = url))
    }
}

/// Puts `text` on the clipboard as it is. Not through clip.exe: it keeps a byte order mark as part
/// of the text, and without one it guesses the encoding and mangles CJK and emoji.
pub fn copy(text: &str) -> Result<(), String> {
    set_clipboard(text).map_err(|error| t!("notice.copyFailed", why = error))
}

#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
    fn CloseClipboard() -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut u16;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
}

const GMEM_MOVEABLE: u32 = 0x0002;
const CF_UNICODETEXT: u32 = 13;

fn set_clipboard(text: &str) -> std::io::Result<()> {
    use std::io::Error;
    // Another program, such as a clipboard history, may hold it for a moment.
    let mut tries = 0;
    while unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        tries += 1;
        if tries == 20 {
            return Err(Error::last_os_error());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let length = text.encode_utf16().count();
    // SAFETY: the block holds `length` units and the closing zero; once SetClipboardData takes it,
    // it is Windows' to free.
    let done = unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, (length + 1) * 2);
        let target = if memory.is_null() { std::ptr::null_mut() } else { GlobalLock(memory) };
        let done = if target.is_null() {
            Err(Error::last_os_error())
        } else {
            for (i, unit) in text.encode_utf16().chain([0]).enumerate() {
                target.add(i).write(unit);
            }
            GlobalUnlock(memory);
            if EmptyClipboard() == 0 || SetClipboardData(CF_UNICODETEXT, memory).is_null() { Err(Error::last_os_error()) } else { Ok(()) }
        };
        if done.is_err() && !memory.is_null() {
            GlobalFree(memory);
        }
        done
    };
    unsafe { CloseClipboard() };
    done
}

/// A PowerShell literal string. Curly single quotes end one too, so each is doubled.
pub fn quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// The Windows file or folder dialog; empty when cancelled.
pub fn pick(title: &str, filter: &str, folder: bool) -> Result<String, String> {
    let dialog = if folder {
        format!("$d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = {}; $path = 'SelectedPath'", quote(title))
    } else {
        format!("$d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = {}; $d.Filter = {}; $path = 'FileName'", quote(title), quote(filter))
    };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; {dialog}; $top = New-Object System.Windows.Forms.Form -Property @{{ TopMost = $true }}; if ($d.ShowDialog($top) -eq 'OK') {{ [Console]::OutputEncoding = [Text.Encoding]::UTF8; $d.$path }}"
    );
    let out = output(command("powershell").args(["-NoProfile", "-STA", "-Command", &script]), b"", Duration::from_secs(3600));
    match out {
        Ok(out) if out.ok => Ok(out.stdout.trim().to_string()),
        _ => Err(t!("common.dialogFailed").into()),
    }
}

/// Runs a PowerShell script as Administrator: Windows asks before anything starts.
pub fn run_elevated(script: &str) -> bool {
    let args = format!("-NoExit -NoProfile -ExecutionPolicy Bypass -File \"{script}\"");
    // Elevating a bare name looks in the current folder first.
    let start = format!("Start-Process {} -Verb RunAs -ArgumentList {}", quote(&program("powershell").to_string_lossy()), quote(&args));
    let out = output(command("powershell").args(["-NoProfile", "-Command", &start]), b"", Duration::from_secs(600));
    out.is_ok_and(|o| o.ok)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A busy machine can take longer to start PowerShell than `start_outside` allows, which says
    /// nothing about what these tests check, so that one failure is tried again. Each try gets its
    /// own shell: `start_outside` adds its arguments to the one it is given.
    fn start_when_free(shell: impl Fn() -> Command, line: &str) -> std::io::Result<()> {
        let until = Instant::now() + Duration::from_secs(120);
        loop {
            match start_outside(&mut shell(), line) {
                Err(error) if error.to_string().ends_with("timed out") && Instant::now() < until => {}
                result => return result,
            }
        }
    }

    #[test]
    fn powershell_reads_a_quoted_path_as_plain_text() {
        let path = "C:\\x\u{2019}; Write-Output LOLOS; \u{2018}y'z\u{201a}\u{201b}$(1)";
        let script = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; Write-Output {}", quote(path));
        let out = output(Command::new("powershell").args(["-NoProfile", "-Command", &script]), b"", Duration::from_secs(60)).unwrap();
        assert_eq!(out.stdout.trim(), path);
    }

    #[test]
    fn starts_outside_with_our_environment_and_folder() {
        let dir = std::env::temp_dir().join(format!("hme-outside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shell = || {
            let mut shell = Command::new("powershell");
            shell.env("HME_PROBE", "a b=c").current_dir(&dir);
            shell
        };
        // `set` writes every variable that begins with HME. Renamed once written, so the file is
        // never read half done.
        start_when_free(shell, "cmd /d /c set HME>part.txt&ren part.txt seen.txt").unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        let mut text = String::new();
        while text.is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
            text = std::fs::read_to_string(dir.join("seen.txt")).unwrap_or_default();
        }
        assert!(text.contains("HME_PROBE=a b=c") && !text.contains("HME_CMD"), "{text:?}");
        // The folder is the background cmd's own until it has exited.
        while let Err(error) = std::fs::remove_dir_all(&dir) {
            assert!(Instant::now() < until, "{}: {error}", dir.display());
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn a_program_that_cannot_start_outside_is_an_error() {
        let error = start_when_free(|| Command::new("powershell"), r"C:\no\such\program.exe").unwrap_err().to_string();
        assert!(error.contains("returned 9"), "{error}");
    }

    #[test]
    fn a_program_is_named_by_a_full_path_that_is_not_beside_us() {
        for name in ["powershell", "reg", "rundll32", "findstr", "explorer.exe", "no-such-program-hme"] {
            let found = program(name);
            assert!(found.starts_with(windows()), "{name}: {}", found.display());
        }
        assert!(find("no-such-program-hme").is_none());
        let dir = std::env::temp_dir().join(format!("hme-find-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hmeshim.cmd"), "@echo ran %1\r\n").unwrap();
        // A relative entry is never searched; a batch shim is found and can be started.
        assert_eq!(find_in("hmeshim", &[PathBuf::from("."), PathBuf::new()]), None);
        let shim = find_in("hmeshim", std::slice::from_ref(&dir)).unwrap();
        let out = output(Command::new(shim).arg("ok"), b"", Duration::from_secs(30)).unwrap();
        assert_eq!(out.stdout.trim(), "ran ok");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_program_that_exits_keeps_its_answer_though_its_child_holds_the_pipe() {
        let script = std::env::temp_dir().join(format!("hme-pipe-{}.cmd", std::process::id()));
        // The ping outlasts the limit, so waiting for the pipe to close would time out.
        std::fs::write(&script, "@echo off\r\necho the-answer\r\nstart \"\" /b ping -n 30 127.0.0.1\r\nexit /b 0\r\n").unwrap();
        let out = output(&mut Command::new(&script), b"", Duration::from_secs(20)).unwrap();
        assert!(out.ok && !out.timed_out && out.stdout.contains("the-answer"), "{}", out.stdout);
        let _ = std::fs::remove_file(script);
    }

    #[test]
    fn a_program_that_closes_its_pipes_and_stays_still_meets_the_limit() {
        let script = "$k = Add-Type -Name K -Namespace W -PassThru -MemberDefinition '[DllImport(\"kernel32\")] public static extern IntPtr GetStdHandle(int n); [DllImport(\"kernel32\")] public static extern bool CloseHandle(IntPtr h);'; $null = $k::CloseHandle($k::GetStdHandle(-11)); $null = $k::CloseHandle($k::GetStdHandle(-12)); Start-Sleep 60";
        let started = Instant::now();
        let out = output(Command::new("powershell").args(["-NoProfile", "-Command", script]), b"", Duration::from_secs(15)).unwrap();
        assert!(out.timed_out && !out.ok && started.elapsed() < Duration::from_secs(40), "{:?}", started.elapsed());
    }

    #[test]
    fn a_timeout_ends_what_the_program_started_too() {
        let dir = std::env::temp_dir().join(format!("hme-tree-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (script, marker) = (dir.join("parent.cmd"), dir.join("lived.txt"));
        let _ = std::fs::remove_file(&marker);
        std::fs::write(dir.join("child.cmd"), "@ping -n 8 127.0.0.1 >nul\r\n@echo x >\"%~dp0lived.txt\"\r\n").unwrap();
        std::fs::write(&script, "@start \"\" /b cmd /c \"%~dp0child.cmd\"\r\n@ping -n 30 127.0.0.1 >nul\r\n").unwrap();
        assert!(output(&mut Command::new(&script), b"", Duration::from_secs(2)).unwrap().timed_out);
        std::thread::sleep(Duration::from_secs(9));
        assert!(!marker.exists(), "the grandchild outlived the timeout");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_and_removes_what_the_relay_says_last() {
        let mut stderr = b"warning\x1e3:hme-apart\x1e".to_vec();
        assert_eq!((take_code(&mut stderr).as_deref(), stderr.as_slice()), (Some("3"), &b"warning"[..]));
        assert_eq!(take_code(&mut stderr), None);
    }

    #[test]
    fn a_program_that_says_too_much_has_failed() {
        let out = output_capped(Command::new("findstr").arg("^"), "line\r\n".repeat(1000).as_bytes(), Duration::from_secs(30), 100).unwrap();
        assert!(!out.ok && out.stdout.len() == 100, "{}", out.stdout.len());
    }

    #[test]
    fn feeds_more_than_a_command_line_holds() {
        let input = "baris panjang sekali\r\n".repeat(20_000);
        let out = output(Command::new("findstr").arg("^"), input.as_bytes(), Duration::from_secs(30)).unwrap();
        assert!(out.ok && out.stdout.len() >= input.len() - 2, "{} of {}", out.stdout.len(), input.len());
    }
}
