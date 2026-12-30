//! Gandalf's brain: the CLI that answers a note. Either one only reads the text it is sent: no
//! tools, no MCP, and no file it opens by itself.
//!
//! Both CLIs read a file named as `@path` in their input, even with every tool off. So no
//! attachment is handed over as a file, every `@` in the text is broken apart, and claude also
//! has that expansion switched off.
use crate::herdr::{list, text};
use crate::{data, proc, sources};
use regex_lite::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(5 * 60);
const CHECK: Duration = Duration::from_secs(60);
const MAX_TEXT: usize = 400_000;
/// A zero-width space: `@name` with it in between is not a file to either CLI.
const BREAK: &str = "@\u{200b}";

#[derive(Clone, Copy)]
pub enum Brain {
    Omp,
    Claude,
}

/// What an attached file is to a model.
enum Attached {
    /// Read here and sent as text.
    Text(String),
    /// A picture, by its media type: it holds no text either CLI would follow.
    Image(&'static str),
    Pdf,
    Office,
}

fn kind_of(file: &Path) -> Result<Attached, String> {
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let read = || std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()));
    Ok(match ext.as_str() {
        "pdf" => Attached::Pdf,
        "docx" | "xlsx" | "pptx" => Attached::Office,
        // By its first bytes: a text file renamed to .png must not pass as a picture.
        "png" | "jpg" | "jpeg" | "gif" | "webp" => {
            let bytes = read()?;
            let media = match bytes.as_slice() {
                [0x89, b'P', b'N', b'G', ..] => "image/png",
                [0xff, 0xd8, 0xff, ..] => "image/jpeg",
                [b'G', b'I', b'F', b'8', ..] => "image/gif",
                [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
                _ => return Err(t!("brain.notImage", file = file.display())),
            };
            Attached::Image(media)
        }
        _ => Attached::Text(String::from_utf8_lossy(&read()?).into_owned()),
    })
}

fn block(file: &Path, body: &str) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let (body, cut) = match body.char_indices().nth(MAX_TEXT) {
        Some((at, _)) => (&body[..at], format!("\n{}", t!("brain.truncated"))),
        None => (body, String::new()),
    };
    format!("\n\n<file name=\"{name}\">\n{body}{cut}\n</file>")
}

/// A program that runs outside any agent: without HERDR_* it doesn't report itself as one in the
/// pane it came from.
fn program(name: &str) -> Command {
    let mut command = Command::new(name);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("HERDR_") {
            command.env_remove(key);
        }
    }
    command
}

fn run(command: &mut Command, input: &str, limit: Duration) -> Result<proc::Output, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    proc::output(command, input.as_bytes(), limit).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => t!("error.notInstalled", command = name),
        _ => format!("{name}: {error}"),
    })
}

/// The text of a document, as omp's own reader extracts it. It runs no model.
fn extract(file: &Path) -> Result<String, String> {
    let more = Regex::new(r"\n*\[[^\[\]\n]*Use :(\d+)-? to continue\]\s*$").expect("pattern");
    let mut all = String::new();
    let mut from = None;
    loop {
        let selector = from.map_or_else(|| ":raw".to_string(), |line: u64| format!(":raw:{line}-"));
        let mut target = file.as_os_str().to_os_string();
        target.push(selector);
        let out = run(program("omp").arg("read").arg(target), "", CHECK).map_err(|why| t!("brain.noExtract", file = file.display(), why = why))?;
        if !out.ok {
            return Err(t!("brain.noExtract", file = file.display(), why = out.stderr.trim()));
        }
        let page = out.stdout.trim_end();
        let next = more.captures(page);
        all.push_str(&page[..next.as_ref().map_or(page.len(), |m| m.get(0).expect("match").start())]);
        all.push('\n');
        let line = next.and_then(|m| m[1].parse().ok());
        // Stop when nothing is left, when the reader stands still, or when the model has enough.
        if line.is_none() || line <= from || all.len() > MAX_TEXT {
            return Ok(all);
        }
        from = line;
    }
}

/// omp takes pictures as `@file` arguments; everything else is text on stdin.
fn omp_command(system: &str, images: &[&PathBuf]) -> Command {
    let mut command = program("omp");
    command.args(["-p", "--no-tools", "--no-session", "--no-skills", "--no-rules", "--no-extensions", "--no-context-files", "--no-lsp", "--no-title", "--system-prompt", system]);
    command.args(images.iter().map(|a| format!("@{}", a.display())));
    command
}

