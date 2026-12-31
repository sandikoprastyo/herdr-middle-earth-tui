//! "Ready to merge": worktrees holding commits their repo's main branch lacks, whether merging
//! would conflict, and the merge itself once confirmed. Looking never touches a working tree
//! (`git merge-tree`), and nothing here pushes, forces, resets or removes anything.
use crate::{proc, work};
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

#[derive(Clone)]
pub struct Candidate {
    pub repo: String,
    /// The worktree holding the commits.
    pub path: String,
    pub branch: String,
    pub base: String,
    /// The commit that was looked at, and the only one that may be merged.
    pub tip: String,
    pub commits: u64,
    pub conflicts: Vec<String>,
    /// The worktree with the main branch checked out.
    pub target: Option<String>,
    /// Why merging is not offered, conflicts aside.
    pub blocked: Option<String>,
}

impl Candidate {
    pub fn mergeable(&self) -> bool {
        self.conflicts.is_empty() && self.blocked.is_none()
    }
}

struct Worktree {
    path: String,
    head: String,
    /// Empty when the head is detached.
    branch: String,
}

/// `git worktree list --porcelain`; a bare or vanished one is left out.
fn worktrees(repo: &str) -> Result<Vec<Worktree>, String> {
    let text = work::git(repo, &["worktree", "list", "--porcelain"])?;
    Ok(text
        .replace('\r', "")
        .split("\n\n")
        .filter_map(|block| {
            let value = |key: &str| block.lines().find_map(|l| l.strip_prefix(key));
            let path = value("worktree ")?;
            let branch = value("branch refs/heads/").unwrap_or("");
            Path::new(path).is_dir().then_some(())?;
            Some(Worktree { path: path.into(), head: value("HEAD ")?.into(), branch: branch.into() })
        })
        .collect())
}

fn has_branch(repo: &str, name: &str) -> bool {
    work::git(repo, &["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")]).is_ok()
}

