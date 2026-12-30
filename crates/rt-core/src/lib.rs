//! RuTree core Git engine. All Git interaction is performed through the local git CLI.
mod config;
mod demo;
mod diff;
mod model;
mod process;
mod ssh;
pub use config::*;
pub use diff::parse_unified_diff;
pub use model::*;
use process::{
    canonical_path, clean_error, norm_path, parse_i64, parse_status_letter, path_arg, reject_arg,
};
pub use process::{Git, GitError, GitResult};
pub use ssh::*;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
pub const APP_NAME: &str = "RuTree";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

impl Git {
    pub fn validate_repository(&self, path: &Path) -> GitResult<RepoInfo> {
        self.repo_info(path)
    }
    pub fn repo_info(&self, path: &Path) -> GitResult<RepoInfo> {
        let root = self.repo_root(path)?;
        let show = |args: &[&str]| -> String {
            let a = args.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
            self.run(Some(&root), &a)
                .ok()
                .filter(|x| x.status)
                .map(|x| x.stdout.trim().to_string())
                .unwrap_or_default()
        };
        let is_bare = show(&["rev-parse", "--is-bare-repository"]) == "true";
        let gd = show(&["rev-parse", "--git-dir"]);
        let git_dir = {
            let p = PathBuf::from(&gd);
            if p.is_absolute() {
                p
            } else {
                root.join(p)
            }
        };
        let head = show(&["rev-parse", "HEAD"]);
        let branch = show(&["symbolic-ref", "--quiet", "--short", "HEAD"]);
        let detached = branch.is_empty() && !head.is_empty();
        let upstream = if branch.is_empty() {
            None
        } else {
            let u = show(&[
                "rev-parse",
                "--abbrev-ref",
                "--symbolic-full-name",
                "@{upstream}",
            ]);
            if u.is_empty() {
                None
            } else {
                Some(u)
            }
        };
        let (ahead, behind) = upstream
            .as_ref()
            .map(|_| self.ahead_behind(&root, "HEAD").unwrap_or((0, 0)))
            .unwrap_or((0, 0));
        let state = if git_dir.join("MERGE_HEAD").exists() {
            RepoState::Merging
        } else if git_dir.join("CHERRY_PICK_HEAD").exists() {
            RepoState::CherryPicking
        } else if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
            RepoState::Rebasing
        } else {
            RepoState::Normal
        };
        let rem = self.remotes(&root).unwrap_or_default();
        let default_remote = rem
            .iter()
            .find(|r| r.name == "origin")
            .or(rem.first())
            .map(|r| r.name.clone());
        let un = show(&["config", "--get", "user.name"]);
        let ue = show(&["config", "--get", "user.email"]);
        Ok(RepoInfo {
            path: root.clone(),
            git_dir,
            name: root
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("repository")
                .to_string(),
            is_bare,
            current_branch: (!branch.is_empty()).then_some(branch),
            head_full: head.clone(),
            head_short: head.chars().take(7).collect(),
            upstream,
            ahead,
            behind,
            detached,
            is_empty: head.is_empty(),
            state,
            default_remote,
            user_name: (!un.is_empty()).then_some(un),
            user_email: (!ue.is_empty()).then_some(ue),
        })
    }
    fn ahead_behind(&self, root: &Path, rev: &str) -> GitResult<(u32, u32)> {
        let a = vec![
            "rev-list".into(),
            "--left-right".into(),
            "--count".into(),
            format!("{}...@{{upstream}}", rev),
        ];
        let o = self.run(Some(root), &a)?;
        let mut x = o.stdout.split_whitespace();
        Ok((
            x.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            x.next().and_then(|s| s.parse().ok()).unwrap_or(0),
        ))
    }
    pub fn snapshot(&self, repo: &Path, scope: LogScope, limit: usize) -> GitResult<RepoSnapshot> {
        let info = self.repo_info(repo)?;
        let root = info.path.clone();
        let history = self.history(&root, scope, limit)?;
        let branches = self.branches(&root)?;
        let tags = self.tags(&root)?;
        let remotes = self.remotes(&root)?;
        let stashes = self.stashes(&root)?;
        let status = if info.is_bare {
            WorkingStatus::default()
        } else {
            self.status(&root)?
        };
        Ok(RepoSnapshot {
            info,
            history,
            branches,
            tags,
            remotes,
            stashes,
            status,
        })
    }
    pub fn history(&self, repo: &Path, scope: LogScope, limit: usize) -> GitResult<History> {
        let root = self.repo_root(repo)?;
        if self.repo_info(&root)?.is_empty {
            return Ok(History {
                commits: Vec::new(),
                graph: Vec::new(),
            });
        }
        let mut a = log_args(limit);
        if scope == LogScope::All {
            // Like SourceTree's "All Branches": include local/remote branches,
            // tags and HEAD, but never the internal refs/stash reflog entries.
            a.extend([
                "--branches".into(),
                "--remotes".into(),
                "--tags".into(),
                "HEAD".into(),
            ]);
        }
        self.parse_history(&root, a)
    }
    pub fn history_for(&self, repo: &Path, rev: &str, limit: usize) -> GitResult<History> {
        reject_arg(rev)?;
        let root = self.repo_root(repo)?;
        let mut a = log_args(limit);
        a.push(rev.into());
        self.parse_history(&root, a)
    }
    fn parse_history(&self, root: &Path, args: Vec<String>) -> GitResult<History> {
        let o = self.run(Some(root), &args)?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        let remote_names: Vec<String> = self
            .remotes(root)
            .map(|v| v.into_iter().map(|r| r.name).collect())
            .unwrap_or_default();
        let mut commits = Vec::new();
        for rec in o.stdout.split('\x1e').filter(|x| !x.trim().is_empty()) {
            let f: Vec<&str> = rec.splitn(14, '\x1f').collect();
            if f.len() < 14 {
                continue;
            }
            let refs = parse_refs(f[13], &remote_names);
            let id = f[0].trim().to_string();
            commits.push(Commit {
                id: id.clone(),
                short_id: f[1].trim().into(),
                parents: f[2].split_whitespace().map(str::to_string).collect(),
                summary: f[3].trim_end().into(),
                body: f[4].trim().trim_end().into(),
                author_name: f[5].into(),
                author_email: f[6].into(),
                author_time: parse_i64(Some(f[7])),
                author_date: f[8].into(),
                committer_name: f[9].into(),
                committer_email: f[10].into(),
                commit_time: parse_i64(Some(f[11])),
                commit_date: f[12].into(),
                is_head: refs.iter().any(|r| r.kind == RefKind::Head),
                refs,
            });
        }
        Ok(History {
            graph: build_graph(&commits),
            commits,
        })
    }
    pub fn search_commits(
        &self,
        repo: &Path,
        query: &str,
        scope: LogScope,
        limit: usize,
    ) -> GitResult<History> {
        let h = self.history(repo, scope, 0)?;
        let max = if limit == 0 { 1000 } else { limit };
        let q = query.to_lowercase();
        let mut commits = Vec::new();
        let mut graph = Vec::new();
        for (i, c) in h.commits.iter().enumerate() {
            if commits.len() >= max {
                break;
            }
            let matched = q.is_empty()
                || format!("{} {} {} {}", c.id, c.summary, c.body, c.author_name)
                    .to_lowercase()
                    .contains(&q);
            if matched {
                commits.push(c.clone());
                // Reuse the lane layout computed on the complete history. Rebuilding
                // the graph from a sparse subset would leave every missing parent
                // as a never-closing lane and make the graph grow without bound.
                if let Some(row) = h.graph.get(i) {
                    graph.push(row.clone());
                }
            }
        }
        Ok(History { commits, graph })
    }
    pub fn status(&self, repo: &Path) -> GitResult<WorkingStatus> {
        let root = self.repo_root(repo)?;
        let o = self.run(
            Some(&root),
            &[
                "status".into(),
                "--porcelain=v1".into(),
                "-z".into(),
                "--untracked-files=all".into(),
            ],
        )?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        let mut s = WorkingStatus::default();
        let mut it = o.stdout.split('\0');
        while let Some(rec) = it.next() {
            if rec.is_empty() {
                continue;
            }
            let b = rec.as_bytes();
            if b.len() < 3 {
                continue;
            }
            let x = b[0] as char;
            let y = b[1] as char;
            let p = norm_path(&rec[3..]);
            let mut old = None;
            if x == 'R' || x == 'C' || y == 'R' || y == 'C' {
                old = it.next().map(norm_path)
            }
            if x == '!' && y == '!' {
                continue;
            }
            let conflict = matches!((x, y), ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D'));
            if conflict {
                s.conflicts.push(FileChange {
                    path: p,
                    old_path: old,
                    status: FileStatus::Conflicted,
                    staged: false,
                    additions: 0,
                    deletions: 0,
                });
                continue;
            }
            if x != ' ' && x != '?' {
                s.staged.push(FileChange {
                    path: p.clone(),
                    old_path: old.clone(),
                    status: parse_status_letter(x as u8),
                    staged: true,
                    additions: 0,
                    deletions: 0,
                });
            }
            if y != ' ' && y != '?' {
                s.unstaged.push(FileChange {
                    path: p.clone(),
                    old_path: old.clone(),
                    status: parse_status_letter(y as u8),
                    staged: false,
                    additions: 0,
                    deletions: 0,
                });
            }
            if x == '?' && y == '?' {
                s.untracked.push(FileChange {
                    path: p,
                    old_path: None,
                    status: FileStatus::Untracked,
                    staged: false,
                    additions: 0,
                    deletions: 0,
                });
            }
        }
        let staged_stats = self.numstat(&root, true).unwrap_or_default();
        let unstaged_stats = self.numstat(&root, false).unwrap_or_default();
        for c in &mut s.staged {
            if let Some((a, d)) = staged_stats.get(&c.path) {
                c.additions = *a;
                c.deletions = *d;
            }
        }
        for c in &mut s.unstaged {
            if let Some((a, d)) = unstaged_stats.get(&c.path) {
                c.additions = *a;
                c.deletions = *d;
            }
        }
        const MAX_UNTRACKED_COUNT_BYTES: u64 = 1_000_000;
        for c in &mut s.untracked {
            let p = root.join(&c.path);
            // Only read reasonably small untracked files just to show a line count;
            // never load a huge untracked artifact into memory on every refresh.
            if let Ok(meta) = fs::metadata(&p) {
                if meta.is_file() && meta.len() <= MAX_UNTRACKED_COUNT_BYTES {
                    if let Ok(data) = fs::read_to_string(&p) {
                        c.additions = data.lines().count() as u32;
                    }
                }
            }
        }
        Ok(s)
    }
    fn numstat(&self, root: &Path, cached: bool) -> GitResult<HashMap<String, (u32, u32)>> {
        let mut a = vec!["diff".into(), "--numstat".into(), "-z".into(), "-M".into()];
        if cached {
            a.push("--cached".into());
        }
        a.push("--".into());
        let o = self.run(Some(root), &a)?;
        let mut out = HashMap::new();
        if !o.status {
            return Ok(out);
        }
        let mut it = o.stdout.split('\0');
        while let Some(rec) = it.next() {
            if rec.is_empty() {
                continue;
            }
            let f: Vec<&str> = rec.split('\t').collect();
            if f.len() < 3 {
                continue;
            }
            let adds = f[0].parse().unwrap_or(0);
            let dels = f[1].parse().unwrap_or(0);
            let path = if f[2].is_empty() {
                // Rename/copy record: "adds\tdels\t\0old\0new\0"
                let _old = it.next();
                it.next().unwrap_or("")
            } else {
                f[2]
            };
            out.insert(norm_path(path), (adds, dels));
        }
        Ok(out)
    }
    fn first_parent(&self, root: &Path, commit: &str) -> Option<String> {
        self.run(
            Some(root),
            &[
                "rev-parse".into(),
                "--verify".into(),
                format!("{}^1", commit),
            ],
        )
        .ok()
        .filter(|x| x.status)
        .map(|x| x.stdout.trim().to_string())
        .filter(|x| !x.is_empty())
    }
    pub fn commit_detail(&self, repo: &Path, commit: &str) -> GitResult<CommitDetail> {
        reject_arg(commit)?;
        let h = self.history_for(repo, commit, 1)?;
        let c = h.commits.into_iter().next().ok_or_else(|| GitError {
            message: "提交不存在".into(),
        })?;
        let root = self.repo_root(repo)?;
        let parent = self.first_parent(&root, commit);
        // Merge commits are compared against their first parent; root commits
        // are compared against the empty tree via `git show --root`.
        let mut a: Vec<String> = if let Some(p) = &parent {
            vec![
                "diff".into(),
                "--no-ext-diff".into(),
                "-M".into(),
                "-z".into(),
                "--name-status".into(),
                p.clone(),
                commit.into(),
            ]
        } else {
            vec![
                "show".into(),
                "--format=".into(),
                "--root".into(),
                "-M".into(),
                "-z".into(),
                "--name-status".into(),
                commit.into(),
            ]
        };
        let o = self.run(Some(&root), &a)?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        let mut files = Vec::new();
        let mut it = o.stdout.split('\0');
        while let Some(code) = it.next() {
            if code.is_empty() {
                continue;
            }
            let first = code.chars().next().unwrap_or(' ');
            if !first.is_ascii_alphabetic() {
                continue;
            }
            let renamed = first == 'R' || first == 'C';
            let (st, path, old) = if renamed {
                let old = it.next().unwrap_or("").to_string();
                let new = it.next().unwrap_or("").to_string();
                (
                    if first == 'R' {
                        FileStatus::Renamed
                    } else {
                        FileStatus::Copied
                    },
                    new,
                    Some(old),
                )
            } else {
                (
                    parse_status_letter(first as u8),
                    it.next().unwrap_or("").to_string(),
                    None,
                )
            };
            if path.is_empty() {
                continue;
            }
            files.push(FileChange {
                path: norm_path(&path),
                old_path: old.map(|x| norm_path(&x)),
                status: st,
                staged: false,
                additions: 0,
                deletions: 0,
            });
        }
        a.clear();
        if let Some(p) = &parent {
            a.extend([
                "diff".into(),
                "--no-ext-diff".into(),
                "--numstat".into(),
                "-M".into(),
                "-z".into(),
                p.clone(),
                commit.into(),
            ]);
        } else {
            a.extend([
                "show".into(),
                "--format=".into(),
                "--root".into(),
                "--numstat".into(),
                "-M".into(),
                "-z".into(),
                commit.into(),
            ]);
        }
        let stats = self.run(Some(&root), &a)?;
        if stats.status {
            let mut sit = stats.stdout.split('\0');
            while let Some(rec) = sit.next() {
                if rec.is_empty() {
                    continue;
                }
                let f: Vec<&str> = rec.split('\t').collect();
                if f.len() < 3 {
                    continue;
                }
                let adds = f[0].parse().unwrap_or(0);
                let dels = f[1].parse().unwrap_or(0);
                let p = if f[2].is_empty() {
                    // Rename/copy records: "adds\tdels\t\0old\0new\0"
                    let _old = sit.next();
                    sit.next().unwrap_or("")
                } else {
                    f[2]
                };
                let p = norm_path(p);
                if let Some(file) = files
                    .iter_mut()
                    .find(|x| x.path == p || x.old_path.as_deref() == Some(p.as_str()))
                {
                    file.additions = adds;
                    file.deletions = dels;
                }
            }
        }
        Ok(CommitDetail { commit: c, files })
    }
    pub fn commit_file_diff(&self, repo: &Path, commit: &str, path: &str) -> GitResult<FileDiff> {
        reject_arg(commit)?;
        reject_arg(path)?;
        let detail = self.commit_detail(repo, commit)?;
        let wanted = norm_path(path);
        let change = detail
            .files
            .iter()
            .find(|f| f.path == wanted || f.old_path.as_deref() == Some(wanted.as_str()));
        let status = change.map(|f| f.status).unwrap_or(FileStatus::Modified);
        let old_path = change.and_then(|f| f.old_path.clone());
        let display_path = change
            .map(|f| f.path.clone())
            .unwrap_or_else(|| wanted.clone());
        let root = self.repo_root(repo)?;
        let parent = self.first_parent(&root, commit);
        let mut a: Vec<String> = if let Some(p) = &parent {
            vec![
                "diff".into(),
                "--no-ext-diff".into(),
                "--no-color".into(),
                "-M".into(),
                "-U3".into(),
                p.clone(),
                commit.into(),
            ]
        } else {
            vec![
                "show".into(),
                "--format=".into(),
                "--root".into(),
                "--no-ext-diff".into(),
                "--no-color".into(),
                "-M".into(),
                "-U3".into(),
                commit.into(),
            ]
        };
        a.push("--".into());
        a.push(display_path.clone());
        if let Some(old) = &old_path {
            if old != &display_path {
                a.push(old.clone());
            }
        }
        let o = self.run(Some(&root), &a)?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        Ok(parse_unified_diff(
            &o.stdout,
            &display_path,
            old_path.as_deref(),
            status,
        ))
    }
    pub fn working_file_diff(&self, repo: &Path, change: &FileChange) -> GitResult<FileDiff> {
        let root = self.repo_root(repo)?;
        const MAX_DIFF_BYTES: usize = 1_000_000;
        if change.status == FileStatus::Untracked {
            let p = root.join(&change.path);
            let mut fd = FileDiff {
                path: change.path.clone(),
                old_path: None,
                status: FileStatus::Untracked,
                is_binary: false,
                is_too_large: false,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                note: None,
            };
            // Check the size from metadata before reading so multi-gigabyte
            // untracked artifacts are never loaded into memory.
            if let Ok(meta) = fs::metadata(&p) {
                if meta.len() > MAX_DIFF_BYTES as u64 {
                    fd.is_too_large = true;
                    fd.note = Some("文件过大，无法显示差异".into());
                    return Ok(fd);
                }
            }
            let bytes = fs::read(&p).map_err(|e| GitError {
                message: format!("无法读取 {}: {e}", change.path),
            })?;
            if bytes.len() > MAX_DIFF_BYTES {
                fd.is_too_large = true;
                fd.note = Some("文件过大，无法显示差异".into());
                return Ok(fd);
            }
            let Ok(data) = std::str::from_utf8(&bytes) else {
                fd.is_binary = true;
                fd.note = Some("二进制文件".into());
                return Ok(fd);
            };
            if data.contains('\0') {
                fd.is_binary = true;
                fd.note = Some("二进制文件".into());
                return Ok(fd);
            }
            if data.is_empty() {
                fd.note = Some("空文件".into());
                return Ok(fd);
            }
            let n = data.lines().count() as u32;
            let mut text = format!("@@ -0,0 +1,{} @@\n", n);
            for line in data.lines() {
                text.push('+');
                text.push_str(line.strip_suffix('\r').unwrap_or(line));
                text.push('\n');
            }
            let parsed = parse_unified_diff(&text, &change.path, None, FileStatus::Untracked);
            fd.hunks = parsed.hunks;
            fd.additions = parsed.additions;
            fd.deletions = parsed.deletions;
            return Ok(fd);
        }
        if change.status == FileStatus::Conflicted {
            // Combined diffs (diff --cc) use `@@@` headers that the unified parser
            // does not understand. Show the worktree file, including conflict
            // markers, as context lines so the user can inspect and edit it.
            let p = root.join(&change.path);
            let mut fd = FileDiff {
                path: change.path.clone(),
                old_path: change.old_path.clone(),
                status: FileStatus::Conflicted,
                is_binary: false,
                is_too_large: false,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                note: Some("合并冲突：请解决冲突标记，然后将文件标记为已解决".into()),
            };
            if let Ok(meta) = fs::metadata(&p) {
                if meta.len() > MAX_DIFF_BYTES as u64 {
                    fd.is_too_large = true;
                    fd.note = Some("文件过大，无法显示差异".into());
                    return Ok(fd);
                }
            }
            let bytes = fs::read(&p).unwrap_or_default();
            if bytes.len() > MAX_DIFF_BYTES {
                fd.is_too_large = true;
                fd.note = Some("文件过大，无法显示差异".into());
                return Ok(fd);
            }
            let Ok(data) = std::str::from_utf8(&bytes) else {
                fd.is_binary = true;
                fd.note = Some("二进制文件存在冲突".into());
                return Ok(fd);
            };
            if data.contains('\0') {
                fd.is_binary = true;
                fd.note = Some("二进制文件存在冲突".into());
                return Ok(fd);
            }
            let lines: Vec<DiffLine> = data
                .lines()
                .enumerate()
                .map(|(i, l)| {
                    let n = i as u32 + 1;
                    DiffLine {
                        kind: DiffLineKind::Context,
                        old_line: Some(n),
                        new_line: Some(n),
                        content: l.strip_suffix('\r').unwrap_or(l).to_string(),
                    }
                })
                .collect();
            if !lines.is_empty() {
                let count = lines.len() as u32;
                fd.hunks.push(DiffHunk {
                    old_start: 1,
                    old_lines: count,
                    new_start: 1,
                    new_lines: count,
                    header: "合并冲突（工作区文件）".into(),
                    lines,
                });
            }
            return Ok(fd);
        }
        let mut a = vec![
            "diff".into(),
            "--no-ext-diff".into(),
            "--no-color".into(),
            "-M".into(),
            "-U3".into(),
        ];
        if change.staged {
            a.push("--cached".into())
        }
        a.push("--".into());
        a.push(path_arg(&change.path));
        if let Some(old) = &change.old_path {
            if old != &change.path {
                a.push(path_arg(old));
            }
        }
        let o = self.run(Some(&root), &a)?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        Ok(parse_unified_diff(
            &o.stdout,
            &change.path,
            change.old_path.as_deref(),
            change.status,
        ))
    }
    pub fn relative_time(unix_secs: i64, now_secs: i64) -> String {
        let d = now_secs - unix_secs;
        if d <= 0 {
            return String::new();
        }
        if d < 60 {
            "刚刚".into()
        } else if d < 3600 {
            format!("{} 分钟前", d / 60)
        } else if d < 86400 {
            format!("{} 小时前", d / 3600)
        } else {
            format!("{} 天前", d / 86400)
        }
    }
    pub fn branches(&self, repo: &Path) -> GitResult<Vec<Branch>> {
        let root = self.repo_root(repo)?;
        let o=self.run(Some(&root),&["for-each-ref".into(),"--format=%(refname)\x1f%(refname:short)\x1f%(upstream:short)\x1f%(objectname)\x1f%(subject)\x1f%(authorname)\x1f%(committerdate:unix)\x1f%(committerdate:format-local:%Y-%m-%d %H:%M)\x1f%(upstream:track)".into(),"refs/heads".into(),"refs/remotes".into()])?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        // Avoid a full repo_info() round-trip just to learn the current branch.
        let cur = self
            .run(
                Some(&root),
                &[
                    "symbolic-ref".into(),
                    "--quiet".into(),
                    "--short".into(),
                    "HEAD".into(),
                ],
            )
            .ok()
            .filter(|x| x.status)
            .map(|x| x.stdout.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut v = Vec::new();
        for l in o.stdout.lines() {
            let f: Vec<&str> = l.split('\x1f').collect();
            if f.len() < 9 {
                continue;
            }
            let full = f[0].to_string();
            if full.ends_with("/HEAD") {
                continue;
            }
            let remote = full
                .strip_prefix("refs/remotes/")
                .and_then(|x| x.split('/').next())
                .map(str::to_string);
            let is_remote = full.starts_with("refs/remotes/");
            let name = if is_remote {
                full.strip_prefix("refs/remotes/")
                    .unwrap_or(&full)
                    .split_once('/')
                    .map(|x| x.1)
                    .unwrap_or("")
                    .to_string()
            } else {
                f[1].to_string()
            };
            let upstream = (!f[2].is_empty()).then_some(f[2].to_string());
            // `%(upstream:track)` gives "[ahead 1, behind 2]" / "[gone]" without
            // spawning one `git rev-list` per branch.
            let (ahead, behind) = if !is_remote && upstream.is_some() {
                parse_track(f[8])
            } else {
                (0, 0)
            };
            let id = f[3].to_string();
            v.push(Branch {
                name,
                full_ref: full.clone(),
                is_remote,
                remote,
                is_current: !is_remote && cur.as_deref() == Some(f[1]),
                upstream,
                ahead,
                behind,
                tip_id: id.clone(),
                tip_short: id.chars().take(7).collect(),
                summary: f[4].to_string(),
                author_name: f[5].to_string(),
                commit_time: parse_i64(Some(f[6])),
                commit_date: f[7].to_string(),
            });
        }
        v.sort_by_key(|b| (b.is_remote, b.display_name()));
        Ok(v)
    }
    pub fn tags(&self, repo: &Path) -> GitResult<Vec<Tag>> {
        let root = self.repo_root(repo)?;
        let o=self.run(Some(&root),&["for-each-ref".into(),"--sort=refname".into(),"--format=%(refname)\x1f%(refname:strip=2)\x1f%(objectname)\x1f%(*objectname)\x1f%(creatordate:unix)\x1f%(creatordate:format-local:%Y-%m-%d %H:%M)\x1f%(creator)\x1f%(subject)".into(),"refs/tags".into()])?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        let mut v = Vec::new();
        for l in o.stdout.lines() {
            let f: Vec<&str> = l.split('\x1f').collect();
            if f.len() < 8 {
                continue;
            }
            // Annotated tags dereference to their commit in %(*objectname);
            // lightweight tags are already commits and leave that field empty.
            let id = if f[3].is_empty() { f[2] } else { f[3] }.to_string();
            let author = f[6].split(" <").next().unwrap_or("").to_string();
            v.push(Tag {
                name: f[1].into(),
                full_ref: f[0].into(),
                target_id: id.clone(),
                target_short: id.chars().take(7).collect(),
                message: f[7].into(),
                author_name: author,
                time: parse_i64(Some(f[4])),
                date: f[5].to_string(),
            });
        }
        Ok(v)
    }
    pub fn remotes(&self, repo: &Path) -> GitResult<Vec<Remote>> {
        let root = self.repo_root(repo)?;
        let o = self.run(Some(&root), &["remote".into(), "-v".into()])?;
        if !o.status {
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        let mut v = Vec::new();
        for l in o.stdout.lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() >= 3 && f[2] == "(fetch)" {
                let push = o
                    .stdout
                    .lines()
                    .find(|x| x.split_whitespace().next() == Some(f[0]) && x.contains("(push)"))
                    .and_then(|x| x.split_whitespace().nth(1))
                    .unwrap_or(f[1]);
                v.push(Remote {
                    name: f[0].into(),
                    fetch_url: f[1].into(),
                    push_url: push.into(),
                });
            }
        }
        Ok(v)
    }
    pub fn stashes(&self, repo: &Path) -> GitResult<Vec<Stash>> {
        let root = self.repo_root(repo)?;
        let o = self.run(
            Some(&root),
            &[
                "log".into(),
                "--date=format-local:%Y-%m-%d %H:%M".into(),
                "--format=%H\x1f%gd\x1f%gs\x1f%ct\x1f%cd\x1e".into(),
                "-g".into(),
                "refs/stash".into(),
            ],
        )?;
        if !o.status {
            let err = o.stderr.to_ascii_lowercase();
            let empty_ok = o.stdout.trim().is_empty()
                && (err.contains("unknown revision")
                    || err.contains("bad revision")
                    || err.contains("does not have any commits"));
            if empty_ok {
                return Ok(Vec::new());
            }
            return Err(GitError {
                message: clean_error(&o),
            });
        }
        let mut v = Vec::new();
        for (i, r) in o
            .stdout
            .split('\x1e')
            .filter(|x| !x.trim().is_empty())
            .enumerate()
        {
            let f: Vec<&str> = r.split('\x1f').collect();
            if f.len() < 5 {
                continue;
            }
            let msg = f[2].trim();
            let branch = msg
                .strip_prefix("WIP on ")
                .and_then(|x| x.split(':').next())
                .or_else(|| msg.strip_prefix("On ").and_then(|x| x.split(':').next()))
                .unwrap_or("")
                .to_string();
            let ts = parse_i64(Some(f[3]));
            v.push(Stash {
                index: i,
                selector: format!("stash@{{{}}}", i),
                id: f[0].trim().into(),
                message: msg.into(),
                branch,
                time: ts,
                date: f[4].trim().to_string(),
            });
        }
        Ok(v)
    }
    pub fn stage(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome> {
        self.path_op(repo, "add", paths, "已暂存")
    }
    pub fn unstage(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome> {
        let root = self.repo_root(repo)?;
        let head = self
            .run(
                Some(&root),
                &["rev-parse".into(), "--verify".into(), "HEAD".into()],
            )
            .map(|x| x.status)
            .unwrap_or(false);
        if paths.is_empty() && head {
            // Whole-index unstage handles renames correctly (a pathspec reset of
            // only the new name would leave the old name's deletion staged).
            return self.outcome(
                repo,
                &["reset".into(), "-q".into(), "HEAD".into()],
                "已取消暂存",
            );
        }
        let cmd = if head { "reset" } else { "rm" };
        let mut a = vec![cmd.into()];
        if head {
            a.push("-q".into());
            a.push("HEAD".into())
        } else {
            a.extend(["--cached".into(), "-r".into(), "-q".into()])
        }
        a.push("--".into());
        let mut selected = paths.to_vec();
        if selected.is_empty() {
            // `unstage_all`: collect every staged path (works for both normal
            // and unborn-HEAD repositories).
            let st = self.status(&root)?;
            selected.extend(st.staged.into_iter().map(|x| x.path));
        }
        if selected.is_empty() {
            return Ok(OpOutcome {
                ok: true,
                summary: "没有可取消暂存的更改".into(),
                ..Default::default()
            });
        }
        // `git reset HEAD --` with no paths would reset the whole index; passing
        // the explicit staged list keeps the behaviour identical to per-file unstage.
        if paths.is_empty() {
            return self.unstage(repo, &selected);
        }
        if head {
            // A staged rename is two index entries (delete old + add new). The UI
            // passes the new path, so include the old path as well; otherwise the
            // staged deletion would be left behind.
            let st = self.status(&root)?;
            for ch in &st.staged {
                if let Some(old) = &ch.old_path {
                    let wants = selected.iter().any(|p| norm_path(p) == ch.path);
                    let has_old = selected.iter().any(|p| norm_path(p) == *old);
                    if wants && !has_old {
                        selected.push(old.clone());
                    }
                }
            }
        }
        for p in selected {
            reject_arg(&p)?;
            a.push(path_arg(&p))
        }
        self.outcome(repo, &a, "已取消暂存")
    }
    pub fn stage_all(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.outcome(repo, &["add".into(), "-A".into()], "已暂存全部更改")
    }
    pub fn unstage_all(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.unstage(repo, &[])
    }
    fn path_op(&self, repo: &Path, cmd: &str, paths: &[String], ok: &str) -> GitResult<OpOutcome> {
        if paths.is_empty() {
            return Ok(OpOutcome {
                ok: true,
                summary: "没有指定文件".into(),
                ..Default::default()
            });
        }
        let mut a = vec![cmd.into()];
        if cmd == "add" {
            a.push("--".into())
        }
        for p in paths {
            reject_arg(p)?;
            a.push(path_arg(p))
        }
        self.outcome(repo, &a, ok)
    }
    pub fn discard_tracked(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome> {
        let root = self.repo_root(repo)?;
        let st = self.status(&root)?;
        let staged_set: std::collections::HashSet<String> =
            st.staged.iter().map(|x| x.path.clone()).collect();
        let has_head = self
            .run(
                Some(&root),
                &["rev-parse".into(), "--verify".into(), "HEAD".into()],
            )
            .map(|x| x.status)
            .unwrap_or(false);
        let head_files: std::collections::HashSet<String> = if has_head {
            self.run(
                Some(&root),
                &[
                    "ls-tree".into(),
                    "-r".into(),
                    "--name-only".into(),
                    "-z".into(),
                    "HEAD".into(),
                ],
            )
            .map(|o| {
                o.stdout
                    .split('\0')
                    .filter(|x| !x.is_empty())
                    .map(norm_path)
                    .collect()
            })
            .unwrap_or_default()
        } else {
            std::collections::HashSet::new()
        };
        let mut selected = paths.to_vec();
        if selected.is_empty() {
            selected.extend(st.staged.iter().map(|x| x.path.clone()));
            selected.extend(st.unstaged.iter().map(|x| x.path.clone()));
        }
        // Plan the discard per path:
        // - tracked in HEAD (modified / deleted / staged modification): reset index
        //   then `checkout HEAD --` to restore the committed content;
        // - staged new file: reset removes it from the index and leaves it untracked;
        // - staged rename old -> new: restore old from HEAD, remove the new path;
        // - untracked-only paths are ignored (use delete_untracked).
        if !has_head {
            let mut selected: Vec<String> = Vec::new();
            for p in paths {
                reject_arg(p)?;
                let p = path_arg(p);
                if staged_set.contains(&p) && !selected.contains(&p) {
                    selected.push(p);
                }
            }
            if selected.is_empty() {
                return Ok(OpOutcome {
                    ok: true,
                    summary: "没有可丢弃的更改".into(),
                    ..Default::default()
                });
            }
            let mut a = vec![
                "rm".into(),
                "--cached".into(),
                "-r".into(),
                "-q".into(),
                "--".into(),
            ];
            a.extend(selected);
            return self.outcome(repo, &a, "已取消暂存");
        }
        let mut reset_paths: Vec<String> = Vec::new();
        let mut checkout_paths: Vec<String> = Vec::new();
        let mut remove_files: Vec<String> = Vec::new();
        for p in selected {
            reject_arg(&p)?;
            let p = path_arg(&p);
            if let Some(ch) = st.staged.iter().find(|c| c.path == p) {
                if let Some(old) = &ch.old_path {
                    if head_files.contains(old) {
                        if !reset_paths.contains(&p) {
                            reset_paths.push(p.clone());
                        }
                        if !reset_paths.contains(old) {
                            reset_paths.push(old.clone());
                        }
                        if !checkout_paths.contains(old) {
                            checkout_paths.push(old.clone());
                        }
                        if !remove_files.contains(&p) {
                            remove_files.push(p.clone());
                        }
                        continue;
                    }
                }
            }
            if head_files.contains(&p) {
                if !reset_paths.contains(&p) {
                    reset_paths.push(p.clone());
                }
                if !checkout_paths.contains(&p) {
                    checkout_paths.push(p.clone());
                }
            } else if staged_set.contains(&p) && !reset_paths.contains(&p) {
                reset_paths.push(p.clone());
            }
        }
        if reset_paths.is_empty() {
            return Ok(OpOutcome {
                ok: true,
                summary: "没有可丢弃的更改".into(),
                ..Default::default()
            });
        }
        let mut reset = vec!["reset".into(), "-q".into(), "HEAD".into(), "--".into()];
        reset.extend(reset_paths);
        let r = self.outcome(repo, &reset, "")?;
        if !r.ok {
            return Ok(r);
        }
        if !checkout_paths.is_empty() {
            let mut checkout = vec!["checkout".into(), "HEAD".into(), "--".into()];
            checkout.extend(checkout_paths);
            let c = self.outcome(repo, &checkout, "已丢弃更改")?;
            if !c.ok {
                return Ok(c);
            }
        }
        for rel in &remove_files {
            let p = root.join(rel);
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
        Ok(OpOutcome {
            ok: true,
            summary: "已丢弃更改".into(),
            ..Default::default()
        })
    }
    pub fn delete_untracked(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome> {
        let root = self.repo_root(repo)?;
        let allowed: std::collections::HashSet<String> = self
            .status(&root)?
            .untracked
            .into_iter()
            .map(|x| x.path)
            .collect();
        let mut a = vec!["clean".into(), "-f".into(), "-q".into(), "--".into()];
        for p in paths {
            reject_arg(p)?;
            if allowed.contains(&norm_path(p)) {
                a.push(path_arg(p))
            }
        }
        if a.len() == 4 {
            return Ok(OpOutcome {
                ok: true,
                summary: "没有可删除的未跟踪文件".into(),
                ..Default::default()
            });
        }
        self.outcome(repo, &a, "已删除未跟踪文件")
    }
    pub fn commit(
        &self,
        repo: &Path,
        message: &str,
        amend: bool,
        stage_all: bool,
    ) -> GitResult<OpOutcome> {
        if message.trim().is_empty() {
            return Ok(OpOutcome {
                ok: false,
                summary: "提交说明不能为空".into(),
                ..Default::default()
            });
        }
        if stage_all {
            // `stage_all` reports git failures as Ok(ok:false); never continue to
            // commit a stale index when staging everything did not actually succeed.
            let staged = self.stage_all(repo)?;
            if !staged.ok {
                return Ok(staged);
            }
        }
        let mut a = vec!["commit".into(), "-m".into(), message.into()];
        if amend {
            a.push("--amend".into())
        }
        self.outcome(repo, &a, "提交成功")
    }
    pub fn create_branch(
        &self,
        repo: &Path,
        name: &str,
        start: Option<&str>,
        checkout: bool,
    ) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        let mut a = if checkout {
            vec!["switch".into(), "-c".into(), name.into()]
        } else {
            vec!["branch".into(), name.into()]
        };
        if let Some(s) = start {
            reject_arg(s)?;
            a.push(s.into())
        }
        self.outcome(repo, &a, "分支创建成功")
    }
    pub fn delete_branch(&self, repo: &Path, name: &str, force: bool) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        self.outcome(
            repo,
            &[
                "branch".into(),
                if force { "-D".into() } else { "-d".into() },
                name.into(),
            ],
            "分支已删除",
        )
    }
    pub fn rename_branch(&self, repo: &Path, old: &str, new: &str) -> GitResult<OpOutcome> {
        reject_arg(old)?;
        reject_arg(new)?;
        self.outcome(
            repo,
            &["branch".into(), "-m".into(), old.into(), new.into()],
            "分支已重命名",
        )
    }
    pub fn checkout_branch(&self, repo: &Path, name: &str) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        self.outcome(repo, &["switch".into(), name.into()], "已切换分支")
    }
    pub fn checkout_remote(
        &self,
        repo: &Path,
        remote_branch: &str,
        local_name: Option<&str>,
    ) -> GitResult<OpOutcome> {
        reject_arg(remote_branch)?;
        let name = local_name
            .map(str::to_string)
            .or_else(|| {
                remote_branch
                    .split_once('/')
                    .map(|x| x.1)
                    .or(Some(remote_branch))
                    .map(str::to_string)
            })
            .unwrap();
        reject_arg(&name)?;
        self.outcome(
            repo,
            &[
                "switch".into(),
                "-c".into(),
                name,
                "--track".into(),
                remote_branch.into(),
            ],
            "已检出远程分支",
        )
    }
    pub fn checkout_commit(&self, repo: &Path, commit: &str) -> GitResult<OpOutcome> {
        reject_arg(commit)?;
        self.outcome(
            repo,
            &["switch".into(), "--detach".into(), commit.into()],
            "已切换到提交",
        )
    }
    pub fn merge(&self, repo: &Path, target: &str, no_ff: bool) -> GitResult<OpOutcome> {
        reject_arg(target)?;
        let mut a = vec!["merge".into()];
        if no_ff {
            a.push("--no-ff".into())
        }
        a.push(target.into());
        self.outcome(repo, &a, "合并完成")
    }
    pub fn merge_abort(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.outcome(repo, &["merge".into(), "--abort".into()], "已取消合并")
    }
    pub fn rebase(&self, repo: &Path, onto: &str) -> GitResult<OpOutcome> {
        reject_arg(onto)?;
        self.outcome(repo, &["rebase".into(), onto.into()], "变基完成")
    }
    pub fn rebase_continue(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.outcome(repo, &["rebase".into(), "--continue".into()], "变基继续")
    }
    pub fn rebase_abort(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.outcome(repo, &["rebase".into(), "--abort".into()], "已取消变基")
    }
    pub fn cherry_pick(&self, repo: &Path, commit: &str) -> GitResult<OpOutcome> {
        reject_arg(commit)?;
        self.outcome(repo, &["cherry-pick".into(), commit.into()], "拣选完成")
    }
    pub fn cherry_pick_continue(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.outcome(
            repo,
            &["cherry-pick".into(), "--continue".into()],
            "拣选继续",
        )
    }
    pub fn cherry_pick_abort(&self, repo: &Path) -> GitResult<OpOutcome> {
        self.outcome(
            repo,
            &["cherry-pick".into(), "--abort".into()],
            "已取消拣选",
        )
    }
    pub fn reset(&self, repo: &Path, commit: &str, mode: ResetMode) -> GitResult<OpOutcome> {
        reject_arg(commit)?;
        let m = match mode {
            ResetMode::Soft => "--soft",
            ResetMode::Mixed => "--mixed",
            ResetMode::Hard => "--hard",
        };
        self.outcome(repo, &["reset".into(), m.into(), commit.into()], "重置完成")
    }
    pub fn tag(
        &self,
        repo: &Path,
        name: &str,
        message: Option<&str>,
        target: Option<&str>,
    ) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        let mut a = vec!["tag".into()];
        if let Some(m) = message.filter(|x| !x.is_empty()) {
            a.extend(["-a".into(), "-m".into(), m.into()])
        }
        a.push(name.into());
        if let Some(t) = target {
            reject_arg(t)?;
            a.push(t.into())
        }
        self.outcome(repo, &a, "标签已创建")
    }
    pub fn delete_tag(&self, repo: &Path, name: &str) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        self.outcome(
            repo,
            &["tag".into(), "-d".into(), name.into()],
            "标签已删除",
        )
    }
    pub fn stash_push(
        &self,
        repo: &Path,
        message: &str,
        include_untracked: bool,
    ) -> GitResult<OpOutcome> {
        let mut a = vec!["stash".into(), "push".into()];
        if include_untracked {
            a.push("-u".into())
        }
        if !message.is_empty() {
            a.extend(["-m".into(), message.into()])
        }
        let mut out = self.outcome(repo, &a, "已储藏更改")?;
        // `git stash push` exits 0 with this notice when there is nothing to save.
        if out.ok
            && out
                .output
                .to_ascii_lowercase()
                .contains("no local changes to save")
        {
            out.ok = false;
            out.summary = "没有可储藏的本地更改".into();
        }
        Ok(out)
    }
    fn stash_op(&self, repo: &Path, op: &str, index: usize, summary: &str) -> GitResult<OpOutcome> {
        self.outcome(
            repo,
            &["stash".into(), op.into(), format!("stash@{{{}}}", index)],
            summary,
        )
    }
    pub fn stash_apply(&self, repo: &Path, index: usize) -> GitResult<OpOutcome> {
        self.stash_op(repo, "apply", index, "已应用储藏")
    }
    pub fn stash_pop(&self, repo: &Path, index: usize) -> GitResult<OpOutcome> {
        self.stash_op(repo, "pop", index, "已弹出储藏")
    }
    pub fn stash_drop(&self, repo: &Path, index: usize) -> GitResult<OpOutcome> {
        self.stash_op(repo, "drop", index, "已删除储藏")
    }
    pub fn add_remote(&self, repo: &Path, name: &str, url: &str) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        reject_arg(url)?;
        self.outcome(
            repo,
            &["remote".into(), "add".into(), name.into(), url.into()],
            "远程已添加",
        )
    }
    pub fn remove_remote(&self, repo: &Path, name: &str) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        self.outcome(
            repo,
            &["remote".into(), "remove".into(), name.into()],
            "远程已删除",
        )
    }
    pub fn set_remote_url(&self, repo: &Path, name: &str, url: &str) -> GitResult<OpOutcome> {
        reject_arg(name)?;
        reject_arg(url)?;
        let first = self.outcome(
            repo,
            &["remote".into(), "set-url".into(), name.into(), url.into()],
            "远程地址已更新",
        )?;
        if !first.ok {
            return Ok(first);
        }
        // The edit dialog has a single URL field. `git remote set-url` only
        // changes the fetch URL; if this remote had a distinct push URL, move it
        // to the new address as well so the UI and the next push stay in sync.
        let push_differs = self
            .remotes(repo)
            .map(|rs| {
                rs.iter()
                    .any(|r| r.name == name && r.push_url != r.fetch_url)
            })
            .unwrap_or(false);
        if push_differs {
            return self.outcome(
                repo,
                &[
                    "remote".into(),
                    "set-url".into(),
                    "--push".into(),
                    name.into(),
                    url.into(),
                ],
                "远程地址已更新",
            );
        }
        Ok(OpOutcome {
            summary: "远程地址已更新".into(),
            ..first
        })
    }
    pub fn fetch(&self, repo: &Path, remote: Option<&str>, prune: bool) -> GitResult<OpOutcome> {
        let mut a = vec!["fetch".into()];
        if prune {
            a.push("--prune".into())
        }
        if let Some(r) = remote {
            reject_arg(r)?;
            a.push(r.into())
        } else {
            a.push("--all".into())
        }
        self.outcome(repo, &a, "获取完成")
    }
    pub fn pull(
        &self,
        repo: &Path,
        remote: Option<&str>,
        branch: Option<&str>,
        rebase: bool,
    ) -> GitResult<OpOutcome> {
        let mut a = vec!["pull".into()];
        if rebase {
            a.push("--rebase".into())
        }
        if let Some(r) = remote {
            reject_arg(r)?;
            a.push(r.into());
            if let Some(b) = branch {
                reject_arg(b)?;
                a.push(b.into())
            }
        } else if let Some(b) = branch {
            // A bare branch argument to `git pull` would be parsed as the remote.
            reject_arg(b)?;
            a.push("origin".into());
            a.push(b.into());
        }
        self.outcome(repo, &a, "拉取完成")
    }
    pub fn push(
        &self,
        repo: &Path,
        remote: Option<&str>,
        branch: Option<&str>,
        set_upstream: bool,
        tags: bool,
        force: bool,
    ) -> GitResult<OpOutcome> {
        let mut a = vec!["push".into()];
        if force {
            a.push("--force-with-lease".into())
        }
        if tags {
            a.push("--tags".into())
        }
        if set_upstream {
            a.push("-u".into())
        }
        if let Some(r) = remote {
            reject_arg(r)?;
            a.push(r.into());
            if let Some(b) = branch {
                reject_arg(b)?;
                a.push(b.into())
            }
        } else if let Some(b) = branch {
            // `git push <branch>` would treat the branch as a remote name.
            reject_arg(b)?;
            a.push("origin".into());
            a.push(b.into());
        }
        self.outcome(repo, &a, "推送完成")
    }
    pub fn init_repo(&self, parent_dir: &Path, name: &str) -> GitResult<PathBuf> {
        if name.is_empty()
            || name == "."
            || name == ".."
            || name.contains('/')
            || name.contains('\\')
        {
            return Err(GitError {
                message: "仓库名称无效".into(),
            });
        }
        fs::create_dir_all(parent_dir)?;
        let dest = parent_dir.join(name);
        if dest.exists() {
            if !dest.is_dir() || fs::read_dir(&dest)?.next().is_some() {
                return Err(GitError {
                    message: "目标目录必须不存在或为空".into(),
                });
            }
        } else {
            fs::create_dir_all(&dest)?
        }
        let o = self.run(Some(&dest), &["init".into(), "-b".into(), "main".into()])?;
        if !o.status {
            return Err(GitError {
                message: o.output(),
            });
        }
        Ok(canonical_path(&dest))
    }
    pub fn clone_repo(
        &self,
        url: &str,
        dest: &Path,
        recursive_submodules: bool,
    ) -> GitResult<PathBuf> {
        if dest.exists() && dest.is_dir() && fs::read_dir(dest)?.next().is_some() {
            return Err(GitError {
                message: "克隆目标必须不存在或为空目录".into(),
            });
        }
        if let Some(p) = dest.parent() {
            fs::create_dir_all(p)?
        }
        let mut a = vec!["clone".into()];
        if recursive_submodules {
            a.push("--recurse-submodules".into())
        }
        a.extend(["--".into(), url.into(), dest.to_string_lossy().into_owned()]);
        let o = self.run(None, &a)?;
        if !o.status {
            return Err(GitError {
                message: o.output(),
            });
        }
        Ok(canonical_path(dest))
    }
    /// Write local `user.name` / `user.email` values into a repository's config.
    /// Used for new repositories so RuTree's default identity settings take effect
    /// without touching global Git configuration.
    pub fn configure_identity(
        &self,
        repo: &Path,
        name: Option<&str>,
        email: Option<&str>,
    ) -> GitResult<()> {
        let root = self.repo_root(repo)?;
        for (key, value) in [("user.name", name), ("user.email", email)] {
            if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
                let o = self.run(Some(&root), &["config".into(), key.into(), v.to_string()])?;
                if !o.status {
                    return Err(GitError {
                        message: clean_error(&o),
                    });
                }
            }
        }
        Ok(())
    }
    pub fn create_demo_repo(&self, dir: &Path) -> GitResult<PathBuf> {
        crate::demo::create_demo(self, dir)
    }
}

