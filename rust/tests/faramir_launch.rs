//! `hme-tui faramir` against a stand-in Herdr, a batch file, in a sandbox profile.
use std::process::{Command, Stdio};

#[test]
fn the_agent_starts_in_the_pane_of_the_new_tab() {
    let root = std::env::temp_dir().join(format!("hme-faramir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // `herdr tab create` answers as Herdr does, under "result"; the arguments of `agent start` are kept.
    std::fs::write(
        bin.join("herdr.cmd"),
        "@echo off\r\nif \"%1\"==\"tab\" echo {\"result\":{\"root_pane\":{\"pane_id\":\"w1:p9\"}}}\r\nif \"%1\"==\"agent\" echo %* > \"%~dp0started.txt\"\r\n",
    )
    .unwrap();
    let windows = std::env::var("SystemRoot").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_hme-tui"))
        .args(["faramir", "opencode"])
        .env("APPDATA", root.join("appdata"))
        .env("USERPROFILE", root.join("profile"))
        .env("PATH", format!(r"{};{windows}\System32", bin.display()))
        .env("HERDR_BIN_PATH", bin.join("herdr.cmd"))
        .env_remove("HERDR_SOCKET_PATH")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let started = std::fs::read_to_string(bin.join("started.txt")).unwrap_or_default();
    let _ = std::fs::remove_dir_all(&root);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let reply: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["pane"], "w1:p9");
    assert!(started.contains("--pane w1:p9"), "{started}");
}