/// The branch others are merged into: what the remote calls its default, else main or master.
fn base_of(repo: &str) -> Option<String> {
    let remote = work::git(repo, &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"]).ok();
    let remote = remote.as_deref().and_then(|r| r.strip_prefix("origin/"));
    remote.into_iter().chain(["main", "master"]).find(|name| has_branch(repo, name)).map(String::from)
}

/// The files a merge of `tip` into `base` would conflict on. Nothing is checked out.
fn conflicts(repo: &str, base: &str, tip: &str) -> Result<Vec<String>, String> {
    // A merge driver set in the repo is a program of its choosing: it "fails", as a conflict.
    let drivers = work::git(repo, &["config", "--name-only", "--get-regexp", r"^merge\..*\.driver$"]).unwrap_or_default();
    let off: Vec<String> = drivers.lines().map(|name| format!("{name}=false")).collect();
    let base = format!("refs/heads/{base}");
    let mut args: Vec<&str> = off.iter().flat_map(|o| ["-c", o.as_str()]).collect();
    args.extend(["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z", &base, tip]);
    let out = proc::output(&mut work::git_command(repo, &args)?, b"", Duration::from_secs(120)).map_err(|e| format!("git: {e}"))?;
    // The tree it built comes first; an exit of 1 with a tree means conflicts.
    let mut fields = out.stdout.split('\0').filter(|f| !f.trim().is_empty());
    if fields.next().is_none() {
        return Err(out.stderr.trim().to_string());
    }
    let files: Vec<String> = fields.map(String::from).collect();
    Ok(if out.ok { Vec::new() } else if files.is_empty() { vec!["?".into()] } else { files })
}

fn clean(repo: &str) -> Result<bool, String> {
    Ok(work::git(repo, &["status", "--porcelain"])?.is_empty())
}

/// Whether a merge, cherry-pick, revert or rebase is unfinished there. `status` can be clean in
/// the middle of one.
fn unfinished(repo: &str) -> Result<bool, String> {
    let dir = work::git(repo, &["rev-parse", "--absolute-git-dir"])?;
    Ok(["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "rebase-merge", "rebase-apply"].iter().any(|name| Path::new(&dir).join(name).exists()))
}

/// Why `tip` may not go into `target` right now.
fn blocker(source: &str, target: &str, tip: &str) -> Result<Option<String>, String> {
    if unfinished(target)? {
        return Ok(Some(t!("merge.unfinished", path = target)));
    }
    if !clean(target)? {
        return Ok(Some(t!("merge.dirtyTarget", path = target)));
    }
    if !clean(source)? {
        return Ok(Some(t!("merge.dirtySource", path = source)));
    }
    // git overwrites an ignored file when a merge brings one of that name. One the target tracks
    // too (added on both sides) is git's to merge.
    let added = work::git(target, &["diff", "--name-only", "-z", "--no-renames", "--diff-filter=A", &format!("HEAD...{tip}"), "--"])?;
    let there: Vec<&str> = added.split('\0').filter(|f| !f.is_empty() && Path::new(target).join(f).symlink_metadata().is_ok()).collect();
    if there.is_empty() {
        return Ok(None);
    }
    let tracked = work::git(target, &["ls-files", "-z"])?;
    let tracked: HashSet<&str> = tracked.split('\0').collect();
    Ok(there.into_iter().find(|f| !tracked.contains(f)).map(|file| t!("merge.overwrites", file = file)))
}

fn candidates(repo: &str, name: &str) -> Result<Vec<Candidate>, String> {
    let trees = worktrees(repo)?;
    let Some(base) = base_of(repo) else { return Ok(Vec::new()) };
    let target = trees.iter().find(|w| w.branch == base).map(|w| w.path.clone());
    let mut out = Vec::new();
    for tree in trees.iter().filter(|w| w.branch != base) {
        let range = format!("refs/heads/{base}..{}", tree.head);
        // Fails for a branch with no commit yet.
        let commits: u64 = work::git(&tree.path, &["rev-list", "--count", &range, "--"]).ok().and_then(|n| n.parse().ok()).unwrap_or(0);
        if commits == 0 {
            continue;
        }
        let branch = if tree.branch.is_empty() { tree.head.chars().take(8).collect() } else { tree.branch.clone() };
        let mut candidate = Candidate {
            repo: name.into(),
            path: tree.path.clone(),
            branch,
            base: base.clone(),
            tip: tree.head.clone(),
            commits,
            conflicts: Vec::new(),
            target: target.clone(),
            blocked: None,
        };
        match conflicts(repo, &base, &tree.head) {
            Ok(files) => candidate.conflicts = files,
            Err(error) => candidate.blocked = Some(error),
        }
        if candidate.mergeable() {
            candidate.blocked = match &target {
                None => Some(t!("merge.noTarget", base = base)),
                Some(target) => blocker(&tree.path, target, &tree.head).unwrap_or_else(Some),
            };
        }
        out.push(candidate);
    }
    Ok(out)
}

/// Every candidate of the repos, each repository once however many of its worktrees were found.
pub fn list(repos: &[String]) -> Vec<Candidate> {
    let mut seen = Vec::new();
    let mut out = Vec::new();
    for repo in repos {
        let Ok(common) = work::git(repo, &["rev-parse", "--path-format=absolute", "--git-common-dir"]) else { continue };
        if seen.contains(&common) {
            continue;
        }
        // Named after the folder that holds .git, whichever worktree led here.
        let name = Path::new(&common).parent().and_then(Path::file_name).map_or_else(|| work::repo_name(repo), |n| n.to_string_lossy().into_owned());
        seen.push(common);
        out.extend(candidates(repo, &name).unwrap_or_default());
    }
    out
}

/// Merges the looked-at commit, after checking again that all still holds.
pub fn run(c: &Candidate) -> Result<String, String> {
    let trees = worktrees(&c.path)?;
    let target = trees.iter().find(|w| w.branch == c.base).map(|w| w.path.as_str()).ok_or_else(|| t!("merge.noTarget", base = c.base))?;
    if !trees.iter().any(|w| w.path == c.path && w.head == c.tip) || Some(target) != c.target.as_deref() {
        return Err(t!("merge.moved").into());
    }
    if !conflicts(target, &c.base, &c.tip)?.is_empty() {
        return Err(t!("merge.moved").into());
    }
    if let Some(why) = blocker(&c.path, target, &c.tip)? {
        return Err(why);
    }
    let message = format!("Merge branch '{}' into {}", c.branch, c.base);
    if let Err(error) = work::git(target, &["merge", "--no-edit", "--no-autostash", "-m", &message, &c.tip]) {
        // Only a merge this call left halfway is undone: none was open before it, and one the
        // user started since then merges another commit.
        if work::git(target, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok_and(|head| head == c.tip) {
            work::git(target, &["merge", "--abort"])?;
        }
        return Err(error);
    }
    Ok(t!("merge.done", branch = c.branch, base = c.base))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    fn git(repo: &Path, args: &[&str]) -> String {
        let out = Command::new("git").arg("-C").arg(repo).args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn commit(repo: &Path, file: &str, body: &str) {
        std::fs::write(repo.join(file), body).unwrap();
        git(repo, &["add", "-f", file]);
        git(repo, &["commit", "-qm", file]);
    }

    /// A repo on main with a worktree per branch name, in a fresh temp folder.
    fn scratch(tag: &str, branches: &[&str]) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("hme-merge-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let main = dir.join("repo");
        std::fs::create_dir_all(&main).unwrap();
        git(&main, &["init", "-q", "-b", "main"]);
        for (key, value) in [("user.name", "T"), ("user.email", "t@example.invalid"), ("core.autocrlf", "false")] {
            git(&main, &["config", key, value]);
        }
        commit(&main, "a.txt", "one\n");
        for branch in branches {
            git(&main, &["worktree", "add", "-q", "-b", branch, &format!("../{branch}")]);
        }
        (dir, main)
    }

    fn found(main: &Path) -> Vec<Candidate> {
        list(&[main.to_string_lossy().into_owned()])
    }

    #[test]
    fn merges_a_clean_branch_and_keeps_it() {
        let (dir, main) = scratch("clean", &["feat", "idle"]);
        commit(&dir.join("feat"), "b.txt", "new\n");
        commit(&main, "c.txt", "meanwhile\n");
        // Found once, though both of its folders are given.
        let both = list(&[main.to_string_lossy().into_owned(), dir.join("feat").to_string_lossy().into_owned()]);
        assert_eq!(both.len(), 1, "a branch with nothing new is left out");
        let c = &both[0];
        assert_eq!((c.repo.as_str(), c.branch.as_str(), c.base.as_str(), c.commits), ("repo", "feat", "main", 1));
        assert!(c.mergeable(), "{:?} {:?}", c.conflicts, c.blocked);
        assert!(!main.join("b.txt").exists(), "looking changes nothing");
        run(c).unwrap();
        assert!(main.join("b.txt").exists() && dir.join("feat").exists());
        assert_eq!(git(&main, &["branch", "--list", "feat"]).trim_start_matches(['+', ' ']), "feat");
        assert!(found(&main).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_conflict_names_its_files_and_is_never_merged() {
        let (dir, main) = scratch("conflict", &["feat"]);
        commit(&dir.join("feat"), "a.txt", "theirs\n");
        commit(&main, "a.txt", "ours\n");
        let before = git(&main, &["rev-parse", "HEAD"]);
        let c = found(&main).remove(0);
        assert_eq!(c.conflicts, ["a.txt"]);
        assert!(!c.mergeable() && run(&c).is_err());
        assert_eq!(git(&main, &["rev-parse", "HEAD"]), before);
        assert_eq!(git(&main, &["status", "--porcelain"]), "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dirty_trees_and_moved_branches_stop_the_merge() {
        let (dir, main) = scratch("dirty", &["feat"]);
        let feat = dir.join("feat");
        commit(&feat, "b.txt", "new\n");
        let c = found(&main).remove(0);
        for tree in [&main, &feat] {
            std::fs::write(tree.join("wip.txt"), "x").unwrap();
            assert!(found(&main)[0].blocked.is_some());
            assert!(run(&c).is_err(), "confirmed while clean, dirty by the time of the click");
            std::fs::remove_file(tree.join("wip.txt")).unwrap();
        }
        commit(&feat, "d.txt", "later\n");
        assert!(run(&c).is_err(), "only the commit that was shown");
        assert!(!main.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_ignored_file_is_not_overwritten() {
        let (dir, main) = scratch("ignored", &["feat"]);
        commit(&main, ".gitignore", "local.env\n");
        std::fs::write(main.join("local.env"), "mine").unwrap();
        commit(&dir.join("feat"), "local.env", "theirs");
        let c = found(&main).remove(0);
        assert!(c.blocked.is_some() && run(&c).is_err());
        assert_eq!(std::fs::read_to_string(main.join("local.env")).unwrap(), "mine");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_file_both_sides_added_alike_is_merged() {
        let (dir, main) = scratch("both", &["feat"]);
        commit(&dir.join("feat"), "same.txt", "alike\n");
        // Something of main's own first, so the two commits of same.txt are not one and the same.
        commit(&main, "own.txt", "main\n");
        commit(&main, "same.txt", "alike\n");
        let c = found(&main).remove(0);
        assert!(c.mergeable(), "{:?} {:?}", c.conflicts, c.blocked);
        run(&c).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// git where a conflict is expected.
    fn stops(repo: &Path, args: &[&str]) {
        assert!(!Command::new("git").arg("-C").arg(repo).args(args).output().unwrap().status.success(), "git {args:?}");
    }

    #[test]
    fn an_operation_the_user_left_open_is_not_touched() {
        for (operation, state) in [("merge", "MERGE_HEAD"), ("cherry-pick", "CHERRY_PICK_HEAD"), ("revert", "REVERT_HEAD"), ("rebase", "rebase-merge")] {
            let (dir, main) = scratch(&format!("open-{operation}"), &["feat"]);
            commit(&dir.join("feat"), "b.txt", "new\n");
            git(&main, &["switch", "-q", "-c", "other"]);
            commit(&main, "a.txt", "theirs\n");
            git(&main, &["switch", "-q", "main"]);
            commit(&main, "a.txt", "two\n");
            commit(&main, "a.txt", "ours\n");
            let before = found(&main).into_iter().find(|c| c.branch == "feat").unwrap();
            assert!(before.mergeable());

            stops(&main, &[operation, if operation == "revert" { "HEAD~1" } else { "other" }]);
            if operation != "rebase" {
                // Resolved to my own side: `status` shows nothing while the operation is open.
                git(&main, &["checkout", "--ours", "a.txt"]);
                git(&main, &["add", "a.txt"]);
                assert_eq!(git(&main, &["status", "--porcelain"]), "");
            }
            let state = main.join(".git").join(state);
            assert!(state.exists(), "{operation}");
            assert!(found(&main).iter().filter(|c| c.branch == "feat").all(|c| !c.mergeable()), "{operation}");
            assert!(run(&before).is_err(), "{operation}");
            assert!(state.exists(), "{operation} was ended");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn a_merge_it_cannot_commit_is_undone() {
        let (dir, main) = scratch("unsigned", &["feat"]);
        commit(&dir.join("feat"), "b.txt", "new\n");
        // Main moved too, so there is a merge commit to sign.
        commit(&main, "c.txt", "meanwhile\n");
        let c = found(&main).remove(0);
        let bad = dir.join("not-a-key");
        std::fs::write(&bad, "garbage").unwrap();
        for (key, value) in [("commit.gpgsign", "true"), ("gpg.format", "ssh"), ("user.signingkey", bad.to_str().unwrap())] {
            git(&main, &["config", key, value]);
        }
        assert!(run(&c).is_err());
        assert!(!main.join(".git/MERGE_HEAD").exists() && !main.join("b.txt").exists());
        assert_eq!(git(&main, &["status", "--porcelain"]), "");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn merging_runs_no_hook_from_the_repo_config() {
        let (dir, main) = scratch("hook", &["feat"]);
        commit(&dir.join("feat"), "b.txt", "new\n");
        let marker = dir.join("ran.txt");
        let command = format!("echo ran >> '{}'", marker.to_string_lossy().replace('\\', "/"));
        git(&main, &["config", "hook.x.command", &command]);
        for event in ["post-merge", "reference-transaction"] {
            git(&main, &["config", "--add", "hook.x.event", event]);
        }
        let c = found(&main).remove(0);
        run(&c).unwrap();
        assert!(main.join("b.txt").exists() && !marker.exists());
        // The hook is live: git on its own does run it.
        git(&main, &["update-ref", "refs/heads/probe", "HEAD"]);
        assert!(marker.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn needs_the_main_branch_checked_out() {
        let (dir, main) = scratch("away", &["feat"]);
        commit(&dir.join("feat"), "b.txt", "new\n");
        git(&main, &["switch", "-q", "-c", "other"]);
        let all = found(&main);
        let c = all.iter().find(|c| c.branch == "feat").unwrap();
        assert!(c.target.is_none() && c.blocked.is_some() && run(c).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
