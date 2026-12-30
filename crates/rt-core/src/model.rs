use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LogScope {
    Current,
    #[default]
    All,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeKind {
    #[default]
    Light,
    Dark,
    System,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChange,
    Untracked,
    Conflicted,
    Unknown,
}
impl FileStatus {
    pub fn letter(&self) -> &'static str {
        match self {
            Self::Added => "A",
            Self::Modified => "M",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Copied => "C",
            Self::TypeChange => "T",
            Self::Untracked => "?",
            Self::Conflicted => "U",
            Self::Unknown => "!",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub staged: bool,
    pub additions: u32,
    pub deletions: u32,
}
impl FileChange {
    pub fn display_path(&self) -> String {
        self.old_path
            .as_ref()
            .map(|p| format!("{} → {}", p, self.path))
            .unwrap_or_else(|| self.path.clone())
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkingStatus {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub conflicts: Vec<FileChange>,
    pub untracked: Vec<FileChange>,
}
impl WorkingStatus {
    pub fn is_clean(&self) -> bool {
        self.staged.is_empty()
            && self.unstaged.is_empty()
            && self.conflicts.is_empty()
            && self.untracked.is_empty()
    }
    pub fn change_count(&self) -> usize {
        self.staged.len() + self.unstaged.len() + self.conflicts.len() + self.untracked.len()
    }
    pub fn all_unstaged_or_untracked(&self) -> Vec<FileChange> {
        let mut v = self.unstaged.clone();
        v.extend(self.untracked.clone());
        v.extend(self.conflicts.clone());
        v
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    Head,
    LocalBranch,
    RemoteBranch,
    Tag,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefLabel {
    pub name: String,
    pub kind: RefKind,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub short_id: String,
    pub parents: Vec<String>,
    pub summary: String,
    pub body: String,
    pub author_name: String,
    pub author_email: String,
    pub author_time: i64,
    pub author_date: String,
    pub committer_name: String,
    pub committer_email: String,
    pub commit_time: i64,
    pub commit_date: String,
    pub refs: Vec<RefLabel>,
    pub is_head: bool,
}
impl Commit {
    pub fn short_parents(&self) -> Vec<String> {
        self.parents
            .iter()
            .map(|p| p.chars().take(7).collect())
            .collect()
    }
    pub fn initials(&self) -> String {
        let mut out = String::new();
        for p in self
            .author_name
            .split_whitespace()
            .filter(|x| !x.is_empty())
            .take(2)
        {
            if let Some(c) = p.chars().next() {
                out.extend(c.to_uppercase());
            }
        }
        if out.is_empty() {
            "?".into()
        } else {
            out.chars().take(2).collect()
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphLine {
    pub lane: usize,
    pub color: usize,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    pub commit_id: String,
    pub lane: usize,
    pub color: usize,
    pub tops: Vec<GraphLine>,
    pub bottoms: Vec<GraphLine>,
    /// For each parent (in `Commit::parents` order): the lane in `bottoms`
    /// where that parent's line continues. The renderer draws a horizontal
    /// connector from the dot to every parent lane other than `lane` itself.
    pub parent_lanes: Vec<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History {
    pub commits: Vec<Commit>,
    pub graph: Vec<GraphRow>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,
    pub full_ref: String,
    pub is_remote: bool,
    pub remote: Option<String>,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub tip_id: String,
    pub tip_short: String,
    pub summary: String,
    pub author_name: String,
    pub commit_time: i64,
    pub commit_date: String,
}
impl Branch {
    pub fn display_name(&self) -> String {
        if self.is_remote {
            self.remote
                .as_ref()
                .map(|r| format!("{}/{}", r, self.name))
                .unwrap_or_else(|| self.name.clone())
        } else {
            self.name.clone()
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub full_ref: String,
    pub target_id: String,
    pub target_short: String,
    pub message: String,
    pub author_name: String,
    pub time: i64,
    pub date: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    pub index: usize,
    pub selector: String,
    pub id: String,
    pub message: String,
    pub branch: String,
    pub time: i64,
    pub date: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoState {
    Normal,
    Merging,
    Rebasing,
    CherryPicking,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    pub path: PathBuf,
    pub git_dir: PathBuf,
    pub name: String,
    pub is_bare: bool,
    pub current_branch: Option<String>,
    pub head_full: String,
    pub head_short: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub detached: bool,
    pub is_empty: bool,
    pub state: RepoState,
    pub default_remote: Option<String>,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub info: RepoInfo,
    pub history: History,
    pub branches: Vec<Branch>,
    pub tags: Vec<Tag>,
    pub remotes: Vec<Remote>,
    pub stashes: Vec<Stash>,
    pub status: WorkingStatus,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDetail {
    pub commit: Commit,
    pub files: Vec<FileChange>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Deleted,
    NoNewline,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<u32>,
    pub new_line: Option<u32>,
    pub content: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_start: u32,
    pub old_lines: u32,
    pub new_start: u32,
    pub new_lines: u32,
    pub header: String,
    pub lines: Vec<DiffLine>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub is_binary: bool,
    pub is_too_large: bool,
    pub additions: u32,
    pub deletions: u32,
    pub hunks: Vec<DiffHunk>,
    pub note: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OpOutcome {
    pub ok: bool,
    pub summary: String,
    pub output: String,
    pub conflicts: Vec<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode {
    Soft,
    Mixed,
    Hard,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabKind {
    #[default]
    History,
    FileStatus,
    Branches,
    Tags,
    Remotes,
    Stashes,
    Search,
}
