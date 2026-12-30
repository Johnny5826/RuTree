//! Extended integration tests for rt-core covering the full public contract
//! against real temporary Git repositories.
use rt_core::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

struct Fixture {
    _tmp: TempDir,
    root: PathBuf,
    git: Git,
}

impl Fixture {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let git = Git::discover().unwrap();
        let root = git.init_repo(tmp.path(), "repo").unwrap();
        assert!(!root.to_string_lossy().starts_with(r"\\?\"));
        let f = Self {
            _tmp: tmp,
            root,
            git,
        };
        f.raw(&["config", "user.name", "Test User"]);
        f.raw(&["config", "user.email", "test@example.com"]);
        f
    }
    fn raw(&self, args: &[&str]) -> String {
        raw(&self.root, args)
    }
    fn write(&self, rel: &str, content: &str) {
        let p = self.root.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, content).unwrap();
    }
    fn write_bytes(&self, rel: &str, content: &[u8]) {
        let p = self.root.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, content).unwrap();
    }
    fn remove(&self, rel: &str) {
        fs::remove_file(self.root.join(rel)).unwrap();
    }
    fn commit_file(&self, rel: &str, content: &str, msg: &str) -> String {
        self.write(rel, content);
        let out = self.git.commit(&self.root, msg, false, true).unwrap();
        assert!(out.ok, "commit failed: {out:?}");
        self.git.repo_info(&self.root).unwrap().head_full
    }
}

