use rt_core::*;
use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn git() -> Git {
    Git::discover().expect("git")
}
fn command(repo: &std::path::Path, args: &[&str]) {
    let status = Command::new(git().program())
        .args(args)
        .current_dir(repo)
        .env("GIT_TERMINAL_PROMPT", "0")
        .status()
        .unwrap();
    assert!(status.success(), "git command failed: {:?}", args);
}
fn repo() -> (TempDir, std::path::PathBuf, Git) {
    let t = tempfile::tempdir().unwrap();
    let g = git();
    let r = g.init_repo(t.path(), "repo").unwrap();
    command(&r, &["config", "user.name", "Test User"]);
    command(&r, &["config", "user.email", "test@example.com"]);
    (t, r, g)
}

#[test]
fn init_commit_history_status_and_diff() {
    let (_t, r, g) = repo();
    fs::write(r.join("hello.txt"), "one\ntwo\n").unwrap();
    assert!(g.stage_all(&r).unwrap().ok);
    assert!(g.commit(&r, "initial", false, false).unwrap().ok);
    fs::write(r.join("hello.txt"), "one\nthree\n").unwrap();
    fs::write(r.join("new.txt"), "new\n").unwrap();
    let s = g.status(&r).unwrap();
    assert_eq!(s.unstaged.len(), 1);
    assert_eq!(s.untracked.len(), 1);
    let d = g.working_file_diff(&r, &s.unstaged[0]).unwrap();
    assert_eq!(d.additions, 1);
    assert_eq!(d.deletions, 1);
    assert!(!d.hunks.is_empty());
    let h = g.history(&r, LogScope::All, 0).unwrap();
    assert_eq!(h.commits.len(), 1);
    assert_eq!(h.graph.len(), 1);
    assert_eq!(h.commits[0].summary, "initial");
    assert_eq!(
        g.repo_info(r.join("hello.txt").as_path())
            .unwrap()
            .current_branch
            .as_deref(),
        Some("main")
    );
}

#[test]
fn branch_tag_stash_and_config() {
    let (t, r, g) = repo();
    fs::write(r.join("a"), "a\n").unwrap();
    g.stage_all(&r).unwrap();
    g.commit(&r, "base", false, false).unwrap();
    assert!(g.create_branch(&r, "feature", None, true).unwrap().ok);
    fs::write(r.join("a"), "feature\n").unwrap();
    g.stage_all(&r).unwrap();
    g.commit(&r, "feature work", false, false).unwrap();
    assert!(g.tag(&r, "v1", None, None).unwrap().ok);
    fs::write(r.join("a"), "dirty\n").unwrap();
    assert!(g.stash_push(&r, "save", false).unwrap().ok);
    assert_eq!(g.stashes(&r).unwrap().len(), 1);
    assert!(g.stash_apply(&r, 0).unwrap().ok);
    let mut c = AppConfig::default();
    let b = g.add_bookmark(&mut c, &r, Some("work".into())).unwrap();
    assert!(g.rename_bookmark(&mut c, &b.id, "Renamed"));
    assert!(g.remove_bookmark(&mut c, &b.id));
    let cfg_dir = t.path().join("cfg");
    save_config(Some(&cfg_dir), &AppConfig::default()).unwrap();
    assert_eq!(load_config(Some(&cfg_dir)), AppConfig::default());
}

#[test]
fn parse_diff_and_demo() {
    let text = "diff --git a/a b/a\n@@ -1,2 +1,2 @@ fn x\n old\n-old\n+new\n\\ No newline at end of file\n";
    let d = parse_unified_diff(text, "a", None, FileStatus::Modified);
    assert_eq!(d.additions, 1);
    assert_eq!(d.deletions, 1);
    assert_eq!(d.hunks[0].header, "fn x");
    let t = tempfile::tempdir().unwrap();
    let g = git();
    let root = g.create_demo_repo(&t.path().join("demo")).unwrap();
    assert!(g.history(&root, LogScope::All, 0).unwrap().commits.len() >= 24);
    let tags = g.tags(&root).unwrap();
    assert!(tags.iter().any(|x| x.name == "v0.2.0"));
    assert_eq!(g.stashes(&root).unwrap().len(), 1);
}

#[test]
fn bare_remote_clone_and_bare_info() {
    let t = tempfile::tempdir().unwrap();
    let g = git();
    let r = g.init_repo(t.path(), "source").unwrap();
    command(&r, &["config", "user.name", "Test"]);
    command(&r, &["config", "user.email", "test@example.com"]);
    fs::write(r.join("x"), "one\n").unwrap();
    g.stage_all(&r).unwrap();
    g.commit(&r, "one", false, false).unwrap();
    let bare = t.path().join("origin.git");
    command(
        t.path(),
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    g.add_remote(&r, "origin", bare.to_str().unwrap()).unwrap();
    assert!(
        g.push(&r, Some("origin"), Some("main"), true, false, false)
            .unwrap()
            .ok
    );
    let bi = g.repo_info(&bare).unwrap();
    assert!(bi.is_bare);
    let clone = g
        .clone_repo(bare.to_str().unwrap(), &t.path().join("clone"), false)
        .unwrap();
    assert_eq!(
        g.history(&clone, LogScope::All, 0).unwrap().commits.len(),
        1
    );
}

#[test]
fn merge_conflict_abort_and_discard() {
    let (_t, r, g) = repo();
    fs::write(r.join("conflict.txt"), "base\n").unwrap();
    g.stage_all(&r).unwrap();
    g.commit(&r, "base", false, false).unwrap();
    g.create_branch(&r, "side", None, true).unwrap();
    fs::write(r.join("conflict.txt"), "side\n").unwrap();
    g.stage_all(&r).unwrap();
    g.commit(&r, "side", false, false).unwrap();
    g.checkout_branch(&r, "main").unwrap();
    fs::write(r.join("conflict.txt"), "main\n").unwrap();
    g.stage_all(&r).unwrap();
    g.commit(&r, "main", false, false).unwrap();
    let merge = g.merge(&r, "side", false).unwrap();
    assert!(!merge.ok);
    assert!(!merge.conflicts.is_empty());
    assert_eq!(g.repo_info(&r).unwrap().state, RepoState::Merging);
    assert!(g.merge_abort(&r).unwrap().ok);
    assert_eq!(g.repo_info(&r).unwrap().state, RepoState::Normal);
    fs::write(r.join("conflict.txt"), "dirty\n").unwrap();
    let s = g.status(&r).unwrap();
    assert_eq!(s.unstaged.len(), 1);
    assert!(g.discard_tracked(&r, &[]).unwrap().ok);
    assert_eq!(
        fs::read_to_string(r.join("conflict.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "main\n"
    );
}

#[test]
fn empty_repo_and_unstage_all() {
    let (_t, r, g) = repo();
    let info = g.repo_info(&r).unwrap();
    println!("empty info {:?}", info);
    assert!(info.is_empty);
    assert_eq!(info.current_branch.as_deref(), Some("main"));
    fs::write(r.join("new.txt"), "new\n").unwrap();
    g.stage_all(&r).unwrap();
    assert_eq!(g.status(&r).unwrap().staged.len(), 1);
    assert!(g.unstage_all(&r).unwrap().ok);
    assert_eq!(g.status(&r).unwrap().untracked.len(), 1);
    assert!(g.discard_tracked(&r, &["new.txt".into()]).unwrap().ok);
    assert_eq!(g.status(&r).unwrap().untracked.len(), 1);
}
