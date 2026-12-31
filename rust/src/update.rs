//! Looking for a newer release on GitHub, and installing it when the person asks. Releases are
//! read over HTTPS without a sign-in, and nothing downloaded runs before its SHA-256 matches the
//! one published beside it. What the last look found is in update.json.
use crate::{data, proc, time};
use serde_json::{Value, json};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const RELEASES: &str = "https://github.com/sandikoprastyo/herdr-middle-earth-tui/releases";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const DAY_MS: i64 = 86_400_000;

/// "1.2.3" or "v1.2.3". Anything else, a pre-release included, is no version to us.
fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|part| part.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

fn newer(latest: &str, than: &str) -> bool {
    matches!((version(latest), version(than)), (Some(latest), Some(than)) if latest > than)
}

fn file(dir: &Path) -> PathBuf {
    dir.join("update.json")
}

fn saved(dir: &Path) -> Value {
    data::read_json(&file(dir)).filter(Value::is_object).unwrap_or_else(|| json!({}))
}

fn save(dir: &Path, key: &str, value: Value) {
    let mut all = saved(dir);
    all[key] = value;
    // Only a memory: a folder that can't be written means looking again next time.
    let _ = std::fs::create_dir_all(dir).and_then(|()| data::write_atomic(&file(dir), all.to_string()));
}

/// The release newer than this program that the last look found.
pub fn available(dir: &Path) -> Option<String> {
    saved(dir)["latest"].as_str().filter(|latest| newer(latest, CURRENT)).map(String::from)
}

/// True once a day, and notes that the look is taken, so other menus don't repeat it.
pub fn due(dir: &Path, now: i64) -> bool {
    // A time ahead of the clock means the clock was set back.
    let due = saved(dir)["checked"].as_i64().is_none_or(|at| at > now || now - at >= DAY_MS);
    if due {
        save(dir, "checked", json!(now));
    }
    due
}

/// Why the last install failed, told once.
pub fn take_failure(dir: &Path) -> Option<String> {
    let why = saved(dir)["failed"].as_str().filter(|why| !why.is_empty())?.to_string();
    save(dir, "failed", json!(""));
    Some(why)
}

/// curl.exe of Windows, over HTTPS only and without the person's .curlrc. Returns what it printed.
fn curl(args: &[&str], url: &str, to: &Path) -> Result<String, String> {
    let mut command = proc::command("curl");
    command.args(["-q", "-fsSL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15", "--max-time", "300"]);
    command.args(args).arg("-o").arg(to).arg(url);
    let out = proc::output(&mut command, b"", Duration::from_secs(310)).map_err(|e| format!("curl: {e}"))?;
    if out.ok { Ok(out.stdout) } else if out.timed_out { Err("curl: timed out".into()) } else { Err(out.stderr.trim().to_string()) }
}

pub fn fetch(url: &str, to: &Path) -> Result<(), String> {
    curl(&["--max-filesize", "104857600"], url, to).map(drop)
}

/// Where `url` ends up after its redirects, without fetching the page.
pub fn redirect(url: &str) -> Result<String, String> {
    curl(&["-I", "--max-time", "20", "-w", "%{url_effective}"], url, Path::new("NUL"))
}

/// Asks which release is the latest, remembers it, and returns it when it is newer than this one.
pub fn check(dir: &Path, redirect: impl Fn(&str) -> Result<String, String>) -> Result<Option<String>, String> {
    // /releases/latest leads to /releases/tag/v1.2.3; the API would count against a rate limit.
    let end = redirect(&format!("{RELEASES}/latest"))?;
    let latest = end.trim().rsplit_once("/tag/v").map(|(_, latest)| latest).filter(|latest| version(latest).is_some());
    let latest = latest.ok_or_else(|| t!("update.noRelease").to_string())?;
    save(dir, "latest", json!(latest));
    save(dir, "checked", json!(time::now_ms()));
    Ok(newer(latest, CURRENT).then(|| latest.to_string()))
}

#[link(name = "bcrypt")]
unsafe extern "system" {
    fn BCryptHash(algorithm: *mut c_void, secret: *mut u8, secret_len: u32, input: *const u8, input_len: u32, output: *mut u8, output_len: u32) -> i32;
}

fn sha256(bytes: &[u8]) -> Option<String> {
    // BCRYPT_SHA256_ALG_HANDLE, a handle that needs no opening.
    let algorithm = 0x41 as *mut c_void;
    let length = u32::try_from(bytes.len()).ok()?;
    let mut hash = [0u8; 32];
    // SAFETY: both buffers are as long as said, and there is no secret.
    let status = unsafe { BCryptHash(algorithm, std::ptr::null_mut(), 0, bytes.as_ptr(), length, hash.as_mut_ptr(), 32) };
    (status == 0).then(|| hash.iter().map(|b| format!("{b:02x}")).collect())
}

/// `sums` is a `<hash>  hme-tui.exe` line.
fn verify(exe: &Path, sums: &Path) -> Result<(), String> {
    let sums = data::read_lossy(sums).map_err(|e| e.to_string())?;
    let expected = sums.trim_start_matches('\u{feff}').split_whitespace().next().unwrap_or_default();
    let bytes = std::fs::read(exe).map_err(|e| e.to_string())?;
    match sha256(&bytes) {
        Some(found) if found.eq_ignore_ascii_case(expected) => Ok(()),
        _ => Err(t!("update.badHash").into()),
    }
}