fn raw(dir: &Path, args: &[&str]) -> String {
    let git = Git::discover().unwrap();
    let out = Command::new(git.program())
        .args([
            "-c",
            "core.quotepath=false",
            "-c",
            "user.name=Test User",
            "-c",
            "user.email=test@example.com",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {:?} failed: {}{}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn assert_graph(log: &History) {
    assert_eq!(log.commits.len(), log.graph.len());
    for (i, row) in log.graph.iter().enumerate() {
        assert_eq!(row.commit_id, log.commits[i].id);
        assert!(row.color < 10, "color out of palette: {}", row.color);
        for (idx, l) in row.tops.iter().enumerate() {
            assert_eq!(l.lane, idx);
            assert!(l.color < 10);
        }
        for (idx, l) in row.bottoms.iter().enumerate() {
            assert_eq!(l.lane, idx);
            assert!(l.color < 10);
        }
        assert_eq!(
            row.parent_lanes.len(),
            log.commits[i].parents.len(),
            "one parent lane per parent"
        );
        for &pl in &row.parent_lanes {
            assert!(
                pl < row.bottoms.len(),
                "parent lane {pl} not in bottoms: {row:?}"
            );
        }
        if i + 1 < log.graph.len() {
            assert_eq!(
                row.bottoms,
                log.graph[i + 1].tops,
                "lanes must be continuous after commit {i}"
            );
        }
    }
}

fn setup_remote_fixture() -> (TempDir, PathBuf, Git, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let git = Git::discover().unwrap();
    let root = git.init_repo(tmp.path(), "repo").unwrap();
    raw(&root, &["config", "user.name", "Test User"]);
    raw(&root, &["config", "user.email", "test@example.com"]);
    fs::write(root.join("a.txt"), "alpha\n").unwrap();
    assert!(git.commit(&root, "base", false, true).unwrap().ok);
    let bare = tmp.path().join("origin.git");
    raw(
        tmp.path(),
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    assert!(
        git.add_remote(&root, "origin", bare.to_str().unwrap())
            .unwrap()
            .ok
    );
    assert!(
        git.push(&root, Some("origin"), Some("main"), true, false, false)
            .unwrap()
            .ok
    );
    (tmp, root, git, bare)
}

#[test]
fn graph_is_continuous_and_excludes_stash_refs() {
    let f = Fixture::new();
    f.commit_file("a.txt", "base\n", "base");
    assert!(
        f.git
            .create_branch(&f.root, "develop", None, true)
            .unwrap()
            .ok
    );
    for i in 0..3 {
        f.commit_file(&format!("d{i}.txt"), "d\n", &format!("develop {i}"));
    }
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    f.commit_file("m.txt", "m\n", "main work");
    let merge = f.git.merge(&f.root, "develop", true).unwrap();
    assert!(merge.ok, "{merge:?}");
    assert!(
        f.git
            .create_branch(&f.root, "feature/x/y", None, true)
            .unwrap()
            .ok
    );
    f.commit_file("x.txt", "x\n", "feature work");
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    // An unmerged branch must only show up in "All", never in "Current".
    assert!(
        f.git
            .create_branch(&f.root, "unmerged", None, true)
            .unwrap()
            .ok
    );
    f.commit_file("unmerged.txt", "u\n", "unmerged work");
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    // A stash must never leak into the commit history.
    f.write("a.txt", "dirty stash change\n");
    let st = f.git.stash_push(&f.root, "wip", false).unwrap();
    assert!(st.ok, "{st:?}");
    f.write("a.txt", "dirty again\n");

    let log = f.git.history(&f.root, LogScope::All, 0).unwrap();
    assert_graph(&log);
    assert!(log.commits.len() >= 6);
    assert!(log
        .commits
        .iter()
        .all(|c| !c.summary.starts_with("On main") && !c.summary.starts_with("WIP on")));
    let merge_commit = log
        .commits
        .iter()
        .find(|c| c.parents.len() == 2)
        .expect("merge commit");
    assert!(merge_commit.refs.iter().any(|r| r.kind == RefKind::Head));
    let feature = log
        .commits
        .iter()
        .find(|c| c.summary == "feature work")
        .unwrap();
    assert!(feature
        .refs
        .iter()
        .any(|r| r.name == "feature/x/y" && r.kind == RefKind::LocalBranch));
    // Date-order guarantees every parent is listed after its children.
    let positions: std::collections::HashMap<&str, usize> = log
        .commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.as_str(), i))
        .collect();
    for (i, c) in log.commits.iter().enumerate() {
        for p in &c.parents {
            if let Some(&pi) = positions.get(p.as_str()) {
                assert!(pi > i, "parent {} must appear after child {}", p, c.id);
            }
        }
    }
    // "All" contains the unmerged branch; "Current" only contains HEAD ancestry.
    assert!(log.commits.iter().any(|c| c.summary == "unmerged work"));
    let cur = f.git.history(&f.root, LogScope::Current, 0).unwrap();
    assert_graph(&cur);
    assert!(cur.commits.iter().all(|c| c.summary != "unmerged work"));
    // Limit is honoured.
    let limited = f.git.history(&f.root, LogScope::All, 2).unwrap();
    assert_eq!(limited.commits.len(), 2);
    assert_graph(&limited);
    // Revision filters, including invalid revisions.
    let branch_log = f.git.history_for(&f.root, "develop", 0).unwrap();
    assert_graph(&branch_log);
    assert!(branch_log.commits.iter().any(|c| c.summary == "develop 0"));
    assert!(branch_log.commits.iter().all(|c| c.summary != "main work"));
    assert!(f.git.history_for(&f.root, "no-such-rev", 0).is_err());
    assert!(f.git.history_for(&f.root, "--all", 0).is_err());
}

#[test]
fn remote_refs_with_custom_remote_name_are_classified() {
    let tmp = tempfile::tempdir().unwrap();
    let git = Git::discover().unwrap();
    let a = git.init_repo(tmp.path(), "a").unwrap();
    raw(&a, &["config", "user.name", "T"]);
    raw(&a, &["config", "user.email", "t@e"]);
    fs::write(a.join("f"), "1\n").unwrap();
    assert!(git.commit(&a, "one", false, true).unwrap().ok);
    let bare = tmp.path().join("upstream.git");
    raw(
        tmp.path(),
        &["init", "--bare", "-b", "main", bare.to_str().unwrap()],
    );
    let b = git
        .clone_repo(bare.to_str().unwrap(), &tmp.path().join("b"), false)
        .unwrap();
    raw(&b, &["config", "user.name", "T"]);
    raw(&b, &["config", "user.email", "t@e"]);
    fs::write(b.join("f"), "2\n").unwrap();
    assert!(git.commit(&b, "two", false, true).unwrap().ok);
    assert!(
        git.add_remote(&b, "upstream", bare.to_str().unwrap())
            .unwrap()
            .ok
    );
    assert!(
        git.push(&b, Some("upstream"), Some("main"), true, false, false)
            .unwrap()
            .ok
    );
    assert!(git.fetch(&a, None, true).unwrap().ok);
    // `a` only has origin; fetch the custom remote into it under the name "upstream".
    assert!(
        git.add_remote(&a, "upstream", bare.to_str().unwrap())
            .unwrap()
            .ok
    );
    assert!(git.fetch(&a, Some("upstream"), false).unwrap().ok);
    let log = git.history(&a, LogScope::All, 0).unwrap();
    assert_graph(&log);
    let remote_commit = log
        .commits
        .iter()
        .find(|c| c.summary == "two")
        .expect("remote commit");
    assert!(
        remote_commit
            .refs
            .iter()
            .any(|r| r.name == "upstream/main" && r.kind == RefKind::RemoteBranch),
        "refs: {:?}",
        remote_commit.refs
    );
    // Local branch with slash must stay LocalBranch even though it contains '/'.
    assert!(git.create_branch(&a, "topic/sub", None, false).unwrap().ok);
    let head = git.history(&a, LogScope::All, 0).unwrap();
    let head_commit = head.commits.iter().find(|c| c.summary == "one").unwrap();
    assert!(head_commit
        .refs
        .iter()
        .any(|r| r.name == "topic/sub" && r.kind == RefKind::LocalBranch));
    assert!(!head_commit
        .refs
        .iter()
        .any(|r| r.kind == RefKind::RemoteBranch && r.name == "topic/sub"));
}

#[test]
fn status_parsing_covers_staged_unstaged_renames_and_unicode_paths() {
    let f = Fixture::new();
    f.write("src/old name.txt", "one\ntwo\nthree\n");
    f.write("文档/说明.md", "第一行\n第二行\n");
    f.write("both.txt", "v1\n");
    f.commit_file("keep.txt", "keep\n", "base"); // helper also commits pending files in one go
                                                 // Now create the states under test.
    fs::rename(
        f.root.join("src/old name.txt"),
        f.root.join("src/new name.txt"),
    )
    .unwrap();
    // Stage a rename + a modification.
    raw(&f.root, &["add", "-A"]);
    f.write("both.txt", "v2\n");
    raw(&f.root, &["add", "both.txt"]);
    f.write("both.txt", "v3\n"); // MM: staged + unstaged
    f.write("文档/说明.md", "第二行\n第一行\n"); // unstaged modification
    f.write("unstaged only.txt", "u\n");
    f.write("未跟踪 文件.txt", "新\n");
    let st = f.git.status(&f.root).unwrap();
    let staged: Vec<_> = st
        .staged
        .iter()
        .map(|c| (c.status, c.path.as_str(), c.old_path.as_deref()))
        .collect();
    assert!(
        staged.contains(&(
            FileStatus::Renamed,
            "src/new name.txt",
            Some("src/old name.txt")
        )),
        "{staged:?}"
    );
    assert!(staged
        .iter()
        .any(|c| c.1 == "both.txt" && c.0 == FileStatus::Modified));
    let unstaged: Vec<_> = st
        .unstaged
        .iter()
        .map(|c| (c.status, c.path.as_str()))
        .collect();
    assert!(
        unstaged.contains(&(FileStatus::Modified, "both.txt")),
        "{unstaged:?}"
    );
    assert!(
        unstaged.contains(&(FileStatus::Modified, "文档/说明.md")),
        "{unstaged:?}"
    );
    assert!(st
        .unstaged
        .iter()
        .any(|c| c.path == "both.txt" && c.additions == 1 && c.deletions == 1));
    let untracked: Vec<_> = st.untracked.iter().map(|c| c.path.as_str()).collect();
    assert!(untracked.contains(&"未跟踪 文件.txt"), "{untracked:?}");
    // No octal escaping anywhere.
    assert!(st
        .staged
        .iter()
        .chain(&st.unstaged)
        .all(|c| !c.path.contains("\\3")));
    // Unstage a single file.
    let u = f.git.unstage(&f.root, &["both.txt".into()]).unwrap();
    assert!(u.ok, "{u:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(!st.staged.iter().any(|c| c.path == "both.txt"));
    assert!(st.unstaged.iter().any(|c| c.path == "both.txt"));
    // Stage again, then unstage everything (must include the rename's old path).
    assert!(f.git.stage(&f.root, &["both.txt".into()]).unwrap().ok);
    let ua = f.git.unstage_all(&f.root).unwrap();
    assert!(ua.ok, "{ua:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(
        st.staged.is_empty(),
        "staged left after unstage_all: {:?}",
        st.staged
    );
    assert!(!st.unstaged.is_empty());
    // Untracked count changes; unicode diff works.
    assert!(
        f.git
            .stage(&f.root, &["未跟踪 文件.txt".into()])
            .unwrap()
            .ok
    );
    let st = f.git.status(&f.root).unwrap();
    assert!(st.staged.iter().any(|c| c.path == "未跟踪 文件.txt"));
}

#[test]
fn staging_commit_amend_discard_and_untracked_deletion() {
    let f = Fixture::new();
    f.write("a.txt", "one\n");
    f.write("b.txt", "two\n");
    let r = f.git.commit(&f.root, "", false, false).unwrap();
    assert!(!r.ok && r.summary.contains("不能为空"), "{r:?}");
    assert!(f.git.stage(&f.root, &["a.txt".into()]).unwrap().ok);
    let r = f.git.commit(&f.root, "first", false, false).unwrap();
    assert!(r.ok, "{r:?}");
    let head = f.git.repo_info(&f.root).unwrap().head_full;
    // Nothing staged -> failure.
    let r = f.git.commit(&f.root, "nothing", false, false).unwrap();
    assert!(!r.ok);
    // stage_all flag commits everything.
    let r = f.git.commit(&f.root, "second", false, true).unwrap();
    assert!(r.ok, "{r:?}");
    let head2 = f.git.repo_info(&f.root).unwrap().head_full;
    assert_ne!(head, head2);
    // Amend keeps parent and changes message.
    f.write("c.txt", "three\n");
    let r = f
        .git
        .commit(&f.root, "second (amended)", true, true)
        .unwrap();
    assert!(r.ok, "{r:?}");
    let log = f.git.history(&f.root, LogScope::Current, 0).unwrap();
    assert_eq!(log.commits.len(), 2);
    assert_eq!(log.commits[0].summary, "second (amended)");
    assert_eq!(log.commits[0].parents, vec![log.commits[1].id.clone()]);
    // Untracked file: diff + delete.
    f.write("scratch.txt", "alpha\nbeta\n");
    let st = f.git.status(&f.root).unwrap();
    let un = st
        .untracked
        .iter()
        .find(|c| c.path == "scratch.txt")
        .unwrap();
    let d = f.git.working_file_diff(&f.root, un).unwrap();
    assert_eq!(d.additions, 2);
    assert_eq!(d.deletions, 0);
    assert_eq!(d.status, FileStatus::Untracked);
    assert_eq!(d.hunks[0].lines[0].content, "alpha");
    assert!(
        f.git
            .delete_untracked(&f.root, &["a.txt".into()])
            .unwrap()
            .ok
    );
    assert!(
        f.root.join("a.txt").exists(),
        "tracked files must not be deleted as untracked"
    );
    assert!(
        f.git
            .delete_untracked(&f.root, &["scratch.txt".into()])
            .unwrap()
            .ok
    );
    assert!(!f.root.join("scratch.txt").exists());
    // Discard tracked modification and deletion.
    f.write("a.txt", "changed\n");
    f.remove("b.txt");
    let r = f
        .git
        .discard_tracked(&f.root, &["a.txt".into(), "b.txt".into()])
        .unwrap();
    assert!(r.ok, "{r:?}");
    let norm = |p: &Path| fs::read_to_string(p).unwrap().replace("\r\n", "\n");
    assert_eq!(norm(&f.root.join("a.txt")), "one\n");
    assert_eq!(norm(&f.root.join("b.txt")), "two\n");
    // Discard staged new file removes it from the index (becomes untracked on disk).
    f.write("new.txt", "new\n");
    assert!(f.git.stage(&f.root, &["new.txt".into()]).unwrap().ok);
    let r = f.git.discard_tracked(&f.root, &["new.txt".into()]).unwrap();
    assert!(r.ok, "{r:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(st.staged.is_empty());
    assert!(st.untracked.iter().any(|c| c.path == "new.txt"));
}

#[test]
fn diffs_for_root_merge_rename_binary_large_and_conflict() {
    let f = Fixture::new();
    // Root commit diff.
    f.write_bytes("img.bin", &[0u8, 1, 2, 3, 4, 255, 0, 9]);
    f.write("src/a.txt", "line one\nline two\nline three\n");
    let root = f.commit_file("src/a.txt", "line one\nline two\nline three\n", "root");
    // helper also commits img.bin as part of the root? commit_file used stage_all; img.bin was already written.
    let detail = f.git.commit_detail(&f.root, &root).unwrap();
    assert!(!detail.files.is_empty());
    let a = detail.files.iter().find(|x| x.path == "src/a.txt").unwrap();
    assert_eq!(a.status, FileStatus::Added);
    assert_eq!(a.additions, 3);
    let diff = f.git.commit_file_diff(&f.root, &root, "src/a.txt").unwrap();
    assert_eq!(diff.additions, 3);
    assert_eq!(diff.hunks.len(), 1);
    assert_eq!(diff.hunks[0].lines[0].content, "line one");
    let img = detail
        .files
        .iter()
        .find(|x| x.path == "img.bin")
        .expect("binary file in root commit");
    let img_diff = f.git.commit_file_diff(&f.root, &root, "img.bin").unwrap();
    assert!(img_diff.is_binary, "{img_diff:?}");
    assert_eq!(img.additions, 0);
    // Modify with multiple hunks across many lines.
    let mut big = String::new();
    for i in 1..=30 {
        big.push_str(&format!("line {i}\n"));
    }
    f.write("multi.txt", &big);
    let _c1 = f.commit_file("multi.txt", &big, "multi base");
    let mut changed = big.clone();
    changed = changed.replace("line 3\n", "line 3 changed\nline 3b\n");
    changed = changed.replace("line 25\n", "line 25 changed\n");
    f.write("multi.txt", &changed);
    let out = f.git.commit(&f.root, "multi edit", false, true).unwrap();
    assert!(out.ok);
    let head = f.git.repo_info(&f.root).unwrap().head_full;
    let detail = f.git.commit_detail(&f.root, &head).unwrap();
    let mf = detail.files.iter().find(|x| x.path == "multi.txt").unwrap();
    assert_eq!(mf.additions, 3);
    assert_eq!(mf.deletions, 2);
    let diff = f.git.commit_file_diff(&f.root, &head, "multi.txt").unwrap();
    assert!(
        diff.hunks.len() >= 2,
        "expected multiple hunks, got {:?}",
        diff.hunks
    );
    assert_eq!(diff.additions, 3);
    assert_eq!(diff.deletions, 2);
    // Rename with a small edit + a merge commit comparing against first parent.
    raw(&f.root, &["branch", "side"]);
    raw(&f.root, &["mv", "multi.txt", "renamed.txt"]);
    f.write("renamed.txt", &(changed + "tail\n"));
    let out = f
        .git
        .commit(&f.root, "rename and tail", false, true)
        .unwrap();
    assert!(out.ok, "{out:?}");
    let head = f.git.repo_info(&f.root).unwrap().head_full;
    let detail = f.git.commit_detail(&f.root, &head).unwrap();
    let rf = detail
        .files
        .iter()
        .find(|x| x.path == "renamed.txt")
        .expect("renamed file");
    assert_eq!(rf.status, FileStatus::Renamed);
    assert_eq!(rf.old_path.as_deref(), Some("multi.txt"));
    assert_eq!(rf.additions, 1);
    let rdiff = f
        .git
        .commit_file_diff(&f.root, &head, "renamed.txt")
        .unwrap();
    assert_eq!(rdiff.status, FileStatus::Renamed);
    assert!(rdiff.additions >= 1, "{rdiff:?}");
    // Merge commit: side adds side.txt; merged into main with a conflict-free merge.
    assert!(f.git.checkout_branch(&f.root, "side").unwrap().ok);
    let _ = f.commit_file("side.txt", "side\n", "side work");
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let m = f.git.merge(&f.root, "side", true).unwrap();
    assert!(m.ok, "{m:?}");
    let head = f.git.repo_info(&f.root).unwrap().head_full;
    let detail = f.git.commit_detail(&f.root, &head).unwrap();
    assert_eq!(detail.commit.parents.len(), 2);
    assert!(detail
        .files
        .iter()
        .any(|x| x.path == "side.txt" && x.status == FileStatus::Added));
    let sdiff = f.git.commit_file_diff(&f.root, &head, "side.txt").unwrap();
    assert_eq!(sdiff.additions, 1);
    // Conflict working diff shows worktree contents as context.
    let _ = f.commit_file("conflict.txt", "base\n", "conflict base");
    assert!(
        f.git
            .create_branch(&f.root, "conflict-side", None, true)
            .unwrap()
            .ok
    );
    let _ = f.commit_file("conflict.txt", "from side\n", "side conflict edit");
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let _ = f.commit_file("conflict.txt", "from main\n", "main edit for conflict");
    let merge = f.git.merge(&f.root, "conflict-side", false).unwrap();
    assert!(!merge.ok);
    assert!(
        merge.conflicts.iter().any(|p| p == "conflict.txt"),
        "{merge:?}"
    );
    let st = f.git.status(&f.root).unwrap();
    assert!(!st.conflicts.is_empty());
    let cd = f.git.working_file_diff(&f.root, &st.conflicts[0]).unwrap();
    assert_eq!(cd.status, FileStatus::Conflicted);
    assert!(cd.note.is_some());
    assert!(cd.hunks[0]
        .lines
        .iter()
        .any(|l| l.content.starts_with("<<<<<<<")));
    // Large untracked file is flagged rather than read into the UI.
    f.write("huge.txt", &"x".repeat(1_100_000));
    let st = f.git.status(&f.root).unwrap();
    let huge = st.untracked.iter().find(|c| c.path == "huge.txt").unwrap();
    let hd = f.git.working_file_diff(&f.root, huge).unwrap();
    assert!(hd.is_too_large);
    assert!(hd.note.is_some());
    // Binary untracked file.
    f.write_bytes("blob.bin", &[0u8, 159, 146, 150, 0, 255]);
    let st = f.git.status(&f.root).unwrap();
    let blob = st.untracked.iter().find(|c| c.path == "blob.bin").unwrap();
    let bd = f.git.working_file_diff(&f.root, blob).unwrap();
    assert!(bd.is_binary);
}

#[test]
fn branches_tags_remotes_stashes_and_checkouts() {
    let (tmp, root, git, bare) = setup_remote_fixture();
    let _ = tmp;
    // Create branch, commit, switch, rename, delete.
    assert!(
        git.create_branch(&root, "feature/login", Some("HEAD"), true)
            .unwrap()
            .ok
    );
    fs::write(root.join("login.txt"), "login\n").unwrap();
    assert!(git.commit(&root, "login work", false, true).unwrap().ok);
    let info = git.repo_info(&root).unwrap();
    assert_eq!(info.current_branch.as_deref(), Some("feature/login"));
    let branches = git.branches(&root).unwrap();
    let cur = branches.iter().find(|b| b.name == "feature/login").unwrap();
    assert!(cur.is_current && !cur.is_remote);
    assert_eq!(cur.summary, "login work");
    let main_b = branches.iter().find(|b| b.name == "main").unwrap();
    assert_eq!(main_b.upstream.as_deref(), Some("origin/main"));
    assert_eq!(main_b.ahead, 0);
    assert!(
        git.rename_branch(&root, "feature/login", "feature/auth")
            .unwrap()
            .ok
    );
    assert!(git.checkout_branch(&root, "main").unwrap().ok);
    // Deleting an unmerged branch without force must fail; with force succeed.
    let soft = git.delete_branch(&root, "feature/auth", false).unwrap();
    assert!(!soft.ok, "{soft:?}");
    assert!(git.delete_branch(&root, "feature/auth", true).unwrap().ok);
    assert!(!git
        .branches(&root)
        .unwrap()
        .iter()
        .any(|b| b.name == "feature/auth"));
    // A local commit puts main one commit ahead of its upstream.
    fs::write(root.join("local.txt"), "local\n").unwrap();
    assert!(git.commit(&root, "local ahead", false, true).unwrap().ok);
    let branches = git.branches(&root).unwrap();
    let main_b = branches.iter().find(|b| b.name == "main").unwrap();
    assert!(main_b.ahead == 1 && main_b.behind == 0, "{main_b:?}");
    // Push main, then clone, then remote branch with slash checkout.
    assert!(
        git.push(&root, Some("origin"), Some("main"), true, false, false)
            .unwrap()
            .ok
    );
    let clone = git
        .clone_repo(bare.to_str().unwrap(), &tmp_join(&bare, "clone2"), false)
        .unwrap();
    assert!(git.repo_info(&clone).unwrap().upstream.is_some());
    assert!(
        git.create_branch(&clone, "feature/remote-work", None, false)
            .unwrap()
            .ok
    );
    // Push the branch from clone using explicit remote/branch (no upstream yet).
    assert!(
        git.push(
            &clone,
            Some("origin"),
            Some("feature/remote-work"),
            true,
            false,
            false
        )
        .unwrap()
        .ok
    );
    assert!(git.checkout_branch(&clone, "main").unwrap().ok);
    assert!(git.fetch(&root, Some("origin"), true).unwrap().ok);
    let rb = git
        .branches(&root)
        .unwrap()
        .into_iter()
        .find(|b| b.is_remote && b.display_name() == "origin/feature/remote-work")
        .expect("remote branch");
    assert_eq!(rb.remote.as_deref(), Some("origin"));
    assert_eq!(rb.name, "feature/remote-work");
    // Checkout remote with slash -> local keeps full name after remote prefix.
    let co = git
        .checkout_remote(&root, "origin/feature/remote-work", None)
        .unwrap();
    assert!(co.ok, "{co:?}");
    let info = git.repo_info(&root).unwrap();
    assert_eq!(info.current_branch.as_deref(), Some("feature/remote-work"));
    assert_eq!(info.upstream.as_deref(), Some("origin/feature/remote-work"));
    assert!(git.checkout_branch(&root, "main").unwrap().ok);
    // Checkout a commit -> detached.
    let head = git.repo_info(&root).unwrap().head_full;
    assert!(git.checkout_commit(&root, &head).unwrap().ok);
    let info = git.repo_info(&root).unwrap();
    assert!(info.detached);
    assert_eq!(info.current_branch, None);
    assert!(git.checkout_branch(&root, "main").unwrap().ok);
    // Tags: lightweight + annotated, delete.
    assert!(git.tag(&root, "light", None, None).unwrap().ok);
    let t = git.tag(&root, "ann", Some("release notes"), None).unwrap();
    assert!(t.ok, "{t:?}");
    let tags = git.tags(&root).unwrap();
    let ann = tags.iter().find(|x| x.name == "ann").unwrap();
    assert_eq!(ann.message, "release notes");
    assert_eq!(ann.target_id, head);
    assert!(tags.iter().any(|x| x.name == "light"));
    assert!(git.delete_tag(&root, "light").unwrap().ok);
    assert!(!git.tags(&root).unwrap().iter().any(|x| x.name == "light"));
    // Remote add / set-url / remove.
    assert!(
        git.add_remote(&root, "mirror", "https://example.invalid/x.git")
            .unwrap()
            .ok
    );
    assert!(
        git.set_remote_url(&root, "mirror", "https://example.invalid/y.git")
            .unwrap()
            .ok
    );
    let mirror = git
        .remotes(&root)
        .unwrap()
        .into_iter()
        .find(|r| r.name == "mirror")
        .unwrap();
    assert_eq!(mirror.fetch_url, "https://example.invalid/y.git");
    assert!(git.remove_remote(&root, "mirror").unwrap().ok);
    // Stashes: push/apply/pop/drop and metadata.
    fs::write(root.join("a.txt"), "dirty one\n").unwrap();
    assert!(git.stash_push(&root, "first stash", false).unwrap().ok);
    fs::write(root.join("a.txt"), "dirty two\n").unwrap();
    assert!(git.stash_push(&root, "second stash", true).unwrap().ok);
    let stashes = git.stashes(&root).unwrap();
    assert_eq!(stashes.len(), 2);
    assert_eq!(stashes[0].selector, "stash@{0}");
    assert_eq!(stashes[0].branch, "main");
    assert!(
        stashes[0].message.contains("second stash"),
        "{:?}",
        stashes[0]
    );
    assert!(git.stash_apply(&root, 1).unwrap().ok);
    assert_eq!(git.stashes(&root).unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(root.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "dirty one\n"
    );
    raw(&root, &["checkout", "--", "a.txt"]);
    assert!(git.stash_pop(&root, 1).unwrap().ok);
    assert_eq!(
        fs::read_to_string(root.join("a.txt"))
            .unwrap()
            .replace("\r\n", "\n"),
        "dirty one\n"
    );
    assert_eq!(git.stashes(&root).unwrap().len(), 1);
    assert!(git.stash_drop(&root, 0).unwrap().ok);
    assert!(git.stashes(&root).unwrap().is_empty());
    raw(&root, &["checkout", "--", "a.txt"]);
    assert!(git.status(&root).unwrap().is_clean());
    // Nothing to stash: exit code 0 from git, but it must be reported as not ok.
    let empty_stash = git.stash_push(&root, "nothing", false).unwrap();
    assert!(!empty_stash.ok, "{empty_stash:?}");
    assert!(git.stashes(&root).unwrap().is_empty());
    // Branch creation on an empty repository must not panic; checkout mode is attempted.
    let empty_tmp = tempfile::tempdir().unwrap();
    let empty = git.init_repo(empty_tmp.path(), "empty-branch").unwrap();
    let _ = raw(&empty, &["config", "user.name", "T"]);
    let b = git.create_branch(&empty, "work", None, true);
    assert!(b.is_ok());
}

fn tmp_join(p: &Path, name: &str) -> PathBuf {
    p.parent().unwrap().join(name)
}

#[test]
fn fetch_pull_push_and_helpful_failures() {
    let (tmp, root, git, bare) = setup_remote_fixture();
    let clone = git
        .clone_repo(bare.to_str().unwrap(), &tmp.path().join("work"), false)
        .unwrap();
    raw(&clone, &["config", "user.name", "Other"]);
    raw(&clone, &["config", "user.email", "other@example.com"]);
    fs::write(clone.join("b.txt"), "from clone\n").unwrap();
    assert!(git.commit(&clone, "clone commit", false, true).unwrap().ok);
    let push = git
        .push(&clone, Some("origin"), Some("main"), false, false, false)
        .unwrap();
    assert!(push.ok, "{push:?}");
    // origin/main moved: root fetch updates remote branch and tracking counts.
    let fetch = git.fetch(&root, Some("origin"), true).unwrap();
    assert!(fetch.ok, "{fetch:?}");
    let info = git.repo_info(&root).unwrap();
    assert_eq!(info.behind, 1);
    assert_eq!(info.ahead, 0);
    let pull = git
        .pull(&root, Some("origin"), Some("main"), false)
        .unwrap();
    assert!(pull.ok, "{pull:?}");
    assert!(root.join("b.txt").exists());
    assert_eq!(git.repo_info(&root).unwrap().behind, 0);
    // Pull --rebase from a diverged remote.
    fs::write(clone.join("c.txt"), "c\n").unwrap();
    assert!(git.commit(&clone, "clone two", false, true).unwrap().ok);
    assert!(
        git.push(&clone, Some("origin"), Some("main"), false, false, false)
            .unwrap()
            .ok
    );
    let _ = git.fetch(&root, Some("origin"), false).unwrap();
    fs::write(root.join("local.txt"), "l\n").unwrap();
    assert!(git.commit(&root, "local commit", false, true).unwrap().ok);
    let pull = git.pull(&root, Some("origin"), Some("main"), true).unwrap();
    assert!(pull.ok, "pull --rebase failed: {pull:?}");
    let log = git.history(&root, LogScope::Current, 0).unwrap();
    assert_eq!(log.commits[0].summary, "local commit");
    assert_eq!(log.commits[1].summary, "clone two");
    // Non-fast-forward push is rejected with a readable summary.
    fs::write(clone.join("d.txt"), "d\n").unwrap();
    assert!(git.commit(&clone, "clone three", false, true).unwrap().ok);
    assert!(
        git.push(&clone, Some("origin"), Some("main"), false, false, false)
            .unwrap()
            .ok
    );
    let bad = git
        .push(&root, Some("origin"), Some("main"), false, false, false)
        .unwrap();
    assert!(!bad.ok, "{bad:?}");
    assert!(!bad.summary.is_empty());
    // Pull conflict returns ok=false with conflict list and state is not Normal.
    fs::write(clone.join("a.txt"), "clone version\n").unwrap();
    assert!(
        git.commit(&clone, "conflict clone", false, true)
            .unwrap()
            .ok
    );
    assert!(
        git.push(&clone, Some("origin"), Some("main"), false, false, false)
            .unwrap()
            .ok
    );
    fs::write(root.join("a.txt"), "root version\n").unwrap();
    assert!(git.commit(&root, "conflict root", false, true).unwrap().ok);
    let conf = git
        .pull(&root, Some("origin"), Some("main"), false)
        .unwrap();
    assert!(!conf.ok);
    assert!(!conf.conflicts.is_empty(), "{conf:?}");
    assert_eq!(git.repo_info(&root).unwrap().state, RepoState::Merging);
    assert!(git.merge_abort(&root).unwrap().ok);
    // Fetch with a bogus remote fails gracefully as an OpOutcome.
    let badf = git.fetch(&root, Some("nope"), false).unwrap();
    assert!(!badf.ok);
    assert!(!badf.output.is_empty());
    // Clone into a non-empty directory fails.
    let occupied = tmp.path().join("work");
    assert!(git
        .clone_repo(bare.to_str().unwrap(), &occupied, false)
        .is_err());
    // Clone with recursive submodules flag still works without submodules.
    let clone2 = git
        .clone_repo(bare.to_str().unwrap(), &tmp.path().join("work2"), true)
        .unwrap();
    assert!(clone2.join(".git").exists());
}

#[test]
fn rebase_cherry_pick_reset_and_merge_options() {
    let f = Fixture::new();
    f.commit_file("base.txt", "base\n", "base");
    assert!(
        f.git
            .create_branch(&f.root, "topic", None, true)
            .unwrap()
            .ok
    );
    let _ = f.commit_file("topic.txt", "topic\n", "topic 1");
    let topic1 = f.git.repo_info(&f.root).unwrap().head_full;
    let _ = f.commit_file("topic2.txt", "topic2\n", "topic 2");
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let _ = f.commit_file("main.txt", "main\n", "main 1");
    assert!(f.git.checkout_branch(&f.root, "topic").unwrap().ok);
    // Rebase topic onto main.
    let r = f.git.rebase(&f.root, "main").unwrap();
    assert!(r.ok, "{r:?}");
    let info = f.git.repo_info(&f.root).unwrap();
    assert_eq!(info.state, RepoState::Normal);
    let log = f.git.history_for(&f.root, "topic", 0).unwrap();
    assert_eq!(log.commits[0].summary, "topic 2");
    assert_eq!(log.commits[1].summary, "topic 1");
    assert_eq!(log.commits[2].summary, "main 1");
    assert_eq!(log.commits[3].summary, "base");
    // Cherry-pick the rebased topic 1 commit onto main.
    let _ = topic1;
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let rebased_topic1 = log.commits[1].id.clone();
    let cp = f.git.cherry_pick(&f.root, &rebased_topic1).unwrap();
    assert!(cp.ok, "{cp:?}");
    assert!(f.root.join("topic.txt").exists());
    // Cherry-pick conflict + abort.
    let _ = f.commit_file("base.txt", "main change\n", "main base change");
    let conflict_src = {
        assert!(f.git.checkout_branch(&f.root, "topic").unwrap().ok);
        let _ = f.commit_file("base.txt", "topic change\n", "topic base change");
        f.git.repo_info(&f.root).unwrap().head_full
    };
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let cp = f.git.cherry_pick(&f.root, &conflict_src).unwrap();
    assert!(!cp.ok);
    assert!(!cp.conflicts.is_empty());
    let cp_abort = f.git.cherry_pick_abort(&f.root).unwrap();
    assert!(cp_abort.ok, "{cp_abort:?}");
    assert_eq!(f.git.repo_info(&f.root).unwrap().state, RepoState::Normal);
    // Rebase conflict -> abort, then another conflict resolved -> continue.
    assert!(f.git.checkout_branch(&f.root, "topic").unwrap().ok);
    let rb = f.git.rebase(&f.root, "main").unwrap();
    assert!(!rb.ok);
    assert!(!rb.conflicts.is_empty());
    assert_eq!(f.git.repo_info(&f.root).unwrap().state, RepoState::Rebasing);
    assert!(f.git.rebase_abort(&f.root).unwrap().ok);
    assert_eq!(f.git.repo_info(&f.root).unwrap().state, RepoState::Normal);
    let rb = f.git.rebase(&f.root, "main").unwrap();
    assert!(!rb.ok);
    f.write("base.txt", "resolved\n");
    assert!(f.git.stage(&f.root, &["base.txt".into()]).unwrap().ok);
    let cont = f.git.rebase_continue(&f.root).unwrap();
    assert!(cont.ok, "rebase --continue failed: {cont:?}");
    assert_eq!(f.git.repo_info(&f.root).unwrap().state, RepoState::Normal);
    // Reset soft / mixed / hard on a tracked modification.
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let before = f.git.repo_info(&f.root).unwrap().head_full;
    let base_before = fs::read_to_string(f.root.join("base.txt")).unwrap();
    let _ = f.commit_file("base.txt", "reset target\n", "reset target");
    let soft = f.git.reset(&f.root, &before, ResetMode::Soft).unwrap();
    assert!(soft.ok, "{soft:?}");
    assert_eq!(f.git.repo_info(&f.root).unwrap().head_full, before);
    let st = f.git.status(&f.root).unwrap();
    assert!(st.staged.iter().any(|c| c.path == "base.txt"));
    let mixed = f.git.reset(&f.root, &before, ResetMode::Mixed).unwrap();
    assert!(mixed.ok, "{mixed:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(st.unstaged.iter().any(|c| c.path == "base.txt"));
    let hard = f.git.reset(&f.root, &before, ResetMode::Hard).unwrap();
    assert!(hard.ok, "{hard:?}");
    assert!(f.git.status(&f.root).unwrap().is_clean());
    assert_eq!(
        fs::read_to_string(f.root.join("base.txt")).unwrap(),
        base_before
    );
    // Merge --no-ff creates a true merge commit even when fast-forward is possible.
    assert!(f.git.create_branch(&f.root, "ff", None, true).unwrap().ok);
    let _ = f.commit_file("ff.txt", "ff\n", "ff commit");
    assert!(f.git.checkout_branch(&f.root, "main").unwrap().ok);
    let ff = f.git.merge(&f.root, "ff", true).unwrap();
    assert!(ff.ok, "{ff:?}");
    let log = f.git.history(&f.root, LogScope::All, 0).unwrap();
    assert!(log.commits.iter().any(|c| c.parents.len() == 2));
}

#[test]
fn init_clone_search_config_bookmarks_and_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let git = Git::discover().unwrap();
    assert!(git.init_repo(tmp.path(), "").is_err());
    assert!(git.init_repo(tmp.path(), "..").is_err());
    assert!(git.init_repo(tmp.path(), "a/b").is_err());
    // Existing non-empty non-repo dir is rejected; existing empty dir is fine.
    let nonempty = tmp.path().join("occupied");
    fs::create_dir_all(&nonempty).unwrap();
    fs::write(nonempty.join("x"), "x").unwrap();
    assert!(git.init_repo(tmp.path(), "occupied").is_err());
    fs::create_dir_all(tmp.path().join("empty-dir")).unwrap();
    let r = git.init_repo(tmp.path(), "empty-dir").unwrap();
    assert!(git.repo_info(&r).unwrap().is_empty);
    // Non-repository validation error.
    assert!(git.validate_repository(&nonempty).is_err());
    assert!(git
        .validate_repository(&tmp.path().join("missing"))
        .is_err());
    // Invalid clone URL/destination errors contain output.
    let e = git
        .clone_repo("not-a-real-repo", &tmp.path().join("bad-clone"), false)
        .unwrap_err();
    assert!(!e.message.is_empty());
    // Search + revision validation.
    let f = Fixture::new();
    f.commit_file("a.txt", "a\n", "Fix graph rendering");
    f.commit_file("b.txt", "b\n", "Add diff viewer");
    f.write("中文.txt", "中文内容\n");
    let _ = f.commit_file("c.txt", "c\n", "支持中文提交说明");
    let found = f
        .git
        .search_commits(&f.root, "DIFF", LogScope::All, 0)
        .unwrap();
    assert_eq!(found.commits.len(), 1);
    assert_eq!(found.commits[0].summary, "Add diff viewer");
    assert_graph(&found);
    let cn = f
        .git
        .search_commits(&f.root, "中文", LogScope::All, 0)
        .unwrap();
    assert_eq!(cn.commits.len(), 1);
    let by_hash = f
        .git
        .search_commits(
            &f.root,
            &f.git.repo_info(&f.root).unwrap().head_short,
            LogScope::Current,
            0,
        )
        .unwrap();
    assert_eq!(by_hash.commits.len(), 1);
    let empty = f.git.search_commits(&f.root, "", LogScope::All, 2).unwrap();
    assert_eq!(empty.commits.len(), 2);
    assert_graph(&empty);
    // Chinese filename in commit detail and file diff.
    let head = f.git.repo_info(&f.root).unwrap().head_full;
    let detail = f.git.commit_detail(&f.root, &head).unwrap();
    let cn_file = detail
        .files
        .iter()
        .find(|x| x.path == "中文.txt")
        .expect("unicode path in detail");
    assert_eq!(cn_file.status, FileStatus::Added);
    let d = f.git.commit_file_diff(&f.root, &head, "中文.txt").unwrap();
    assert_eq!(d.hunks[0].lines[0].content, "中文内容");
    // Bad revisions / paths beginning with '-' are rejected.
    assert!(f.git.commit_detail(&f.root, "--all").is_err());
    assert!(f.git.commit_file_diff(&f.root, &head, "-x").is_err());
    // Config: clamping, corrupt backup, private data dir.
    let data = tmp.path().join("data");
    let mut cfg = AppConfig::default();
    cfg.ui.sidebar_width = 9999.;
    cfg.ui.history_split = 0.01;
    cfg.ui.details_width = -5.;
    save_config(Some(&data), &cfg).unwrap();
    let loaded = load_config(Some(&data));
    assert_eq!(loaded.ui.sidebar_width, 420.);
    assert_eq!(loaded.ui.history_split, 0.30);
    assert_eq!(loaded.ui.details_width, 260.);
    fs::write(config_file(Some(&data)), "{ not json").unwrap();
    let fallback = load_config(Some(&data));
    assert_eq!(fallback, AppConfig::default());
    assert!(data.join("config.json.bak").exists());
    // Bookmarks: add via subdirectory, dedupe, prefix-free path, rename, remove.
    let mut cfg = AppConfig::default();
    fs::create_dir_all(f.root.join("src")).unwrap();
    fs::write(f.root.join("src/main.rs"), "fn main() {}\n").unwrap();
    let nested = f.root.join("src");
    let b1 = f
        .git
        .add_bookmark(&mut cfg, &nested, Some("work".into()))
        .unwrap();
    assert_eq!(b1.name, "repo");
    assert_eq!(b1.path, f.root);
    assert_eq!(b1.group.as_deref(), Some("work"));
    let b2 = f.git.add_bookmark(&mut cfg, &f.root, None).unwrap();
    assert_eq!(b1.id, b2.id);
    assert_eq!(cfg.bookmarks.len(), 1);
    assert!(f.git.rename_bookmark(&mut cfg, &b1.id, "Main Repo"));
    assert_eq!(cfg.bookmarks[0].name, "Main Repo");
    assert!(!f.git.rename_bookmark(&mut cfg, &b1.id, "   "));
    assert!(f.git.remove_bookmark(&mut cfg, &b1.id));
    assert!(cfg.bookmarks.is_empty());
    // Missing git program produces an error, not a panic.
    let bogus = Git::with_program(tmp.path().join("no-such-git.exe"));
    assert!(bogus.version().is_err());
    assert!(bogus.repo_info(&f.root).is_err());
    // relative_time boundaries.
    assert_eq!(Git::relative_time(100, 100), "");
    assert_eq!(Git::relative_time(100, 130), "刚刚");
    assert_eq!(Git::relative_time(100, 100 + 120), "2 分钟前");
    assert_eq!(Git::relative_time(100, 100 + 7200), "2 小时前");
    assert_eq!(Git::relative_time(100, 100 + 3 * 86400), "3 天前");
}

#[test]
fn demo_repository_matches_contract_and_has_clean_git_state() {
    let tmp = tempfile::tempdir().unwrap();
    let git = Git::discover().unwrap();
    let root = git
        .create_demo_repo(&tmp.path().join("rutree-demo"))
        .unwrap();
    assert!(!root.to_string_lossy().starts_with(r"\\?\"));
    assert!(root.join(".rutree-demo").exists());
    let snap = git.snapshot(&root, LogScope::All, 0).unwrap();
    assert_eq!(snap.info.path, root);
    assert_eq!(snap.info.current_branch.as_deref(), Some("main"));
    assert_eq!(snap.info.ahead, 1);
    assert_eq!(snap.info.behind, 0);
    assert_eq!(snap.info.default_remote.as_deref(), Some("origin"));
    assert_eq!(snap.info.state, RepoState::Normal);
    assert!(
        snap.history.commits.len() >= 24,
        "only {} commits",
        snap.history.commits.len()
    );
    assert_graph(&snap.history);
    assert!(snap.history.commits.iter().any(|c| c.parents.len() == 2));
    // No refs/stash leakage.
    assert!(snap
        .history
        .commits
        .iter()
        .all(|c| c.refs.iter().all(|r| r.name != "refs/stash")));
    // Multiple authors and deterministic, non-now commit dates for demo commits.
    let authors: std::collections::HashSet<&str> = snap
        .history
        .commits
        .iter()
        .map(|c| c.author_name.as_str())
        .collect();
    assert!(authors.len() >= 5, "{authors:?}");
    assert!(
        snap.history
            .commits
            .iter()
            .all(|c| c.commit_date.starts_with("2024-01-")),
        "{:?}",
        snap.history
            .commits
            .iter()
            .map(|c| &c.commit_date)
            .collect::<Vec<_>>()
    );
    // Refs for branches/tags/core commits.
    let head = &snap.history.commits[0];
    assert_eq!(head.summary, "Local work after release");
    assert!(head.refs.iter().any(|r| r.kind == RefKind::Head));
    assert!(head.parents.len() == 1);
    let local: Vec<&str> = snap
        .branches
        .iter()
        .filter(|b| !b.is_remote)
        .map(|b| b.name.as_str())
        .collect();
    for name in [
        "main",
        "develop",
        "feature/graph-lanes",
        "feature/diff-viewer",
    ] {
        assert!(local.contains(&name), "missing branch {name}: {local:?}");
    }
    let remote: Vec<String> = snap
        .branches
        .iter()
        .filter(|b| b.is_remote)
        .map(|b| b.display_name())
        .collect();
    assert!(remote.contains(&"origin/main".to_string()), "{remote:?}");
    assert!(remote.contains(&"origin/develop".to_string()), "{remote:?}");
    let main = snap
        .branches
        .iter()
        .find(|b| b.name == "main" && !b.is_remote)
        .unwrap();
    assert!(main.is_current && main.ahead == 1 && main.behind == 0);
    assert_eq!(main.upstream.as_deref(), Some("origin/main"));
    let develop = snap
        .branches
        .iter()
        .find(|b| b.name == "develop" && !b.is_remote)
        .unwrap();
    assert!(!develop.is_current);
    // Tags: v0.1.0 lightweight, v0.2.0 annotated.
    let t1 = snap
        .tags
        .iter()
        .find(|t| t.name == "v0.1.0")
        .expect("v0.1.0");
    let t2 = snap
        .tags
        .iter()
        .find(|t| t.name == "v0.2.0")
        .expect("v0.2.0");
    assert_eq!(t1.message, "Merge branch 'develop' into main");
    assert_eq!(t2.message, "RuTree 0.2 release");
    assert_eq!(raw(&root, &["cat-file", "-t", "v0.1.0"]), "commit");
    assert_eq!(raw(&root, &["cat-file", "-t", "v0.2.0"]), "tag");
    // Remote origin points at bare repo next to worktree.
    assert_eq!(snap.remotes.len(), 1);
    assert_eq!(snap.remotes[0].name, "origin");
    assert!(Path::new(&snap.remotes[0].fetch_url).is_dir());
    // Stash record.
    assert_eq!(snap.stashes.len(), 1);
    assert_eq!(snap.stashes[0].branch, "main");
    assert!(
        snap.stashes[0].message.contains("demo stash"),
        "{:?}",
        snap.stashes[0]
    );
    // Working tree: 2 staged, 2 unstaged, 1 untracked, no conflicts.
    assert_eq!(snap.status.staged.len(), 2, "{:?}", snap.status.staged);
    assert_eq!(snap.status.unstaged.len(), 2, "{:?}", snap.status.unstaged);
    assert_eq!(
        snap.status.untracked.len(),
        1,
        "{:?}",
        snap.status.untracked
    );
    assert!(snap.status.conflicts.is_empty());
    assert_eq!(snap.status.change_count(), 5);
    // Working diffs load.
    let sd = git
        .working_file_diff(&root, &snap.status.staged[0])
        .unwrap();
    assert!(!sd.hunks.is_empty());
    let ud = git
        .working_file_diff(&root, &snap.status.unstaged[0])
        .unwrap();
    assert!(
        !ud.hunks.is_empty(),
        "unstaged diff empty for {:?}",
        snap.status.unstaged[0]
    );
    assert!(ud.additions + ud.deletions > 0);
    let nt = snap
        .status
        .untracked
        .iter()
        .find(|c| c.path == "scratch.txt")
        .unwrap();
    let nd = git.working_file_diff(&root, nt).unwrap();
    assert_eq!(nd.additions, 2);
    // Recreating over a marked demo dir is allowed, but a non-empty unmarked dir is refused.
    let root2 = git
        .create_demo_repo(&tmp.path().join("rutree-demo"))
        .unwrap();
    assert_eq!(root2, root);
    let foreign = tmp.path().join("foreign");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("keep.txt"), "keep").unwrap();
    assert!(git.create_demo_repo(&foreign).is_err());
    assert!(foreign.join("keep.txt").exists());
    // Commit details + first-parent diffs work for the merged release commit.
    let merge = snap
        .history
        .commits
        .iter()
        .find(|c| c.summary.contains("feature/diff-viewer") && c.parents.len() == 2)
        .unwrap();
    let det = git.commit_detail(&root, &merge.id).unwrap();
    assert!(det.files.iter().any(|f| f.path == "src/diff_view.rs"));
    let fd = git
        .commit_file_diff(&root, &merge.id, "src/diff_view.rs")
        .unwrap();
    assert!(!fd.hunks.is_empty());
}

#[test]
fn discard_staged_rename_restores_original_and_removes_new_path() {
    let f = Fixture::new();
    let _ = f.commit_file("old.txt", "original content\n", "base");
    raw(&f.root, &["mv", "old.txt", "new.txt"]);
    let st = f.git.status(&f.root).unwrap();
    let rename = st
        .staged
        .iter()
        .find(|c| c.status == FileStatus::Renamed)
        .expect("staged rename");
    assert_eq!(rename.path, "new.txt");
    assert_eq!(rename.old_path.as_deref(), Some("old.txt"));
    let r = f.git.discard_tracked(&f.root, &["new.txt".into()]).unwrap();
    assert!(r.ok, "{r:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(
        st.is_clean(),
        "worktree should be clean after discarding rename: {st:?}"
    );
    assert!(f.root.join("old.txt").exists());
    assert!(!f.root.join("new.txt").exists());
}

#[test]
fn remote_urls_and_ref_names_that_look_like_options_are_rejected() {
    let f = Fixture::new();
    let _ = f.commit_file("a.txt", "a\n", "base");
    assert!(f.git.add_remote(&f.root, "origin", "--help").is_err());
    assert!(f.git.add_remote(&f.root, "origin", "").is_err());
    assert!(
        f.git
            .add_remote(&f.root, "origin", "C:/tmp/ok.git")
            .unwrap()
            .ok
    );
    assert!(f
        .git
        .set_remote_url(&f.root, "origin", "-upload-pack=x")
        .is_err());
    assert!(f.git.tag(&f.root, "--list", None, None).is_err());
    assert!(f.git.delete_branch(&f.root, "-D", false).is_err());
    assert!(f.git.cherry_pick(&f.root, "--abort").is_err());
    assert!(f.git.stash_apply(&f.root, 0).is_ok());
}

#[test]
fn literal_pathspecs_never_expand_wildcards_or_magic() {
    let f = Fixture::new();
    let _ = f.commit_file("a.txt", "tracked a\n", "base");
    let _ = f.commit_file("b.txt", "tracked b\n", "base b");
    f.write("pages/[id].tsx", "export default 1;\n");
    f.write("pages/i.tsx", "export default 2;\n");
    let _ = f.commit_file("pages/[id].tsx", "export default 1;\n", "pages");
    // Stage only the bracketed path; pages/i.tsx must stay unstaged.
    f.write("pages/[id].tsx", "export default 10;\n");
    f.write("pages/i.tsx", "export default 20;\n");
    assert!(f.git.stage(&f.root, &["pages/[id].tsx".into()]).unwrap().ok);
    let st = f.git.status(&f.root).unwrap();
    assert!(
        st.staged.iter().any(|c| c.path == "pages/[id].tsx"),
        "{st:?}"
    );
    assert!(!st.staged.iter().any(|c| c.path == "pages/i.tsx"), "{st:?}");
    assert!(st.unstaged.iter().any(|c| c.path == "pages/i.tsx"));
    // Discarding the bracketed file restores only it and leaves i.tsx modified.
    let r = f
        .git
        .discard_tracked(&f.root, &["pages/[id].tsx".into()])
        .unwrap();
    assert!(r.ok, "{r:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(st.is_clean() || !st.unstaged.iter().any(|c| c.path == "pages/[id].tsx"));
    assert!(st.unstaged.iter().any(|c| c.path == "pages/i.tsx"));
    assert!(f.root.join("pages/[id].tsx").exists());
    // Deleting untracked `[ab].txt` must not clean a.txt / b.txt.
    f.write("a.txt", "tracked a\n");
    f.write("b.txt", "tracked b\n");
    let _ = f
        .git
        .discard_tracked(&f.root, &["pages/i.tsx".into()])
        .unwrap();
    f.write("[ab].txt", "bracket untracked\n");
    f.write("a2.txt", "other\n");
    let r = f
        .git
        .delete_untracked(&f.root, &["[ab].txt".into()])
        .unwrap();
    assert!(r.ok, "{r:?}");
    assert!(!f.root.join("[ab].txt").exists());
    assert!(f.root.join("a.txt").exists());
    assert!(f.root.join("b.txt").exists());
    assert!(f.root.join("a2.txt").exists());
    let d = f.git.working_file_diff(
        &f.root,
        &FileChange {
            path: "[ab].txt".into(),
            old_path: None,
            status: FileStatus::Untracked,
            staged: false,
            additions: 0,
            deletions: 0,
        },
    );
    // The file was deleted; working_file_diff reports an error instead of reading wildcard matches.
    assert!(d.is_err());
}

#[test]
fn single_file_unstage_of_staged_rename_restores_both_index_entries() {
    let f = Fixture::new();
    let _ = f.commit_file("old.txt", "original\n", "base");
    raw(&f.root, &["mv", "old.txt", "new.txt"]);
    assert!(f
        .git
        .status(&f.root)
        .unwrap()
        .staged
        .iter()
        .any(|c| c.status == FileStatus::Renamed));
    let r = f.git.unstage(&f.root, &["new.txt".into()]).unwrap();
    assert!(r.ok, "{r:?}");
    let st = f.git.status(&f.root).unwrap();
    assert!(st.staged.is_empty(), "rename deletion left staged: {st:?}");
    assert!(!st.staged.iter().any(|c| c.path == "old.txt"));
    // The worktree still holds the user's rename: old.txt appears deleted and
    // new.txt untracked, but neither change remains staged.
    assert!(st.untracked.iter().any(|c| c.path == "new.txt"), "{st:?}");
}

#[test]
fn search_results_reuse_full_history_graph_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let git = Git::discover().unwrap();
    let root = git.init_repo(tmp.path(), "search-graph").unwrap();
    raw(&root, &["config", "user.name", "T"]);
    raw(&root, &["config", "user.email", "t@e"]);
    fs::write(root.join("a"), "0\n").unwrap();
    assert!(git.commit(&root, "root", false, true).unwrap().ok);
    assert!(
        git.create_branch(&root, "feature/alpha", None, true)
            .unwrap()
            .ok
    );
    for i in 1..=6 {
        fs::write(root.join(format!("f{i}")), format!("{i}\n")).unwrap();
        assert!(
            git.commit(&root, &format!("alpha work {i}"), false, true)
                .unwrap()
                .ok
        );
    }
    assert!(git.checkout_branch(&root, "main").unwrap().ok);
    for i in 1..=4 {
        fs::write(root.join(format!("m{i}")), format!("{i}\n")).unwrap();
        assert!(
            git.commit(&root, &format!("main work {i}"), false, true)
                .unwrap()
                .ok
        );
    }
    let full = git.history(&root, LogScope::All, 0).unwrap();
    assert_graph(&full);
    let found = git
        .search_commits(&root, "alpha", LogScope::All, 0)
        .unwrap();
    assert_eq!(found.commits.len(), 6);
    assert_eq!(found.graph.len(), found.commits.len());
    for (c, row) in found.commits.iter().zip(&found.graph) {
        let original = full
            .graph
            .iter()
            .find(|g| g.commit_id == c.id)
            .expect("row from full graph");
        assert_eq!(row, original);
        assert!(
            row.tops.len() <= 4,
            "sparse search must not invent lanes: {row:?}"
        );
    }
    let one = git
        .search_commits(&root, "alpha work 3", LogScope::All, 0)
        .unwrap();
    assert_eq!(one.commits.len(), 1);
    assert_eq!(one.graph.len(), 1);
    assert!(one.graph[0].tops.len() <= 4, "{:?}", one.graph[0]);
}

#[test]
fn remote_edit_updates_distinct_push_url_and_identity_configures_new_repo() {
    let (tmp, root, git, _bare) = setup_remote_fixture();
    raw(
        &root,
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            "https://example.invalid/push.git",
        ],
    );
    let before = git.remotes(&root).unwrap();
    let origin = before.iter().find(|r| r.name == "origin").unwrap();
    assert_ne!(origin.fetch_url, origin.push_url);
    let r = git
        .set_remote_url(&root, "origin", "https://example.invalid/new.git")
        .unwrap();
    assert!(r.ok, "{r:?}");
    let after = git.remotes(&root).unwrap();
    let origin = after.iter().find(|r| r.name == "origin").unwrap();
    assert_eq!(origin.fetch_url, "https://example.invalid/new.git");
    assert_eq!(origin.push_url, "https://example.invalid/new.git");

    let id_repo = git.init_repo(tmp.path(), "identity-repo").unwrap();
    git.configure_identity(&id_repo, Some("RuTree Tester"), Some("tester@example.com"))
        .unwrap();
    let info = git.repo_info(&id_repo).unwrap();
    assert_eq!(info.user_name.as_deref(), Some("RuTree Tester"));
    assert_eq!(info.user_email.as_deref(), Some("tester@example.com"));
    fs::write(id_repo.join("x"), "x\n").unwrap();
    let c = git
        .commit(&id_repo, "identity commit", false, true)
        .unwrap();
    assert!(c.ok, "{c:?}");
    let log = git.history(&id_repo, LogScope::Current, 0).unwrap();
    assert_eq!(log.commits[0].author_name, "RuTree Tester");
    assert_eq!(log.commits[0].author_email, "tester@example.com");
}

#[test]
fn config_tolerates_missing_fields_when_loading_older_files() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("partial");
    fs::create_dir_all(&data).unwrap();
    fs::write(
        config_file(Some(&data)),
        r#"{"bookmarks":[],"ui":{"theme":"dark","sidebar_width":300.0}}"#,
    )
    .unwrap();
    let cfg = load_config(Some(&data));
    assert_eq!(cfg.ui.theme, ThemeKind::Dark);
    assert_eq!(cfg.ui.sidebar_width, 300.0);
    assert!(cfg.ui.show_sidebar);
    assert_eq!(cfg.ui.active_tab, TabKind::History);
    assert!(cfg.bookmarks.is_empty());
    assert!(data.join("config.json").exists());
}
