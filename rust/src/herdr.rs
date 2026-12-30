//! Calls to Herdr and the answers the menu reads from them. Frequent calls go straight to the
//! server's named pipe: starting herdr.exe costs about 250 ms each time, the pipe a few.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const LABEL: &str = "menu";

pub fn run(args: &[&str]) -> Result<String, String> {
    let program = std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".into());
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null()) // the child must not eat our console input
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| t!("herdr.spawnFailed", error = e))?;
    if !out.status.success() {
        return Err(t!("herdr.failed", command = args.join(" "), error = String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn api(args: &[&str]) -> Result<Value, String> {
    let mut reply: Value = serde_json::from_str(&run(args)?).map_err(|e| t!("herdr.unreadable", error = e))?;
    Ok(reply["result"].take())
}

/// One request over the pipe; `cli` is the same call as arguments, used when there is no pipe.
pub fn call(method: &str, params: Value, cli: &[&str]) -> Result<Value, String> {
    match std::env::var("HERDR_SOCKET_PATH").ok().and_then(|path| connect(&path)) {
        Some(pipe) => request(pipe, method, params),
        None => api(cli),
    }
}

fn connect(path: &str) -> Option<std::fs::File> {
    let name = format!(r"\\.\pipe\{path}");
    for _ in 0..20 {
        match std::fs::OpenOptions::new().read(true).write(true).open(&name) {
            Ok(pipe) => return Some(pipe),
            // ERROR_PIPE_BUSY: every instance is taken for a moment.
            Err(error) if error.raw_os_error() == Some(231) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(_) => return None,
        }
    }
    None
}

fn request(mut pipe: std::fs::File, method: &str, params: Value) -> Result<Value, String> {
    let line = format!("{}\n", json!({ "id": "middle-earth", "method": method, "params": params }));
    pipe.write_all(line.as_bytes()).map_err(|e| format!("herdr {method}: {e}"))?;
    let mut reply = String::new();
    BufReader::new(pipe).read_line(&mut reply).map_err(|e| format!("herdr {method}: {e}"))?;
    let mut reply: Value = serde_json::from_str(&reply).map_err(|e| t!("herdr.unreadable", error = e))?;
    match reply["error"]["message"].as_str() {
        Some(message) => Err(t!("herdr.failed", command = method, error = message)),
        None => Ok(reply["result"].take()),
    }
}

/// The visible screen of a pane. The CLI prints it as plain text, not JSON.
pub fn screen(pane: &str) -> Result<String, String> {
    match std::env::var("HERDR_SOCKET_PATH").ok().and_then(|path| connect(&path)) {
        Some(pipe) => Ok(text(&request(pipe, "pane.read", json!({ "pane_id": pane, "source": "visible" }))?["read"]["text"]).into()),
        None => run(&["pane", "read", pane, "--source", "visible"]),
    }
}

/// The visible screen with its colors, to tell typed words from a placeholder.
pub fn screen_ansi(pane: &str) -> Result<String, String> {
    match std::env::var("HERDR_SOCKET_PATH").ok().and_then(|path| connect(&path)) {
        Some(pipe) => Ok(text(&request(pipe, "pane.read", json!({ "pane_id": pane, "source": "visible", "format": "ansi", "strip_ansi": false }))?["read"]["text"]).into()),
        None => run(&["pane", "read", pane, "--source", "visible", "--format", "ansi"]),
    }
}

/// Like `call`, for reports whose CLI prints nothing worth reading.
pub fn report(method: &str, params: Value, cli: &[&str]) -> Result<(), String> {
    match std::env::var("HERDR_SOCKET_PATH").ok().and_then(|path| connect(&path)) {
        Some(pipe) => request(pipe, method, params).map(drop),
        None => run(cli).map(drop),
    }
}

pub fn agents() -> Result<Value, String> {
    call("agent.list", json!({}), &["agent", "list"])
}

pub fn workspaces() -> Result<Value, String> {
    call("workspace.list", json!({}), &["workspace", "list"])
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub fn layout_of(pane: Option<&str>) -> Result<Value, String> {
    let Some(id) = pane else { return Ok(api(&["pane", "layout", "--current"])?["layout"].take()) };
    Ok(call("pane.layout", json!({ "pane_id": id }), &["pane", "layout", "--pane", id])?["layout"].take())
}

fn rails(tab: &str) -> Result<Vec<String>, String> {
    let reply = api(&["pane", "list"])?;
    Ok(list(&reply["panes"])
        .iter()
        .filter(|p| text(&p["tab_id"]) == tab && text(&p["label"]) == LABEL)
        .map(|p| text(&p["pane_id"]).to_string())
        .collect())
}

fn own_pane() -> Option<String> {
    std::env::var("HERDR_PANE_ID").ok()
}

/// Opens a menu at the right edge of this tab, unless it has one.
pub fn open_rail() -> Result<(), String> {
    let layout = layout_of(own_pane().as_deref())?;
    if !rails(text(&layout["tab_id"]))?.is_empty() {
        return Ok(());
    }
    // Rightmost pane; of those, the tallest.
    let right = list(&layout["panes"])
        .iter()
        .max_by_key(|p| {
            let r = &p["rect"];
            (r["x"].as_i64().unwrap_or(0) + r["width"].as_i64().unwrap_or(0), r["height"].as_i64().unwrap_or(0))
        })
        .ok_or(t!("herdr.noPane"))?;
    let plugin = std::env::var("HERDR_PLUGIN_ID").unwrap_or_else(|_| "middle-earth".into());
    let opened = api(&[
        "plugin", "pane", "open", "--plugin", &plugin, "--entrypoint", "rail", "--placement", "split",
        "--direction", "right", "--target-pane", text(&right["pane_id"]), "--no-focus",
    ])?;
    run(&["pane", "rename", text(&opened["plugin_pane"]["pane"]["pane_id"]), LABEL])?;
    Ok(())
}

pub fn toggle() -> Result<(), String> {
    let layout = layout_of(own_pane().as_deref())?;
    let open = rails(text(&layout["tab_id"]))?;
    if open.is_empty() {
        return open_rail();
    }
    for pane in open {
        run(&["pane", "close", &pane])?;
    }
    Ok(())
}
