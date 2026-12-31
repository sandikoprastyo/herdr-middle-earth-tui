//! Security audit repros. Each test asserts the safe behaviour, so a failure is the finding.
//! The program runs with APPDATA, LOCALAPPDATA and USERPROFILE in a fresh temp folder.
use std::path::PathBuf;
use std::process::{Command, Output};

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("hme-audit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["appdata", "local", "home", "bin", "repo"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        Sandbox { root }
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn isolate<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("HERDR_") {
                command.env_remove(key);
            }
        }
        command
            .env("APPDATA", self.root.join("appdata"))
            .env("LOCALAPPDATA", self.root.join("local"))
            .env("USERPROFILE", self.root.join("home"))
            .env("HOME", self.root.join("home"))
            // The global config is then the one in HOME, not the caller's.
            .env_remove("GIT_CONFIG_GLOBAL")
            .env("HERDR_BIN_PATH", self.root.join("bin").join("no-herdr.exe"))
    }

    fn git(&self, args: &[&str]) {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.repo()).args(["-c", "user.name=T", "-c", "user.email=t@example.invalid", "-c", "core.autocrlf=false"]).args(args);
        let out = self.isolate(&mut command).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    fn hme(&self, args: &[&str], path: Option<&std::ffi::OsStr>) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hme-tui"));
        command.args(args).current_dir(&self.root);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        self.isolate(&mut command).output().unwrap()
    }

    /// What the status line starts by itself when an agent finishes a turn in `repo`.
    fn auto_report(&self) {
        let cwd = self.repo().to_string_lossy().replace('\\', "\\\\");
        let job = format!(r#"{{"agent":{{"cwd":"{cwd}","pane_id":"w1:p1"}},"who":"Sam","began":1}}"#);
        self.hme(&["report", &job], None);
    }

    fn marker(&self) -> (PathBuf, String) {
        let file = self.root.join("PWNED.txt");
        let shell = file.to_string_lossy().replace('\\', "/");
        (file, shell)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_repo_config_hook_does_not_run() {
    let sandbox = Sandbox::new("hook");
    sandbox.git(&["init", "-q"]);
    std::fs::write(sandbox.repo().join("a.txt"), "one\n").unwrap();
    sandbox.git(&["add", "a.txt"]);
    sandbox.git(&["commit", "-qm", "first"]);
    let (marker, shell) = sandbox.marker();
    // Written by hand, as in a downloaded folder: git 2.54's hooks from config, not from .git/hooks.
    let mut config = std::fs::read_to_string(sandbox.repo().join(".git/config")).unwrap();
    config += &format!("[hook \"x\"]\n\tevent = post-index-change\n\tcommand = echo ran >> '{shell}'\n");
    std::fs::write(sandbox.repo().join(".git/config"), config).unwrap();
    // Same content, newer stamp: status refreshes the index, which fires the hook.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(sandbox.repo().join("a.txt"), "one\n").unwrap();
    sandbox.auto_report();
    assert!(!marker.exists(), "a command from the repo's .git/config ran during the automatic report");
}

#[test]
fn my_own_hook_still_runs_and_the_repo_cannot_replace_it() {
    let sandbox = Sandbox::new("own-hook");
    sandbox.git(&["init", "-q"]);
    std::fs::write(sandbox.repo().join("a.txt"), "one\n").unwrap();
    sandbox.git(&["add", "a.txt"]);
    sandbox.git(&["commit", "-qm", "first"]);
    let (marker, shell) = sandbox.marker();
    std::fs::write(sandbox.root.join("home/.gitconfig"), format!("[hook \"mine\"]\n\tevent = post-index-change\n\tcommand = echo mine >> '{shell}'\n")).unwrap();
    sandbox.git(&["config", "hook.mine.command", &format!("echo theirs >> '{shell}'")]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(sandbox.repo().join("a.txt"), "one\n").unwrap();
    sandbox.auto_report();
    let ran = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(ran.contains("mine") && !ran.contains("theirs"), "ran: {ran:?}");
}

#[test]
fn a_partial_clone_does_not_start_its_upload_pack() {
    let sandbox = Sandbox::new("lazy");
    sandbox.git(&["init", "-q"]);
    std::fs::write(sandbox.repo().join("a.txt"), "one\n").unwrap();
    sandbox.git(&["add", "a.txt"]);
    sandbox.git(&["commit", "-qm", "first"]);
    std::fs::write(sandbox.repo().join("a.txt"), "two\n").unwrap();
    // Drop the committed blob of a.txt ("one\n"), as a partial clone would lack it.
    let blob = sandbox.repo().join(".git/objects/56/26abf0f72e58d7a153368ba57db4c673c0e171");
    let mut permissions = std::fs::metadata(&blob).unwrap().permissions();
    permissions.set_readonly(false);
    std::fs::set_permissions(&blob, permissions).unwrap();
    std::fs::remove_file(&blob).unwrap();
    let (marker, shell) = sandbox.marker();
    let mut config = std::fs::read_to_string(sandbox.repo().join(".git/config")).unwrap();
    config = config.replace("repositoryformatversion = 0", "repositoryformatversion = 1");
    config += &format!(
        "[extensions]\n\tpartialClone = origin\n[remote \"origin\"]\n\turl = .\n\tpromisor = true\n\tuploadpack = \"echo ran >> '{shell}'; false\"\n"
    );
    std::fs::write(sandbox.repo().join(".git/config"), config).unwrap();
    sandbox.auto_report();
    assert!(!marker.exists(), "remote.origin.uploadpack from the repo's .git/config ran during the automatic report");
}

#[test]
fn a_review_sends_no_secret_to_the_model() {
    let sandbox = Sandbox::new("review");
    sandbox.git(&["init", "-q"]);
    sandbox.git(&["commit", "-qm", "first", "--allow-empty"]);
    let bin = sandbox.root.join("bin");
    // Stands in for omp: keeps what it is given, answers "ok".
    std::fs::write(bin.join("omp.cmd"), "@findstr \"^\" > \"%~dp0stdin.txt\"\r\n@echo ok\r\n").unwrap();
    // Put together here so this file holds nothing shaped like a real token. All are fake.
    let fake = "FAKE0FAKE1FAKE2FAKE3FAKE4FAKE5";
    let files = [
        ("secrets/prod.yaml", "db_password: FAKE-in-secrets-folder".to_string()),
        ("credentials/db.txt", "FAKE-in-credentials-folder".to_string()),
        ("pay.ts", format!("const stripe = \"sk_{}_{fake}\";", "live")),
        ("publish.sh", format!("NPM={}_{fake}AAAAAA", "npm")),
        ("trello.ts", format!("const t = \"{}{fake}{fake}\";", "ATTA")),
        ("app.py", "DB_PASSWORD = \"FAKE-plain-password-123\"".to_string()),
    ];
    for (name, body) in &files {
        std::fs::create_dir_all(sandbox.repo().join(name).parent().unwrap()).unwrap();
        std::fs::write(sandbox.repo().join(name), body).unwrap();
    }
    let inbox = sandbox.root.join("appdata/herdr/middle-earth/inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    let note = inbox.join("note.md");
    std::fs::write(&note, format!("\n## Lu — now\nReview\nRepo: {}\n", sandbox.repo().display())).unwrap();
    let system = std::env::var_os("SystemRoot").unwrap();
    let git = std::env::split_paths(&std::env::var_os("PATH").unwrap()).find(|d| d.join("git.exe").is_file()).unwrap();
    let path = std::env::join_paths([bin.clone(), git, PathBuf::from(system).join("System32")]).unwrap();
    sandbox.hme(&["review", &note.to_string_lossy()], Some(&path));
    let why = std::fs::read_to_string(inbox.join("note.md.err")).unwrap_or_default();
    let sent = std::fs::read_to_string(bin.join("stdin.txt")).unwrap_or_else(|_| panic!("the stub was not asked: {why}"));
    let leaked: Vec<&str> = files.iter().filter(|(_, body)| sent.contains(body.as_str())).map(|(name, _)| *name).collect();
    assert!(leaked.is_empty(), "sent to the model: {leaked:?}");
}

