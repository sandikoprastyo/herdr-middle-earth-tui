//! Running other programs: captured with a time limit, or left to run on their own.
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0008;
const NEW_PROCESS_GROUP: u32 = 0x0200;

pub struct Output {
    pub ok: bool,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs without a window, feeding `input`, and kills the program once `limit` passes.
pub fn output(command: &mut Command, input: &[u8], limit: Duration) -> std::io::Result<Output> {
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW).spawn()?;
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
    for (which, pipe) in pipes.into_iter().enumerate() {
        let send = send.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            let _ = send.send((which, String::from_utf8_lossy(&bytes).into_owned()));
        });
    }
    let mut out = Output { ok: false, timed_out: false, stdout: String::new(), stderr: String::new() };
    let deadline = std::time::Instant::now() + limit;
    for _ in 0..2 {
        match done.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            Ok((0, text)) => out.stdout = text,
            Ok((_, text)) => out.stderr = text,
            Err(_) => {
                out.timed_out = true;
                let _ = child.kill();
                break;
            }
        }
    }
    out.ok = child.wait()?.success() && !out.timed_out;
    Ok(out)
}

/// Starts this same binary as a background job that outlives the menu.
pub fn detach_self(args: &[&str]) -> std::io::Result<()> {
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

/// Opens a program the person will use; a missing one must not take the menu down.
pub fn launch(program: &str, args: &[&str]) {
    let spawned = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NEW_PROCESS_GROUP).spawn();
    if let Err(error) = spawned {
        eprintln!("{program}: {error}");
    }
}

pub fn browse(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") {
        launch("rundll32", &["url.dll,FileProtocolHandler", url]);
    }
}

pub fn copy(text: &str) {
    // clip.exe reads UTF-16LE with a BOM; anything else mangles non-ASCII.
    let bytes: Vec<u8> = std::iter::once(0xfeff).chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    let _ = output(&mut Command::new("clip"), &bytes, Duration::from_secs(10));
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
    let out = output(Command::new("powershell").args(["-NoProfile", "-STA", "-Command", &script]), b"", Duration::from_secs(3600));
    match out {
        Ok(out) if out.ok => Ok(out.stdout.trim().to_string()),
        _ => Err(t!("common.dialogFailed").into()),
    }
}

/// Runs a PowerShell script as Administrator: Windows asks before anything starts.
pub fn run_elevated(script: &str) -> bool {
    let args = format!("-NoExit -NoProfile -ExecutionPolicy Bypass -File \"{script}\"");
    let command = format!("Start-Process powershell -Verb RunAs -ArgumentList {}", quote(&args));
    let out = output(Command::new("powershell").args(["-NoProfile", "-Command", &command]), b"", Duration::from_secs(600));
    out.is_ok_and(|o| o.ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_reads_a_quoted_path_as_plain_text() {
        let path = "C:\\x\u{2019}; Write-Output LOLOS; \u{2018}y'z\u{201a}\u{201b}$(1)";
        let script = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; Write-Output {}", quote(path));
        let out = output(Command::new("powershell").args(["-NoProfile", "-Command", &script]), b"", Duration::from_secs(60)).unwrap();
        assert_eq!(out.stdout.trim(), path);
    }

    #[test]
    fn feeds_more_than_a_command_line_holds() {
        let input = "baris panjang sekali\r\n".repeat(20_000);
        let out = output(Command::new("findstr").arg("^"), input.as_bytes(), Duration::from_secs(30)).unwrap();
        assert!(out.ok && out.stdout.len() >= input.len() - 2, "{} of {}", out.stdout.len(), input.len());
    }
}
