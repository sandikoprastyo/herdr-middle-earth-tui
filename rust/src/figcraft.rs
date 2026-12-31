//! FigCraft, a design app: its CLI serves MCP on stdio, which the installer registers with the
//! agent CLIs. Nothing here installs FigCraft, and an entry already called `figcraft` is kept.
use crate::{data, install, proc};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const AGENTS: [&str; 4] = ["omp", "claude", "agy", "opencode"];
const NAME: &str = "figcraft";
const CLI: &str = "figcraft-cli.exe";

pub fn search_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default()
}

/// FigCraft's CLI, on `PATH` or beside the app where its installer puts it.
pub fn cli() -> Option<PathBuf> {
    let dir = |name: &str, rest: &str| std::env::var_os(name).map(|base| PathBuf::from(base).join(rest).join(CLI));
    search_dirs()
        .into_iter()
        .map(|d| d.join(CLI))
        .chain([dir("ProgramFiles", r"ArtCraft\FigCraft"), dir("LOCALAPPDATA", r"Programs\ArtCraft\FigCraft")].into_iter().flatten())
        .find(|p| p.is_file())
}

/// The folder FigCraft lets agents work in unless another was picked. Documents may be moved, to
/// OneDrive for one, so Windows is asked.
pub fn agent_folder(home: &Path) -> PathBuf {
    let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; [Environment]::GetFolderPath('MyDocuments')";
    let asked = proc::output(proc::command("powershell").args(["-NoProfile", "-Command", script]), b"", Duration::from_secs(30));
    let documents = asked.ok().filter(|o| o.ok).map(|o| PathBuf::from(o.stdout.trim())).filter(|p| p.is_absolute());
    documents.unwrap_or_else(|| home.join("Documents")).join(r"ArtCraft\Agents\FigCraft")
}

/// Where each agent keeps the user's MCP servers.
pub struct Places {
    claude: PathBuf,
    omp: PathBuf,
    agy: PathBuf,
    opencode: [PathBuf; 2],
}

impl Places {
    /// `var` reads the variables that move these folders.
    pub fn new(home: &Path, var: impl Fn(&str) -> Option<String>) -> Self {
        let moved = |name: &str, or: PathBuf| var(name).filter(|v| !v.is_empty()).map_or(or, PathBuf::from);
        let opencode = moved("XDG_CONFIG_HOME", home.join(".config")).join("opencode");
        Places {
            claude: moved("CLAUDE_CONFIG_DIR", home.to_path_buf()).join(".claude.json"),
            omp: moved("PI_CODING_AGENT_DIR", home.join(".omp").join("agent")).join("mcp.json"),
            agy: home.join(".gemini").join("config").join("mcp_config.json"),
            opencode: [opencode.join("opencode.json"), opencode.join("opencode.jsonc")],
        }
    }

    pub fn from_env(home: &Path) -> Self {
        Places::new(home, |name| std::env::var(name).ok())
    }

    fn files(&self, agent: &str) -> &[PathBuf] {
        match agent {
            "claude" => std::slice::from_ref(&self.claude),
            "omp" => std::slice::from_ref(&self.omp),
            "agy" => std::slice::from_ref(&self.agy),
            _ => &self.opencode,
        }
    }

    /// Whether the agent has a server called `figcraft`; `None` when its file can't be read, and
    /// then it is left alone.
    pub fn registered(&self, agent: &str) -> Option<bool> {
        let mut found = false;
        for file in self.files(agent) {
            let text = match std::fs::read_to_string(file) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return None,
            };
            let text = text.trim_start_matches('\u{feff}');
            found |= if agent == "opencode" {
                // It may hold comments, and keeps servers at one of two depths.
                text.contains("\"figcraft\"")
            } else if text.trim().is_empty() {
                false
            } else {
                !serde_json::from_str::<Value>(text).ok()?["mcpServers"][NAME].is_null()
            };
        }
        Some(found)
    }
}

/// How an agent starts the server: in the open window when FigCraft lets agents use it, without a
/// window otherwise. Both roots are required.
fn serve(folder: &Path) -> Vec<String> {
    let folder = folder.to_string_lossy().into_owned();
    ["mcp", "--automation-read-root", &folder, "--automation-write-root", &folder].map(String::from).to_vec()
}

/// The agent's own `mcp add`, for those that have one.
fn add_args(agent: &str, cli: &Path, folder: &Path) -> Option<Vec<String>> {
    let before: &[&str] = match agent {
        "claude" => &["mcp", "add", "--scope", "user", NAME, "--"],
        "agy" => &["mcp", "add", NAME],
        "opencode" => &["mcp", "add", "--global", NAME, "--"],
        _ => return None,
    };
    let mut args: Vec<String> = before.iter().map(|a| a.to_string()).collect();
    args.push(cli.to_string_lossy().into_owned());
    args.extend(serve(folder));
    Some(args)
}