/// `--safe-mode` leaves out CLAUDE.md, hooks, skills, plugins and MCP servers. The system prompt
/// goes in a file: some installs start claude through a batch file, which takes no line breaks.
fn claude_command(system: &Path) -> Command {
    let mut command = program("claude");
    command.args(["-p", "--safe-mode", "--tools", "", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--no-chrome"]);
    command.args(["--permission-prompts", "none", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]);
    command.arg("--system-prompt-file").arg(system);
    command.env("CLAUDE_CODE_DISABLE_ATTACHMENTS", "1");
    command
}

/// The one line claude reads: a message with the text, then pictures and PDFs as their own blocks.
fn claude_message(prompt: String, files: Vec<Value>) -> String {
    let mut content = vec![json!({ "type": "text", "text": prompt })];
    content.extend(files);
    format!("{}\n", json!({ "type": "user", "message": { "role": "user", "content": content } }))
}

/// The answer in claude's last "result" line, or why there is none.
fn claude_reply(stdout: &str) -> Result<String, String> {
    let result = stdout.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find(|v| v["type"] == "result");
    let Some(result) = result else { return Err(String::new()) };
    let said = text(&result["result"]).to_string();
    if result["is_error"].as_bool() == Some(true) { Err(said) } else { Ok(said) }
}

impl Brain {
    pub fn named(choice: &str) -> Brain {
        if choice == "claude" { Brain::Claude } else { Brain::Omp }
    }

    pub fn chosen() -> Brain {
        Brain::named(&data::config().brain)
    }

    pub fn name(self) -> &'static str {
        match self {
            Brain::Omp => "omp",
            Brain::Claude => "claude",
        }
    }

    /// Installed and signed in; answers with who or what it is signed in as.
    pub fn check(self) -> Result<String, sources::Fail> {
        let args: &[&str] = match self {
            Brain::Omp => &["models", "--json"],
            Brain::Claude => &["auth", "status"],
        };
        let out = run(program(self.name()).args(args), "", CHECK)?;
        let reply: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
        let who = match self {
            // omp only lists models of the providers it holds a login or key for.
            Brain::Omp => {
                let mut providers: Vec<&str> = list(&reply["models"]).iter().map(|m| text(&m["provider"])).collect();
                providers.sort_unstable();
                providers.dedup();
                providers.join(", ")
            }
            Brain::Claude if reply["loggedIn"].as_bool() == Some(true) => text(reply["email"].as_str().map_or(&reply["authMethod"], |_| &reply["email"])).to_string(),
            Brain::Claude => String::new(),
        };
        if who.is_empty() {
            let hint = match self {
                Brain::Omp => "omp → /login",
                Brain::Claude => "claude auth login",
            };
            return Err(t!("error.login", hint = hint).into());
        }
        Ok(who)
    }

    /// Sends the text and attached files, and gives back what the model said.
    pub fn ask(self, system: &str, prompt: &str, attachments: &[PathBuf], cwd: &Path) -> Result<String, String> {
        let mut prompt = prompt.to_string();
        let mut images = Vec::new();
        let mut blocks = Vec::new();
        for file in attachments {
            let attached = kind_of(file)?;
            match (self, attached) {
                (_, Attached::Text(body)) => prompt += &block(file, &body),
                (Brain::Omp, Attached::Image(_)) => images.push(file),
                (Brain::Claude, Attached::Image(media)) => blocks.push(("image", media, file)),
                (Brain::Claude, Attached::Pdf) => blocks.push(("document", "application/pdf", file)),
                (_, Attached::Pdf | Attached::Office) => prompt += &block(file, &extract(file)?),
            }
        }
        let prompt = prompt.replace('@', BREAK);
        let system_file = cwd.join(format!(".system-{}.md", std::process::id()));
        let (mut command, input) = match self {
            Brain::Omp => (omp_command(system, &images), prompt),
            Brain::Claude => {
                let mut files = Vec::new();
                for (kind, media, file) in blocks {
                    let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
                    files.push(json!({ "type": kind, "source": { "type": "base64", "media_type": media, "data": sources::base64(&bytes) } }));
                }
                std::fs::write(&system_file, system).map_err(|e| format!("{}: {e}", system_file.display()))?;
                (claude_command(&system_file), claude_message(prompt, files))
            }
        };
        let out = run(command.current_dir(cwd), &input, TIMEOUT);
        let _ = std::fs::remove_file(&system_file);
        let out = out?;
        let reply = match self {
            Brain::Omp if out.ok => Ok(out.stdout.clone()),
            Brain::Omp => Err(String::new()),
            Brain::Claude => claude_reply(&out.stdout),
        };
        match reply {
            Ok(said) if !said.trim().is_empty() => Ok(said.trim().replace(BREAK, "@")),
            other => {
                let why = other.err().unwrap_or_default();
                let why = [why.trim(), out.stderr.trim()].into_iter().find(|w| !w.is_empty()).map(String::from);
                Err(why.unwrap_or_else(|| t!("note.noReply").into()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &Command) -> Vec<String> {
        command.get_args().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn neither_brain_gets_tools_or_a_prompt_on_its_command_line() {
        let omp = args(&omp_command("system", &[]));
        assert!(["--no-tools", "--no-extensions", "--no-context-files"].iter().all(|f| omp.iter().any(|a| a == f)));
        assert_eq!(omp.last().map(String::as_str), Some("system"));
        let claude = claude_command(Path::new("system"));
        let flags = args(&claude);
        assert_eq!(flags[flags.iter().position(|a| a == "--tools").unwrap() + 1], "");
        assert!(["--safe-mode", "--strict-mcp-config"].iter().all(|f| flags.iter().any(|a| a == f)));
        assert_eq!(flags.last().map(String::as_str), Some("system"));
        assert!(claude.get_envs().any(|(k, v)| k == "CLAUDE_CODE_DISABLE_ATTACHMENTS" && v.is_some()));
    }

    #[test]
    fn a_text_file_cannot_pose_as_a_picture() {
        let file = std::env::temp_dir().join(format!("hme-brain-{}.png", std::process::id()));
        std::fs::write(&file, "see @secret").unwrap();
        assert!(kind_of(&file).is_err());
        std::fs::write(&file, b"\x89PNG\r\n").unwrap();
        assert!(matches!(kind_of(&file), Ok(Attached::Image("image/png"))));
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn reads_the_last_result_claude_prints() {
        let ok = "{\"type\":\"system\"}\n{\"type\":\"result\",\"is_error\":false,\"result\":\"halo\"}\n";
        assert_eq!(claude_reply(ok), Ok("halo".into()));
        assert_eq!(claude_reply("{\"type\":\"result\",\"is_error\":true,\"result\":\"Not logged in\"}"), Err("Not logged in".into()));
        assert_eq!(claude_reply("garbage"), Err(String::new()));
    }
}
