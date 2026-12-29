//! Calls to the `herdr` CLI and the answers the menu reads from them.
use serde_json::Value;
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
        .map_err(|e| format!("herdr gagal dijalankan: {e}"))?;
    if !out.status.success() {
        return Err(format!("herdr {} gagal: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn api(args: &[&str]) -> Result<Value, String> {
    let mut reply: Value = serde_json::from_str(&run(args)?).map_err(|e| format!("jawaban herdr tidak terbaca: {e}"))?;
    Ok(reply["result"].take())
}

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

pub fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub fn layout_of(pane: Option<&str>) -> Result<Value, String> {
    let mut args = vec!["pane", "layout"];
    match pane {
        Some(id) => args.extend(["--pane", id]),
        None => args.push("--current"),
    }
    Ok(api(&args)?["layout"].take())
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
        .ok_or("tab tanpa pane")?;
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