/// These files may hold tokens, so only the newest copy of each is kept.
fn drop_older(file: &Path, newest: &Path) {
    let Some(name) = file.file_name() else { return };
    let prefix = format!("{}.bak-", name.to_string_lossy());
    let beside = file.parent().and_then(|dir| std::fs::read_dir(dir).ok());
    for path in beside.into_iter().flatten().flatten().map(|e| e.path()) {
        let ours = path
            .file_name()
            // Ours carry the time in milliseconds; a date the user typed is shorter.
            .and_then(|n| n.to_string_lossy().strip_prefix(&prefix).map(|stamp| stamp.len() == 13 && stamp.bytes().all(|b| b.is_ascii_digit())))
            == Some(true);
        if ours && path != newest {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Adds the server to one agent, after a copy of each file it is about to change; returns those
/// copies. `run` starts the agent's own command. omp has none outside a session, so its file is
/// written here.
pub fn register(agent: &str, places: &Places, cli: &Path, folder: &Path, run: impl FnOnce(Vec<String>) -> Result<(), String>) -> Result<Vec<PathBuf>, String> {
    let mut copies = Vec::new();
    // `agy mcp add` replaces an entry of the same name, so this is checked here, not left to it.
    if places.registered(agent) != Some(false) {
        return Ok(copies);
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for file in places.files(agent) {
        if std::fs::metadata(file).is_ok_and(|m| m.len() > 0) {
            let copy = install::backup(file)?;
            drop_older(file, &copy);
            copies.push(copy);
        }
    }
    if let Some(args) = add_args(agent, cli, folder) {
        return run(args).map(|()| copies);
    }
    let file = &places.omp;
    let fail = |e: std::io::Error| format!("{}: {e}", file.display());
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(fail(error)),
    };
    let text = text.trim_start_matches('\u{feff}').trim();
    let mut config: Value = if text.is_empty() { json!({}) } else { serde_json::from_str(text).map_err(|e| format!("{}: {e}", file.display()))? };
    let servers = config.as_object_mut().map(|c| c.entry("mcpServers").or_insert_with(|| json!({}))).and_then(Value::as_object_mut);
    let servers = servers.ok_or_else(|| format!("{}: mcpServers", file.display()))?;
    servers.insert(NAME.into(), json!({ "type": "stdio", "command": cli.to_string_lossy(), "args": serve(folder) }));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    data::write_atomic(file, serde_json::to_string_pretty(&config).map_err(|e| e.to_string())? + "\n").map_err(fail)?;
    Ok(copies)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_once_and_keeps_other_servers() {
        let home = std::env::temp_dir().join(format!("hme-figcraft-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let places = Places::new(&home, |_| None);
        let (cli, folder) = (Path::new(r"C:\Program Files\FigCraft\figcraft-cli.exe"), home.join("agents"));
        let none = |_: Vec<String>| -> Result<(), String> { panic!("omp has no command") };

        std::fs::create_dir_all(places.omp.parent().unwrap()).unwrap();
        std::fs::write(&places.omp, r#"{"mcpServers":{"mine":{"command":"x"}},"disabledServers":["y"]}"#).unwrap();
        assert_eq!(places.registered("omp"), Some(false));
        // An older copy goes when a new one is made; a file that is not ours stays.
        let (older, theirs) = (places.omp.with_file_name("mcp.json.bak-1000000000000"), places.omp.with_file_name("mcp.json.bak-mine"));
        let dated = places.omp.with_file_name("mcp.json.bak-20260101");
        for file in [&older, &theirs, &dated] {
            std::fs::write(file, "token").unwrap();
        }
        let copies = register("omp", &places, cli, &folder, none).unwrap();
        assert!(copies.len() == 1 && copies[0].exists() && !older.exists() && theirs.exists() && dated.exists());
        std::fs::remove_file(theirs).unwrap();
        std::fs::remove_file(dated).unwrap();
        let written = data::read_json(&places.omp).unwrap();
        assert_eq!((written["mcpServers"]["mine"]["command"].as_str(), written["disabledServers"][0].as_str()), (Some("x"), Some("y")));
        assert_eq!(written["mcpServers"][NAME]["args"][0], "mcp");
        assert!(folder.is_dir() && places.registered("omp") == Some(true));
        let backups = || std::fs::read_dir(places.omp.parent().unwrap()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(".bak-")).count();
        assert_eq!(backups(), 1);

        // An entry of that name, whoever made it, stays as it is.
        std::fs::write(&places.omp, r#"{"mcpServers":{"figcraft":{"command":"theirs"}}}"#).unwrap();
        register("omp", &places, cli, &folder, none).unwrap();
        assert_eq!(data::read_json(&places.omp).unwrap()["mcpServers"][NAME]["command"], "theirs");
        std::fs::write(&places.omp, "not json").unwrap();
        assert_eq!(places.registered("omp"), None);
        register("omp", &places, cli, &folder, none).unwrap();
        assert_eq!(std::fs::read_to_string(&places.omp).unwrap(), "not json");

        for (agent, first) in [("claude", "--scope"), ("agy", NAME), ("opencode", "--global")] {
            let mut ran = Vec::new();
            register(agent, &places, cli, &folder, |args| {
                ran = args;
                Ok(())
            })
            .unwrap();
            assert_eq!(&ran[..3], ["mcp", "add", first], "{agent}");
            assert!(ran.contains(&cli.to_string_lossy().into_owned()) && ran.ends_with(&serve(&folder)), "{agent}");
        }
        std::fs::create_dir_all(places.opencode[1].parent().unwrap()).unwrap();
        std::fs::write(&places.opencode[1], "{ // mine\n \"mcp\": { \"servers\": { \"figcraft\": {} } } }").unwrap();
        assert_eq!(places.registered("opencode"), Some(true));
        std::fs::remove_dir_all(home).unwrap();
    }
}
