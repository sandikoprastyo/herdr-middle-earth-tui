//! The built program against a stand-in Herdr and omp, both batch files, in a sandbox profile.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const EXE: &str = env!("CARGO_BIN_EXE_hme-tui");

struct Sandbox(PathBuf);

impl Sandbox {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("hme-e2e-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["bin", "appdata/herdr/middle-earth", "appdata/herdr/middle-earth/inbox", "profile", "repo"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        Sandbox(dir)
    }

    fn data(&self) -> PathBuf {
        self.0.join("appdata/herdr/middle-earth")
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let file = self.0.join(name);
        std::fs::write(&file, text).unwrap();
        file
    }

    fn command(&self, args: &[&str]) -> Command {
        let windows = std::env::var("SystemRoot").unwrap();
        let mut command = Command::new(EXE);
        command
            .args(args)
            .env("APPDATA", self.0.join("appdata"))
            .env("LOCALAPPDATA", self.0.join("appdata"))
            .env("USERPROFILE", self.0.join("profile"))
            .env("PATH", format!(r"{};{windows}\System32;{}", self.0.join("bin").display(), git_dir()))
            .env("HERDR_BIN_PATH", self.0.join("bin/herdr.cmd"))
            .env_remove("HERDR_SOCKET_PATH")
            .stdin(Stdio::null());
        command
    }

    /// A session log in which the agent edited a file and then said `report`.
    fn session(&self, report: &str) -> PathBuf {
        let repo = self.0.join("repo").display().to_string().replace('\\', "\\\\");
        let user = format!(r#"{{"type":"user","timestamp":"2026-01-01T01:00:00Z","cwd":"{repo}","message":{{"role":"user","content":"fix it"}}}}"#);
        let answer = format!(
            r#"{{"type":"message","timestamp":"2026-01-01T01:05:00Z","message":{{"role":"assistant","content":[{{"type":"text","text":"{report}"}},{{"type":"toolCall","name":"write","arguments":{{"path":"a.txt"}}}}]}}}}"#
        );
        self.write("session.jsonl", &format!("{user}\n{answer}\n"))
    }

    fn notes(&self) -> usize {
        std::fs::read_dir(self.data().join("inbox")).map_or(0, |d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "md")).count())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_status_line_killed_halfway_asks_for_a_second_look_once() {
    let sandbox = Sandbox::new("killed");
    let session = sandbox.session("done").display().to_string().replace('\\', "\\\\");
    sandbox.write(
        "agents.json",
        &format!(
            r#"{{"result":{{"agents":[{{"pane_id":"w1:p1","terminal_id":"t1","workspace_id":"w1","agent":"omp","agent_status":"done","agent_session":{{"kind":"path","value":"{session}"}}}}]}}}}"#
        ),
    );
    // Reading the pane hangs, which is where Herdr's time limit struck. It hangs until released,
    // so the note has to come while it does, however slow the machine is.
    sandbox.write(
        "bin/herdr.cmd",
        "@echo off\r\nif \"%1\"==\"agent\" type \"%~dp0..\\agents.json\"\r\nif \"%1\"==\"workspace\" echo {\"result\":{\"workspaces\":[]}}\r\nif not \"%1 %2\"==\"pane read\" exit /b\r\n:hang\r\nif exist \"%~dp0..\\release\" exit /b\r\nping -n 2 127.0.0.1 >nul\r\ngoto hang\r\n",
    );
    let data = sandbox.data();
    std::fs::write(data.join("config.json"), r#"{"secondEye":true,"notify":false,"autoReport":false}"#).unwrap();
    std::fs::write(data.join("usage.json"), r#"{"at":99999999999999,"text":""}"#).unwrap();
    let working = session;
    let state = format!(r#"{{"cast":{{"{working}":{{"hero":"Boromir","terminal":"t1","status":"working","since":1}}}}}}"#);
    std::fs::write(data.join("state.json"), state).unwrap();

    for run in 1..=2 {
        let mut child = sandbox.command(&["status"]).stdout(Stdio::null()).stderr(std::fs::File::create(sandbox.0.join("status.err")).unwrap()).spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        while sandbox.notes() == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        // Long enough for a second note to show up in the second run.
        std::thread::sleep(Duration::from_millis(1500));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(sandbox.notes(), 1, "after run {run}: {} {}", read(&sandbox.0.join("status.err")), read(&data.join("state.json")));
    }
    let state = std::fs::read_to_string(data.join("state.json")).unwrap();
    assert!(state.contains(r#""status":"done""#), "{state}");
    // Let the stand-ins end so the sandbox can be removed.
    sandbox.write("release", "");
    std::thread::sleep(Duration::from_secs(5));
}

#[test]
fn the_second_look_keeps_a_token_from_the_model() {
    let sandbox = Sandbox::new("eye");
    // Put together here so this file holds nothing shaped like a real token.
    let token = format!("ghp_{}", "A1".repeat(18));
    let session = sandbox.session(&format!("the token is {token}"));
    // A batch shim, as npm installs one.
    sandbox.write("bin/omp.cmd", "@echo off\r\n\"%SystemRoot%\\System32\\findstr.exe\" \"^\" > \"%~dp0..\\asked.txt\"\r\necho looks fine\r\n");
    std::fs::write(sandbox.data().join("config.json"), r#"{"brain":"omp"}"#).unwrap();
    let note = sandbox.write("note.md", &format!("\n## Lu — 01/01\nLook\nSession: {}\n", session.display()));
    let done = sandbox.command(&["eye", &note.display().to_string()]).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let asked = read(&sandbox.0.join("asked.txt"));
    assert!(!asked.is_empty(), "the model was not asked: {} {}", read(&note), read(&note.with_extension("md.err")));
    assert!(!asked.contains(&token), "{asked}");
    assert!(read(&note).contains("looks fine"));
}

/// The folder of the machine's own git.
fn git_dir() -> String {
    let found = Command::new("where").arg("git").output().unwrap();
    let first = String::from_utf8_lossy(&found.stdout).lines().next().unwrap().to_string();
    Path::new(&first).parent().unwrap().display().to_string()
}

fn read(file: &Path) -> String {
    std::fs::read_to_string(file).unwrap_or_default()
}
