use crate::{
    cli::{Args, Page},
    diff_view::DiffData,
    ops::Operation,
};
use gpui::UniformListScrollHandle;
use rt_core::*;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

pub const LIMIT: usize = 1000;
pub const TABS: [(TabKind, &str); 7] = [
    (TabKind::History, "历史"),
    (TabKind::FileStatus, "文件状态"),
    (TabKind::Branches, "分支"),
    (TabKind::Tags, "标签"),
    (TabKind::Remotes, "远程"),
    (TabKind::Stashes, "储藏"),
    (TabKind::Search, "搜索"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Add,
    Clone,
    Init,
    Branch,
    Merge,
    Rebase,
    Stash,
    Tag,
    Push,
    Pull,
    Fetch,
    Reset,
    Settings,
    About,
    Shortcuts,
    Confirm,
    AddRemote,
    EditRemote,
    Rename,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Show(Dialog),
    Tab(TabKind),
    Refresh,
    Quit,
    Minimize,
    Explorer,
    Terminal,
    Sidebar,
    Graph,
    Wrap,
    Theme(ThemeKind),
    Layout,
    CopyId,
    CopyPath,
    CopyBranch,
    DeleteBranch,
    Checkout,
    DeleteTag,
    Detach,
    TagHistory,
    RemoveRemote,
    Apply,
    Pop,
    DropStash,
    Pick,
    Abort(RepoState),
    Continue,
    Stage,
    Discard,
    DiscardAll,
    Commit,
    OpenBookmark,
    RevealBookmark,
    Forget,
    Search,
    Submit,
    Close,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Main(usize),
    Bookmark(usize),
    Commit,
    Work,
    Branch,
    TabList,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Quick,
    Tree,
    Filter,
    Title,
    Body,
    Search,
    Branches,
    Tags,
    Remotes,
    Stashes,
    WorkSearch,
    Form(usize),
}
pub struct Confirmation {
    pub title: String,
    pub note: String,
    pub ok: &'static str,
    pub action: Operation,
}
#[derive(Default)]
pub struct Form {
    pub kind: Option<Dialog>,
    pub error: String,
    pub info: String,
    pub checks: [bool; 3],
    pub section: usize,
    pub target: String,
    pub mode: Option<ResetMode>,
    pub manual_dest: bool,
    pub dropdown: bool,
    pub prefs: UiPrefs,
    pub ssh: SshConfig,
    pub local_ssh: LocalSshInfo,
    pub confirm: Option<Confirmation>,
}

#[derive(Default)]
pub struct Preview {
    pub file: Option<FileChange>,
    pub result: Option<Result<DiffData, String>>,
    pub request: u64,
    pub scroll: UniformListScrollHandle,
    pub wrapped: Option<gpui::ListState>,
}
#[derive(Default)]
pub struct Panel {
    pub id: String,
    pub detail: Option<Result<Rc<CommitDetail>, String>>,
    pub preview: Preview,
    pub request: u64,
    pub scroll: UniformListScrollHandle,
}
#[derive(Default)]
pub struct Selection {
    pub branch: String,
    pub tag: String,
    pub remote: String,
    pub stash: String,
}
impl Selection {
    pub fn retain(&mut self, r: &RepoSnapshot) {
        if !r.branches.iter().any(|v| v.full_ref == self.branch) {
            self.branch.clear()
        }
        if !r.tags.iter().any(|v| v.name == self.tag) {
            self.tag.clear()
        }
        if !r.remotes.iter().any(|v| v.name == self.remote) {
            self.remote.clear()
        }
        if !r.stashes.iter().any(|v| v.id == self.stash) {
            self.stash.clear()
        }
    }
}
pub struct AppModel {
    pub config: AppConfig,
    pub dir: Option<PathBuf>,
    pub git: Git,
    pub version: String,
    pub repo: Option<RepoSnapshot>,
    pub revision: Option<String>,
    /// History selector: true = 所有分支, false = current branch (default) or `revision`.
    pub history_all: bool,
    pub selected: Selection,
    pub history: Panel,
    pub results: Panel,
    pub search: Option<History>,
    pub query: String,
    pub scope: LogScope,
    pub revision_pending: bool,
    pub revision_request: u64,
    pub search_pending: bool,
    pub search_request: u64,
    pub working: Preview,
    pub details: HashMap<String, Rc<CommitDetail>>,
    pub amend: bool,
    pub stage_all: bool,
    pub push_after_commit: bool,
    pub form: Form,
    pub menu: Option<(Menu, f32, f32)>,
    pub toast: Option<(String, bool, u64)>,
    pub busy: Option<&'static str>,
    pub generation: u64,
    pub counter: u64,
    pub save_request: u64,
    pub start: Option<Args>,
    pub demo_page: Option<Page>,
    pub failure: String,
    pub ssh_error: String,
}
impl AppModel {
    pub fn new(args: Args) -> Self {
        let mut config = load_config(args.dir.as_deref());
        normalize(&mut config.ui);
        if args.demo {
            config.ui.active_tab = match args.page {
                Some(Page::Tab(tab)) => tab,
                Some(Page::Modal(Dialog::Confirm)) => TabKind::FileStatus,
                _ => TabKind::History,
            };
        }
        let git = config
            .git_path
            .as_ref()
            .map(Git::with_program)
            .unwrap_or_else(|| Git::with_program("git"));
        Self {
            scope: config.ui.log_scope,
            config,
            dir: args.dir.clone(),
            demo_page: args.page,
            start: Some(args),
            git,
            version: "检测中".into(),
            repo: None,
            revision: None,
            history_all: false,
            selected: Selection::default(),
            history: Panel::default(),
            results: Panel::default(),
            search: None,
            query: String::new(),
            revision_pending: false,
            revision_request: 0,
            search_pending: false,
            search_request: 0,
            working: Preview::default(),
            details: HashMap::new(),
            amend: false,
            stage_all: false,
            push_after_commit: false,
            form: Form::default(),
            menu: None,
            toast: None,
            busy: None,
            generation: 0,
            counter: 0,
            save_request: 0,
            failure: String::new(),
            ssh_error: String::new(),
        }
    }
    pub fn ticket(&mut self) -> u64 {
        self.counter = self.counter.wrapping_add(1);
        self.counter
    }
    pub fn tab(&self) -> TabKind {
        self.config.ui.active_tab
    }
    pub fn state(&self) -> RepoState {
        self.repo
            .as_ref()
            .map_or(RepoState::Normal, |r| r.info.state)
    }
    pub fn path(&self) -> Option<&Path> {
        self.repo.as_ref().map(|r| r.info.path.as_path())
    }
    pub fn panel(&self) -> &Panel {
        if self.tab() == TabKind::Search {
            &self.results
        } else {
            &self.history
        }
    }
    pub fn panel_mut(&mut self, search: bool) -> &mut Panel {
        if search {
            &mut self.results
        } else {
            &mut self.history
        }
    }
    pub fn log(&self) -> Option<&History> {
        if self.tab() == TabKind::Search {
            self.search.as_ref()
        } else {
            self.repo.as_ref().map(|r| &r.history)
        }
    }
    pub fn commit(&self) -> Option<&Commit> {
        self.log()?.commits.iter().find(|c| c.id == self.panel().id)
    }
    pub fn preview(&self) -> &Preview {
        if self.tab() == TabKind::FileStatus {
            &self.working
        } else {
            &self.panel().preview
        }
    }
    pub fn branch(&self) -> Option<&Branch> {
        self.repo
            .as_ref()?
            .branches
            .iter()
            .find(|b| b.full_ref == self.selected.branch)
    }
    pub fn tag(&self) -> Option<&Tag> {
        self.repo
            .as_ref()?
            .tags
            .iter()
            .find(|t| t.name == self.selected.tag)
    }
    pub fn remote(&self) -> Option<&Remote> {
        self.repo
            .as_ref()?
            .remotes
            .iter()
            .find(|r| r.name == self.selected.remote)
    }
    pub fn stash(&self) -> Option<&Stash> {
        self.repo
            .as_ref()?
            .stashes
            .iter()
            .find(|s| s.id == self.selected.stash)
    }
    pub fn save(&self) -> GitResult<()> {
        save_config(self.dir.as_deref(), &self.config)
    }
    pub fn default_dir(&self) -> PathBuf {
        self.config
            .clone_dir
            .clone()
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .or_else(|| std::env::var_os("HOME"))
                    .map(PathBuf::from)
            })
            .unwrap_or_else(|| PathBuf::from("."))
    }
}
pub fn normalize(ui: &mut UiPrefs) {
    ui.sidebar_width = ui.sidebar_width.clamp(200., 420.);
    ui.history_split = ui.history_split.clamp(0.30, 0.75);
    ui.details_width = ui.details_width.clamp(260., 560.);
    ui.window_width = ui.window_width.max(1100.);
    ui.window_height = ui.window_height.max(680.);
}
pub fn branch_title(info: &RepoInfo) -> String {
    if info.detached {
        format!("游离 HEAD · {}", info.head_short)
    } else if info.is_empty {
        "尚无提交".into()
    } else {
        info.current_branch.clone().unwrap_or_else(|| "HEAD".into())
    }
}
pub fn state_label(state: RepoState) -> &'static str {
    match state {
        RepoState::Merging => "正在合并",
        RepoState::Rebasing => "正在变基",
        RepoState::CherryPicking => "正在拣选",
        RepoState::Normal => "",
    }
}
pub fn filtered(history: &History, text: &str) -> Vec<usize> {
    let query = text.trim().to_lowercase();
    history
        .commits
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            (query.is_empty()
                || [&c.summary, &c.author_name, &c.author_email, &c.id]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query)))
            .then_some(i)
        })
        .collect()
}
pub fn choose_file<'a>(
    files: impl Iterator<Item = &'a FileChange> + Clone,
    prior: Option<&FileChange>,
) -> Option<FileChange> {
    prior
        .and_then(|p| {
            files
                .clone()
                .find(|f| f.path == p.path && f.staged == p.staged)
                .or_else(|| files.clone().find(|f| f.path == p.path))
        })
        .or_else(|| files.into_iter().next())
        .cloned()
}
pub fn work_files(s: &WorkingStatus) -> impl Iterator<Item = &FileChange> + Clone {
    s.conflicts
        .iter()
        .chain(&s.staged)
        .chain(&s.unstaged)
        .chain(&s.untracked)
}
pub fn join_message(title: &str, body: &str) -> Result<String, String> {
    if title.trim().is_empty() {
        Err("提交说明不能为空".into())
    } else if body.trim().is_empty() {
        Ok(title.trim().into())
    } else {
        Ok(format!("{}\n\n{}", title.trim(), body.trim()))
    }
}
pub fn compact(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.into()
    } else {
        format!(
            "{}…",
            s.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    }
}
pub fn short_error(s: &str) -> String {
    compact(
        &s.lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(3)
            .collect::<Vec<_>>()
            .join("  "),
        260,
    )
}
pub fn time_label(timestamp: i64, fallback: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    if timestamp > 0 && (0..604800).contains(&now.saturating_sub(timestamp)) {
        Git::relative_time(timestamp, now)
    } else {
        fallback.get(5..16).unwrap_or(fallback).to_owned()
    }
}
pub fn ref_title(s: &str) -> &str {
    ["refs/heads/", "refs/remotes/", "refs/tags/"]
        .iter()
        .find_map(|p| s.strip_prefix(p))
        .unwrap_or(s)
}
pub fn clone_name(s: &str) -> &str {
    let slug = s
        .trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\', ':'])
        .next()
        .unwrap_or_default();
    let name = slug.strip_suffix(".git").unwrap_or(slug);
    if [".", ".."].contains(&name) {
        ""
    } else {
        name
    }
}
pub fn validate_ref(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name == "@"
        || name.starts_with('-')
        || name.ends_with('.')
        || name.contains("..")
        || name.contains("@{")
        || name
            .chars()
            .any(|c| c.is_control() || " ~^:?*[\\".contains(c))
        || name
            .split('/')
            .any(|part| part.is_empty() || part.starts_with('.') || part.ends_with(".lock"))
    {
        Err("名称无效，请检查空格、特殊字符、前导短横线或路径分隔符".into())
    } else {
        Ok(())
    }
}
pub fn validate_repo_name(name: &str) -> Result<(), String> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if name.trim().is_empty()
        || name.ends_with(['.', ' '])
        || name.starts_with('-')
        || reserved
        || name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
    {
        Err("仓库名称为空，或包含 Windows 不允许的字符".into())
    } else {
        Ok(())
    }
}
pub fn required(s: &str, what: &str) -> Result<(), String> {
    if s.trim().is_empty() || s.trim_start().starts_with('-') || s.chars().any(char::is_control) {
        Err(format!("请填写有效的{what}"))
    } else {
        Ok(())
    }
}
pub fn optional(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}