fn parse_track(s: &str) -> (u32, u32) {
    // Git prints "[ahead 1, behind 2]", "[ahead 1]", "[behind 2]", "[gone]".
    let mut ahead = 0;
    let mut behind = 0;
    let tokens: Vec<&str> = s
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for pair in tokens.windows(2) {
        if pair[0] == "ahead" {
            ahead = pair[1].parse().unwrap_or(0);
        } else if pair[0] == "behind" {
            behind = pair[1].parse().unwrap_or(0);
        }
    }
    (ahead, behind)
}
fn log_args(limit: usize) -> Vec<String> {
    let n = if limit == 0 { 1000 } else { limit };
    vec!["log".into(),format!("--max-count={}",n),"--date-order".into(),"--date=format-local:%Y-%m-%d %H:%M".into(),"--format=%H%x1f%h%x1f%P%x1f%s%x1f%b%x1f%an%x1f%ae%x1f%at%x1f%ad%x1f%cn%x1f%ce%x1f%ct%x1f%cd%x1f%D%x1e".into()]
}
fn parse_refs(s: &str, remotes: &[String]) -> Vec<RefLabel> {
    let mut out: Vec<RefLabel> = Vec::new();
    for raw in s.split(',') {
        let x = raw.trim();
        if x.is_empty() {
            continue;
        }
        let label = if x.starts_with("HEAD -> ") || x == "HEAD" {
            RefLabel {
                name: x.into(),
                kind: RefKind::Head,
            }
        } else if let Some(t) = x.strip_prefix("tag: ") {
            RefLabel {
                name: t.trim().trim_end_matches("^{}").trim().into(),
                kind: RefKind::Tag,
            }
        } else if let Some((first, _)) = x.split_once('/') {
            // Only a known remote name makes a `name/branch` decoration remote;
            // local branches such as `feature/graph-lanes` also contain slashes.
            if remotes.iter().any(|r| r == first) {
                RefLabel {
                    name: x.into(),
                    kind: RefKind::RemoteBranch,
                }
            } else {
                RefLabel {
                    name: x.into(),
                    kind: RefKind::LocalBranch,
                }
            }
        } else {
            RefLabel {
                name: x.into(),
                kind: RefKind::LocalBranch,
            }
        };
        if !out
            .iter()
            .any(|l| l.name == label.name && l.kind == label.kind)
        {
            out.push(label);
        }
    }
    out
}
const LANE_COLORS: usize = 10;