/// Downloads release `latest` into `dir` and returns the program, verified. On any failure
/// nothing is left behind.
pub fn download(latest: &str, dir: &Path, fetch: impl Fn(&str, &Path) -> Result<(), String>) -> Result<PathBuf, String> {
    // Never a downgrade.
    if !newer(latest, CURRENT) {
        return Err(t!("update.latest", version = CURRENT));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // One name per menu: two that update at once don't write into each other's file.
    let exe = dir.join(format!("hme-tui-{}.exe", std::process::id()));
    let sums = exe.with_extension("exe.sha256");
    let from = format!("{RELEASES}/download/v{latest}/hme-tui.exe");
    let done = fetch(&from, &exe).and_then(|()| fetch(&format!("{from}.sha256"), &sums)).and_then(|()| verify(&exe, &sums));
    let _ = std::fs::remove_file(&sums);
    if done.is_err() {
        let _ = std::fs::remove_file(&exe);
    }
    done.map(|()| exe)
}

/// Hands the downloaded program to `hme-tui apply-update`, outside this pane: the installer
/// closes every menu, and must not go with them.
pub fn start(exe: &Path) -> Result<(), String> {
    proc::detach_outside(&["apply-update", &exe.to_string_lossy()]).map_err(|e| e.to_string())
}

/// `hme-tui apply-update <exe>`: runs the downloaded program's installer and keeps why it failed.
pub fn apply(exe: &Path) -> Result<(), String> {
    apply_in(&data::dir(), exe)
}

fn apply_in(dir: &Path, exe: &Path) -> Result<(), String> {
    // No lock here: the installer takes its own, which also covers one run by hand.
    let done = match proc::output(Command::new(exe).arg("install"), b"", Duration::from_secs(600)) {
        Ok(out) if out.ok => Ok(()),
        Ok(out) if out.timed_out => Err("install: timed out".to_string()),
        Ok(out) => Err(out.stderr.trim().to_string()),
        Err(error) => Err(format!("{}: {error}", exe.display())),
    };
    let _ = std::fs::remove_file(exe);
    if let Err(why) = &done {
        save(dir, "failed", json!(why));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hme-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn empty(dir: &Path) -> bool {
        std::fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none())
    }

    fn release(version: &str) -> impl Fn(&str) -> Result<String, String> {
        move |_| Ok(format!("{RELEASES}/tag/v{version}\n"))
    }

    #[test]
    fn only_a_newer_release_is_offered() {
        let dir = folder("versions");
        let [major, minor, patch] = version(CURRENT).unwrap();
        let next = format!("{major}.{}.0", minor + 1);
        assert_eq!(check(&dir, release(&next)).unwrap().as_deref(), Some(next.as_str()));
        assert_eq!(available(&dir).as_deref(), Some(next.as_str()));
        for old in [CURRENT.to_string(), format!("{major}.{}.{patch}", minor - 1), "0.99.99".into()] {
            assert_eq!(check(&dir, release(&old)).unwrap(), None, "{old}");
            assert_eq!(available(&dir), None, "{old}");
            assert!(download(&old, &dir, |_, _| panic!("{old} was fetched")).is_err());
        }
        // By number, not by letter; and no release, or one that is no version, is an error.
        assert!(newer("1.10.0", "1.9.9") && !newer("2.0.0-rc1", "1.0.0") && !newer("2.0", "1.0.0"));
        assert!(check(&dir, |_| Ok(RELEASES.to_string())).is_err());
        assert!(check(&dir, |_| Err("404".into())).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_download_is_kept_only_when_its_hash_matches() {
        let dir = folder("download");
        let serve = |sum: String| {
            move |url: &str, to: &Path| {
                let body = if url.ends_with(".sha256") { format!("{sum}  hme-tui.exe\r\n") } else { "abc".into() };
                std::fs::write(to, body).map_err(|e| e.to_string())
            }
        };
        let exe = download("999.0.0", &dir, serve(ABC.to_uppercase())).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"abc");
        std::fs::remove_file(exe).unwrap();
        for wrong in [ABC.replace('b', "c"), String::new()] {
            assert_eq!(download("999.0.0", &dir, serve(wrong)).unwrap_err(), t!("update.badHash"));
            assert!(empty(&dir), "nothing to run is left");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_download_leaves_nothing() {
        let dir = folder("failed");
        for broken in [".exe", ".sha256"] {
            let got = download("999.0.0", &dir, |url, to| {
                std::fs::write(to, "half").unwrap();
                if url.ends_with(broken) { Err("connection reset".into()) } else { Ok(()) }
            });
            assert_eq!(got.unwrap_err(), "connection reset", "{broken}");
            assert!(empty(&dir), "{broken}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_failed_apply_is_kept_even_when_the_old_lock_cannot_be_opened() {
        let dir = folder("apply");
        std::fs::create_dir_all(dir.join("update.lock")).unwrap();
        assert!(apply_in(&dir, &dir.join("no-such.exe")).is_err());
        assert!(take_failure(&dir).is_some_and(|why| why.contains("no-such.exe")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn looks_once_a_day_and_tells_a_failure_once() {
        let dir = folder("daily");
        let now = 10 * DAY_MS;
        assert!(due(&dir, now) && !due(&dir, now) && !due(&dir, now + DAY_MS - 1));
        assert!(due(&dir, now + DAY_MS));
        assert!(due(&dir, now), "the clock went back");
        save(&dir, "failed", json!("disk full"));
        assert_eq!(take_failure(&dir).as_deref(), Some("disk full"));
        assert_eq!(take_failure(&dir), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
