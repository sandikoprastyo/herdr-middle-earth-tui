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

/// The agents the menu knows, each with the name Herdr gives its integration. An integration
/// tells Herdr which session an agent is in: without it a hero's name does not follow the
/// session and the board can't read its log. For omp and opencode it reports the status too.
pub const INTEGRATIONS: [(&str, &str); 4] = [("omp", "omp"), ("claude", "claude"), ("agy", "antigravity-cli"), ("opencode", "opencode")];

/// One integration's state in the output of `herdr integration status`, e.g.
/// "current (v10) (C:\\...)" or "not installed (C:\\...)". None when Herdr does not list it.
pub fn integration_state<'a>(status: &'a str, name: &str) -> Option<&'a str> {
    status.lines().filter_map(|line| line.split_once(": ")).find(|(key, _)| key.trim() == name).map(|(_, state)| state.trim())
}

/// Whether the integration needs no install or update.
pub fn integration_current(state: &str) -> bool {
    state.starts_with("current")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "pi: not installed (C:\\Users\\x\\.pi\\agent\\extensions\\herdr-agent-state.ts)\n\
        omp: current (v10) (C:\\Users\\x\\.omp\\agent\\extensions\\herdr-omp-agent-state.ts)\n\
        claude: not installed (C:\\Users\\x\\.claude\\hooks\\herdr-agent-state.ps1)\n\
        letta (experimental): outdated (v0)\n";

    #[test]
    fn reads_each_integration_by_its_exact_name() {
        assert!(integration_current(integration_state(STATUS, "omp").unwrap()));
        assert!(!integration_current(integration_state(STATUS, "claude").unwrap()));
        assert!(integration_state(STATUS, "claude").unwrap().starts_with("not installed"));
        // "pi" is not a prefix match for anything else, and an unlisted agent is None, not "current".
        assert!(integration_state(STATUS, "antigravity-cli").is_none());
        assert!(integration_state(STATUS, "letta").is_none());
    }
}