/// Build the commit graph lanes from a parent-after-child ordered commit list.
///
/// `tops` of row i equal `bottoms` of row i-1. Each active lane points at the
/// commit it is waiting for. A commit sits on the lane already targeting it (or
/// gets a fresh lane at the right). Its first parent reuses the commit's lane
/// when it is not tracked yet; otherwise the first-parent line stays on its
/// existing lane and `parent_lanes` records where the dot connects. Extra merge
/// parents reuse their existing lane or spawn a new one at the right.
fn build_graph(commits: &[Commit]) -> Vec<GraphRow> {
    let mut tracks: Vec<(String, usize)> = Vec::new();
    let mut rows = Vec::with_capacity(commits.len());
    let pick_color = |tracks: &[(String, usize)], avoid: usize| -> usize {
        for d in 1..LANE_COLORS {
            let c = (avoid + d) % LANE_COLORS;
            if !tracks.iter().any(|(_, col)| *col == c) {
                return c;
            }
        }
        (avoid + 1) % LANE_COLORS
    };
    for c in commits {
        let tops: Vec<GraphLine> = tracks
            .iter()
            .enumerate()
            .map(|(i, (_, col))| GraphLine {
                lane: i,
                color: *col % LANE_COLORS,
            })
            .collect();
        let lane = match tracks.iter().position(|(id, _)| id == &c.id) {
            Some(pos) => pos,
            None => {
                let avoid = tracks.last().map(|x| x.1).unwrap_or(LANE_COLORS - 1);
                let col = pick_color(&tracks, avoid);
                // A brand-new tip (not targeted by any child) does not exist in
                // `tops`; it is added only for bookkeeping and removed below.
                tracks.push((c.id.clone(), col));
                tracks.len() - 1
            }
        };
        let color = tracks[lane].1 % LANE_COLORS;
        tracks.remove(lane);
        let mut parent_lanes = Vec::with_capacity(c.parents.len());
        for (i, p) in c.parents.iter().enumerate() {
            if let Some(pos) = tracks.iter().position(|(id, _)| id == p) {
                parent_lanes.push(pos);
            } else if i == 0 {
                let pos = lane.min(tracks.len());
                tracks.insert(pos, (p.clone(), color));
                parent_lanes.push(pos);
            } else {
                let col = pick_color(&tracks, color);
                tracks.push((p.clone(), col));
                parent_lanes.push(tracks.len() - 1);
            }
        }
        let bottoms = tracks
            .iter()
            .enumerate()
            .map(|(i, (_, col))| GraphLine {
                lane: i,
                color: *col % LANE_COLORS,
            })
            .collect();
        rows.push(GraphRow {
            commit_id: c.id.clone(),
            lane,
            color,
            tops,
            bottoms,
            parent_lanes,
        });
    }
    rows
}
