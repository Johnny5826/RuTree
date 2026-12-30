# RuTree rt-core 公共 API 契约（v1）

`rt-core` 是纯 Rust 库，不依赖 GPUI，通过本机 `git` 命令行完成全部 Git 操作。
`rt-app` 只通过 `rt_core::*` 使用本契约。**签名与字段名不得随意变更**；如确需新增，只做向后兼容的追加，并在 `crates/rt-core/WORKLOG.md` 记录。

所有 crate 路径均相对仓库根 `F:\WorkSpace\RuTree`。`rt-core` 只依赖 `serde`、`serde_json`、`dirs`（dev: `tempfile`）。

## 1. 顶层导出（`rt_core`）

```rust
pub const APP_NAME: &str = "RuTree";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub type GitResult<T> = Result<T, GitError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitError { pub message: String }
// impl Display, std::error::Error, From<std::io::Error> 等
```

`Git` 句柄（`Clone + Send + Sync`）：

```rust
#[derive(Clone, Debug)]
pub struct Git { /* program: PathBuf */ }

impl Git {
    /// 依次查找 RUTREE_GIT 环境变量、PATH、Windows 常见路径
    /// (C:\Program Files\Git\cmd\git.exe 等、E:\Git\bin\git.exe、%LOCALAPPDATA%\Programs\Git\cmd\git.exe)。
    pub fn discover() -> GitResult<Self>;
    pub fn with_program(program: impl Into<PathBuf>) -> Self;
    pub fn program(&self) -> &Path;
    pub fn version(&self) -> GitResult<String>; // "git version 2.53.0.windows.1"
    /// 按 SshConfig 构造 GIT_SSH_COMMAND / GIT_SSH_VARIANT 并附加到此句柄（校验可执行文件与密钥/配置文件存在）。
    /// 失败时保留旧配置不变。
    pub fn apply_ssh(&mut self, ssh: &SshConfig) -> GitResult<()>;
    pub fn ssh_command(&self) -> Option<&str>;
    pub fn ssh_variant(&self) -> Option<&str>;
}
```

所有带 `repo: &Path` 的方法都接受工作区任意子目录，内部用 `git -C` / `rev-parse --show-toplevel` 解析仓库根。
所有 `Git` 调用设置 `GIT_TERMINAL_PROMPT=0`、`LC_ALL=C`、`LANG=C`、`GIT_LITERAL_PATHSPECS=1`，禁止分页与外部 diff，路径不做 octal 转义；不得弹交互式编辑器或凭据提示。仓库路径与 `FileChange.path` 一律用 `/` 分隔、相对于仓库根、不带前导 `./`。Windows 返回的路径不要带 `\\?\` 前缀。`GIT_LITERAL_PATHSPECS=1` 保证含 `[`、`*`、`?`、`:(...)` 的文件名按字面路径处理，不会作为 glob 或 pathspec 魔法匹配其它文件。若句柄已通过 `apply_ssh` 附加 SSH 配置，每次调用还会注入 `GIT_SSH_COMMAND` 与 `GIT_SSH_VARIANT`（OpenSSH 为 `ssh`，Plink 为 `plink`），使所有 `ssh://`/`git@host:path` 远程操作（clone/fetch/pull/push 等）统一走所选客户端。

## 2. 数据模型

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogScope { Current, All } // 枚举仍 Default = All（底层查询默认）；UiPrefs::default().log_scope = Current

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeKind { Light, Dark, System } // serde: "light" | "dark" | "system"；Default = Light；System 由 rt-app 解析 Windows 个性化设置

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus { Added, Modified, Deleted, Renamed, Copied, TypeChange, Untracked, Conflicted, Unknown }
impl FileStatus {
    pub fn letter(&self) -> &'static str; // "A" "M" "D" "R" "C" "T" "?" "!" "U"
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,              // 新路径
    pub old_path: Option<String>,  // 仅重命名/复制
    pub status: FileStatus,
    pub staged: bool,
    pub additions: u32,            // 未知时为 0
    pub deletions: u32,
}
impl FileChange { pub fn display_path(&self) -> String; } // "old → new" 或 path

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkingStatus {
    pub staged: Vec<FileChange>,
    pub unstaged: Vec<FileChange>,
    pub conflicts: Vec<FileChange>,
    pub untracked: Vec<FileChange>,
}
impl WorkingStatus {
    pub fn is_clean(&self) -> bool;       // 四组均为空
    pub fn change_count(&self) -> usize;  // staged + unstaged + conflicts + untracked
    pub fn all_unstaged_or_untracked(&self) -> Vec<FileChange>; // 未暂存 + 未跟踪 + 冲突
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind { Head, LocalBranch, RemoteBranch, Tag }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefLabel { pub name: String, pub kind: RefKind }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub short_id: String,
    pub parents: Vec<String>,      // 完整 hash
    pub summary: String,           // 首行
    pub body: String,              // 其余正文（可为空，去掉尾部多余换行）
    pub author_name: String,
    pub author_email: String,
    pub author_time: i64,          // unix 秒
    pub author_date: String,       // 本地时间 "YYYY-MM-DD HH:MM"
    pub committer_name: String,
    pub committer_email: String,
    pub commit_time: i64,
    pub commit_date: String,       // 本地时间 "YYYY-MM-DD HH:MM"
    pub refs: Vec<RefLabel>,       // 来自 %D；HEAD -> main 记为 Head{"HEAD -> main"}；tag 去重去 ^{}
    pub is_head: bool,
}
impl Commit {
    pub fn short_parents(&self) -> Vec<String>; // 每个 parent 前 7 位
    pub fn initials(&self) -> String;           // 作者姓名首字母/首字，1~2 字符，用于头像
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphLine { pub lane: usize, pub color: usize }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRow {
    pub commit_id: String,
    pub lane: usize,                 // 本提交圆点所在列
    pub color: usize,                // 圆点颜色 0..10
    pub tops: Vec<GraphLine>,        // 从上一行进入该行的所有活跃轨道
    pub bottoms: Vec<GraphLine>,     // 离开该行进入下一行的所有活跃轨道
    pub parent_lanes: Vec<usize>,    // 每个父提交（按 Commit::parents 顺序）在 bottoms 中接续的列
}
// 渲染规则：tops 中未出现在 bottoms 的列（lane != 本行 lane）终止于圆点；
// bottoms 中未出现在 tops 的列由圆点分出；其余列贯穿；另外对 parent_lanes 中
// 不等于本行 lane、且同时贯穿 tops/bottoms 的列，从圆点画水平连线到该列。
// 颜色索引 0..10 对应 10 色调色板（实际使用 0..=9）。

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct History { pub commits: Vec<Commit>, pub graph: Vec<GraphRow> } // 两数组等长同序

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub name: String,            // 本地: "main"；远程: 去掉远程名前缀后的 "main"
    pub full_ref: String,        // "refs/heads/main" / "refs/remotes/origin/main"
    pub is_remote: bool,
    pub remote: Option<String>,  // 远程分支的远程名，如 "origin"
    pub is_current: bool,
    pub upstream: Option<String>,// "origin/main"；没有则 None
    pub ahead: u32,
    pub behind: u32,
    pub tip_id: String,
    pub tip_short: String,
    pub summary: String,         // tip 提交标题
    pub author_name: String,
    pub commit_time: i64,
    pub commit_date: String,
}
impl Branch { pub fn display_name(&self) -> String; } // 远程 "origin/main"，本地 "main"

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String, pub full_ref: String,
    pub target_id: String, pub target_short: String, // 指向的 commit
    pub message: String, pub author_name: String,
    pub time: i64, pub date: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote { pub name: String, pub fetch_url: String, pub push_url: String }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stash {
    pub index: usize,             // stash@{index} 的 index
    pub selector: String,         // "stash@{0}"
    pub id: String, pub message: String, pub branch: String,
    pub time: i64, pub date: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoState { Normal, Merging, Rebasing, CherryPicking }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoInfo {
    pub path: PathBuf,            // 工作区根（bare 时为仓库目录）
    pub git_dir: PathBuf,
    pub name: String,             // 目录名
    pub is_bare: bool,
    pub current_branch: Option<String>, // 本地分支名；detached 或空仓库无分支时为 None
    pub head_full: String,        // 空仓库为 ""
    pub head_short: String,
    pub upstream: Option<String>,
    pub ahead: u32, pub behind: u32,
    pub detached: bool,
    pub is_empty: bool,           // 尚无任何提交
    pub state: RepoState,
    pub default_remote: Option<String>, // 优先 "origin"，否则第一个远程
    pub user_name: Option<String>,      // 仓库生效的 user.name
    pub user_email: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoSnapshot {
    pub info: RepoInfo,
    pub history: History,
    pub branches: Vec<Branch>,    // 本地在前（按名称排序），远程在后（按 display_name 排序）
    pub tags: Vec<Tag>,           // 按名称排序
    pub remotes: Vec<Remote>,     // 按名称排序
    pub stashes: Vec<Stash>,      // index 升序（stash@{0} 在前）
    pub status: WorkingStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDetail { pub commit: Commit, pub files: Vec<FileChange> } // files.staged = false

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind { Context, Added, Deleted, NoNewline }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine { pub kind: DiffLineKind, pub old_line: Option<u32>, pub new_line: Option<u32>, pub content: String }
// content 不含行首 ' ' / '+' / '-' 标记，不含换行符；行尾 \r 去掉

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffHunk {
    pub old_start: u32, pub old_lines: u32, pub new_start: u32, pub new_lines: u32,
    pub header: String,           // "@@ 之后的说明文字，如 fn main()"，无则 ""
    pub lines: Vec<DiffLine>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String, pub old_path: Option<String>, pub status: FileStatus,
    pub is_binary: bool, pub is_too_large: bool,
    pub additions: u32, pub deletions: u32,
    pub hunks: Vec<DiffHunk>,
    pub note: Option<String>,     // 如 "二进制文件" / "仅重命名" / "文件过大" / 错误说明
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OpOutcome {
    pub ok: bool,
    pub summary: String,          // 一行中文/英文摘要，可直接进 toast
    pub output: String,           // 合并的 stdout + stderr，可能为空
    pub conflicts: Vec<String>,   // 冲突文件路径（相对仓库根）
}
// 变更类操作：git 返回非 0 时返回 Ok(OpOutcome{ ok:false, summary: 精炼错误首行, ... })，不抛 Err；
// 仅当 git 程序无法启动/仓库路径不存在等基础设施错误返回 Err。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetMode { Soft, Mixed, Hard }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabKind { #[default] History, FileStatus, Branches, Tags, Remotes, Stashes, Search }
```

## 3. 查询与加载（`impl Git`）

```rust
pub fn validate_repository(&self, path: &Path) -> GitResult<RepoInfo>;
pub fn repo_info(&self, repo: &Path) -> GitResult<RepoInfo>;
pub fn snapshot(&self, repo: &Path, scope: LogScope, limit: usize) -> GitResult<RepoSnapshot>;
pub fn history(&self, repo: &Path, scope: LogScope, limit: usize) -> GitResult<History>; // 空仓库返回空
pub fn history_for(&self, repo: &Path, rev: &str, limit: usize) -> GitResult<History>;
    // 任意 revision（本地/远程分支、tag、提交）可达提交；左侧书签分支/标签筛选历史时使用；rev 以 '-' 开头则拒绝
pub fn search_commits(&self, repo: &Path, query: &str, scope: LogScope, limit: usize) -> GitResult<History>;
    // 在 summary/body/author_name/id 中不区分大小写包含匹配；query 为空返回全部（受 limit 限制）
pub fn commit_detail(&self, repo: &Path, commit: &str) -> GitResult<CommitDetail>;
    // files 由 git show --numstat --name-status（-M 检测重命名）得到；二进制 numstat 为 "-"，additions/deletions 记 0
pub fn commit_file_diff(&self, repo: &Path, commit: &str, path: &str) -> GitResult<FileDiff>;
    // 单文件统一 diff（-U3，相对第一父提交；根提交用 --root）。重命名/删除/新增/二进制均需正确处理
pub fn working_file_diff(&self, repo: &Path, change: &FileChange) -> GitResult<FileDiff>;
    // staged -> git diff --cached；未暂存 -> git diff；untracked -> 读取工作区文件合成 New 文件 diff；
    // 冲突 -> 读取工作区文件（含冲突标记）按上下文行展示；不存在的旧文件/已删除给出空 hunks 与 note
pub fn parse_unified_diff(text: &str, path: &str, old_path: Option<&str>, status: FileStatus) -> FileDiff;
    // 纯函数，供测试；解析 @@ -a,b +c,d @@ 与三行上下文，支持 `\ No newline at end of file`
pub fn relative_time(unix_secs: i64, now_secs: i64) -> String; // 刚刚 / N 分钟前 / N 小时前 / N 天前；≤0 返回 ""
```

`limit == 0` 视为默认 1000。`snapshot` 的 `history` 使用传入的 `scope/limit`，其余状态始终完整加载。
`WorkingStatus` 解析必须覆盖：`M `、` M`、`MM`、`A `、` D`、`D `、`R `（旧路径进 old_path）、`??`、`!!`（忽略）、冲突（`UU` `AA` `DD` `AU` `UA` `DU` `UD`）；`AM` 同时出现在 staged(Added) 与 unstaged(Modified)。

## 4. 工作区与提交操作（`impl Git`，除特殊说明外均返回 `GitResult<OpOutcome>`）

```rust
pub fn stage(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome>;
pub fn unstage(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome>; // 空仓库(无 HEAD)回退 git rm --cached -r -q
pub fn stage_all(&self, repo: &Path) -> GitResult<OpOutcome>;
pub fn unstage_all(&self, repo: &Path) -> GitResult<OpOutcome>;
pub fn discard_tracked(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome>;
    // 未暂存修改/删除 -> git checkout -- paths；已暂存修改也还原到 HEAD（先 unstage 再 checkout；空仓库 rm --cached）
pub fn delete_untracked(&self, repo: &Path, paths: &[String]) -> GitResult<OpOutcome>; // 仅未跟踪，git clean -f -q -- paths
pub fn commit(&self, repo: &Path, message: &str, amend: bool, stage_all: bool) -> GitResult<OpOutcome>;
    // message 为空 -> Ok(ok:false, summary:"提交说明不能为空")；stage_all 先 git add -A；amend 用 --amend；无变更时给出可读失败信息
```

分支、检出、合并、变基、拣选、重置：

```rust
pub fn create_branch(&self, repo: &Path, name: &str, start_point: Option<&str>, checkout: bool) -> GitResult<OpOutcome>;
    // checkout=true -> git switch -c name [start]（无提交的空仓库则 git switch -c name 后 ok）；否则 git branch name [start]
pub fn delete_branch(&self, repo: &Path, name: &str, force: bool) -> GitResult<OpOutcome>; // git branch -d/-D
pub fn rename_branch(&self, repo: &Path, old: &str, new: &str) -> GitResult<OpOutcome>;   // git branch -m
pub fn checkout_branch(&self, repo: &Path, name: &str) -> GitResult<OpOutcome>;           // git switch name（本地分支）
pub fn checkout_remote(&self, repo: &Path, remote_branch: &str, local_name: Option<&str>) -> GitResult<OpOutcome>;
    // git switch -c <local_name 或去掉 remote/ 前缀> --track <remote_branch>
pub fn checkout_commit(&self, repo: &Path, commit: &str) -> GitResult<OpOutcome>;         // git switch --detach commit
pub fn merge(&self, repo: &Path, target: &str, no_ff: bool) -> GitResult<OpOutcome>;      // git merge [--no-ff] target；冲突时 ok:false + conflicts
pub fn merge_abort(&self, repo: &Path) -> GitResult<OpOutcome>;
pub fn rebase(&self, repo: &Path, onto: &str) -> GitResult<OpOutcome>;                    // 冲突时 ok:false + conflicts
pub fn rebase_continue(&self, repo: &Path) -> GitResult<OpOutcome>;                       // GIT_EDITOR=true
pub fn rebase_abort(&self, repo: &Path) -> GitResult<OpOutcome>;
pub fn cherry_pick(&self, repo: &Path, commit: &str) -> GitResult<OpOutcome>;             // 冲突时 ok:false + conflicts
pub fn cherry_pick_continue(&self, repo: &Path) -> GitResult<OpOutcome>;
pub fn cherry_pick_abort(&self, repo: &Path) -> GitResult<OpOutcome>;
pub fn reset(&self, repo: &Path, commit: &str, mode: ResetMode) -> GitResult<OpOutcome>;  // git reset --soft/--mixed/--hard commit
```

标签、储藏、远程：

```rust
pub fn tag(&self, repo: &Path, name: &str, message: Option<&str>, target: Option<&str>) -> GitResult<OpOutcome>;
    // message 非空 -> annotated -a -m；target None -> HEAD
pub fn delete_tag(&self, repo: &Path, name: &str) -> GitResult<OpOutcome>;
pub fn stash_push(&self, repo: &Path, message: &str, include_untracked: bool) -> GitResult<OpOutcome>;
    // git stash push [-u] [-m message]；无改动时 ok:false
pub fn stash_apply(&self, repo: &Path, index: usize) -> GitResult<OpOutcome>;
pub fn stash_pop(&self, repo: &Path, index: usize) -> GitResult<OpOutcome>;
pub fn stash_drop(&self, repo: &Path, index: usize) -> GitResult<OpOutcome>;
pub fn add_remote(&self, repo: &Path, name: &str, url: &str) -> GitResult<OpOutcome>;
pub fn remove_remote(&self, repo: &Path, name: &str) -> GitResult<OpOutcome>;
pub fn set_remote_url(&self, repo: &Path, name: &str, url: &str) -> GitResult<OpOutcome>;
pub fn fetch(&self, repo: &Path, remote: Option<&str>, prune: bool) -> GitResult<OpOutcome>; // None -> --all
pub fn pull(&self, repo: &Path, remote: Option<&str>, branch: Option<&str>, rebase: bool) -> GitResult<OpOutcome>;
    // 两者 None -> git pull [--rebase]；否则 git pull [--rebase] remote branch；冲突 -> ok:false + conflicts
pub fn push(&self, repo: &Path, remote: Option<&str>, branch: Option<&str>, set_upstream: bool, tags: bool, force: bool) -> GitResult<OpOutcome>;
    // 两者 None -> git push；否则 git push [--force-with-lease] [--tags] [-u] remote branch
```

仓库创建 / 克隆：

```rust
pub fn init_repo(&self, parent_dir: &Path, name: &str) -> GitResult<PathBuf>;
    // 校验 name 非空、不含路径分隔符、不为 "."/".."；创建 parent_dir/name（已存在必须为空目录），git init -b main，返回仓库根
pub fn clone_repo(&self, url: &str, dest: &Path, recursive_submodules: bool) -> GitResult<PathBuf>;
    // dest 可不存在或为空目录；git clone [--recurse-submodules] -- url dest；失败 Err（含 git stderr）；返回仓库根
pub fn configure_identity(&self, repo: &Path, name: Option<&str>, email: Option<&str>) -> GitResult<()>;
    // 新增（v1 向后兼容追加）：将非空的 name/email 写入仓库本地 git config（user.name / user.email），不修改全局配置
```

## 5. 书签与配置（`rt_core::config`，在顶层 re-export）

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bookmark { pub id: String, pub name: String, pub path: PathBuf, pub group: Option<String> }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiPrefs {
    pub theme: ThemeKind,
    pub show_sidebar: bool,        // default true
    pub sidebar_width: f32,        // default 280.0, clamp 200..=420
    pub window_width: f32,         // default 1440.0
    pub window_height: f32,        // default 900.0
    pub window_x: f32,             // default 0.0 (0 表示居中)
    pub window_y: f32,
    pub window_maximized: bool,
    pub history_split: f32,        // 历史页上下分栏比例：上方历史列表占比 0.30..=0.75，default 0.46
    pub details_width: f32,        // 历史页下方左侧详情列宽，default 360.0, 260..=560
    pub log_scope: LogScope,       // 搜索默认范围，default Current
    pub diff_wrap: bool,           // default false
    pub show_graph: bool,          // default true
    pub active_tab: TabKind,       // default History
    pub confirm_discard: bool,     // default true
}
impl Default for UiPrefs { ... }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AppConfig {
    pub bookmarks: Vec<Bookmark>,
    pub selected_repo: Option<PathBuf>,
    pub ui: UiPrefs,
    pub git_path: Option<String>,  // 自定义 git 可执行文件；None 自动发现
    pub clone_dir: Option<PathBuf>,
    pub user_name: Option<String>, // 设置页展示/写入新仓库默认身份（仅在 init 时用作 git config 时可留空）
    pub user_email: Option<String>,
    pub ssh: SshConfig,            // #[serde(default)]，旧配置缺少该字段时使用默认 OpenSSH 自动检测
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SshConfig {
    pub client: SshClientKind,       // OpenSsh(默认，"openssh") | Plink("plink")
    pub openssh_path: Option<PathBuf>, // None 时依次自动检测 RUTREE_SSH、PATH、System32\OpenSSH、Git 自带 OpenSSH 等
    pub private_key: Option<PathBuf>,  // OpenSSH：-i；支持 ~ 扩展
    pub config_file: Option<PathBuf>,  // OpenSSH：-F
    pub use_agent: bool,               // 默认 true；为 false 且指定私钥时追加 -o IdentitiesOnly=yes
    pub accept_new_host: bool,         // 默认 true：-o StrictHostKeyChecking=accept-new
    pub plink_path: Option<PathBuf>,   // Plink：None 时自动检测 plink.exe
    pub ppk_key: Option<PathBuf>,      // Plink：-i <key.ppk>
}
pub struct SshInvocation { pub command: String, pub variant: &'static str, pub program: PathBuf, pub client: SshClientKind }
impl SshConfig {
    pub fn resolve_openssh(&self, git_program: Option<&Path>) -> Option<PathBuf>;
    pub fn resolve_plink(&self) -> Option<PathBuf>;
    /// 构造 GIT_SSH_COMMAND（POSIX 单引号安全转义，路径统一为 `/`）与 variant；校验可执行文件/密钥/配置文件存在。
    /// OpenSSH：'<ssh>' -o BatchMode=yes [-o StrictHostKeyChecking=accept-new] [-F '<cfg>'] [-i '<key>' [-o IdentitiesOnly=yes]]
    /// Plink： '<plink>' -batch [-i '<ppk>']
    pub fn invocation(&self, git_program: Option<&Path>) -> GitResult<SshInvocation>;
    /// 校验配置并执行 `<client> -V`（CREATE_NO_WINDOW），返回版本与路径摘要。
    pub fn test(&self, git_program: Option<&Path>) -> GitResult<String>;
    /// 真实认证测试：用与 GIT_SSH_COMMAND 相同的客户端/密钥/配置文件/Agent 设置执行
    /// `ssh -T -o BatchMode=yes -o ConnectTimeout=15 ... git@<host>`（Plink 为 `plink -batch -T ... git@<host>`），
    /// 25 秒超时，捕获 stdout+stderr。仅当输出包含服务器认证成功标记（GitHub "successfully authenticated"、
    /// GitLab "Welcome to GitLab" 等）或进程退出码为 0 时返回 Ok(host + 认证输出)；否则 Err(host + 最后几行错误)。
    /// GitHub 的 `ssh -T` 认证成功时退出码为 1，因此不能只看退出码。
    pub fn test_auth(&self, host: &str, git_program: Option<&Path>) -> GitResult<String>;
}
pub fn quote_ssh_path(path: &Path) -> String;
/// 从 SSH 远程 URL（git@host:path、ssh://user@host[:port]/path）提取小写主机名；HTTPS/本地路径返回 None。
pub fn ssh_host_from_url(url: &str) -> Option<String>;
/// 本机 SSH 环境检测（纯文件系统 + 可执行文件查找，不启动进程）：
/// 扫描 ~/.ssh（默认密钥 id_ed25519/id_ecdsa/id_rsa/id_dsa 等优先，其余带 .pub 的私钥其次）、
/// ~/.ssh/config、~/.ssh 与主目录下的 *.ppk，并返回自动检测到的 OpenSSH 与 Plink 路径。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LocalSshInfo {
    pub ssh_dir: Option<PathBuf>,
    pub config_file: Option<PathBuf>,
    pub keys: Vec<PathBuf>,
    pub ppk_keys: Vec<PathBuf>,
    pub openssh: Option<PathBuf>,
    pub plink: Option<PathBuf>,
}
pub fn detect_local_ssh(git_program: Option<&Path>) -> LocalSshInfo;
```

pub fn config_dir() -> PathBuf; // Windows: %APPDATA%\RuTree；其他: dirs::config_dir()/RuTree
pub fn config_file(data_dir: Option<&Path>) -> PathBuf; // data_dir 优先，否则 config_dir()/config.json
pub fn load_config(data_dir: Option<&Path>) -> AppConfig; // 缺失/损坏均回退 Default，不 panic；损坏文件尽量备份为 config.json.bak
pub fn save_config(data_dir: Option<&Path>, config: &AppConfig) -> GitResult<()>; // 自动建目录，原子写（tmp + rename）
```

`Git` 上的书签辅助方法：

```rust
impl Git {
    /// 校验目录为 Git 仓库；canonicalize 去重；已存在则返回已有书签（名称保持）；否则追加并返回新书签。
    /// 名称取仓库目录名；group 保存传入值。
    pub fn add_bookmark(&self, config: &mut AppConfig, path: &Path, group: Option<String>) -> GitResult<Bookmark>;
    pub fn remove_bookmark(&self, config: &mut AppConfig, path_or_id: &str) -> bool;
    pub fn rename_bookmark(&self, config: &mut AppConfig, id: &str, name: &str) -> bool;
    pub fn create_demo_repo(&self, dir: &Path) -> GitResult<PathBuf>; // 见 §6
}
```

## 6. 演示仓库（`create_demo_repo`）

用于 `rutree --demo`、截图与验收，不依赖全局 git 配置、不访问网络：

- `dir` 不存在或为空目录，或已含 `.rutree-demo` 标记（此时先安全删除该目录再重建）；否则返回 `Err`，不得删除无标记的非空目录。
- 创建真实 Git 仓库并写入 `.rutree-demo` 标记文件（不提交它，或加入 `.gitignore`）。
- 至少 24 个提交，形成可展示多轨合并图的拓扑：`main`、`develop`、`feature/graph-lanes`、`feature/diff-viewer` 各若干提交，至少 2 个合并提交；含中文与英文提交说明、多作者（中文姓名 + 英文名）、不同日期。
- 标签 `v0.1.0`（轻量）与 `v0.2.0`（带说明的附注标签）；带一个本地 bare 远程 `origin`（位于 `<dir>` 同级的 `<dir 名>-remote.git`，若已存在则删除重建）并已推送 `main`、`develop` 与标签。
- 推送后 `main` 再新增 1 个本地提交，使 `main` 相对 `origin/main` 为 ahead 1。
- 工作区有可展示的未提交更改：至少 2 个已暂存文件、2 个未暂存修改文件、1 个未跟踪文件；至少有 1 条 stash 记录。
- 文件内容为真实感代码/文档（`src/main.rs`、`src/graph.rs`、`src/diff.rs`、`src/ui.rs`、`README.md`、`docs/CHANGELOG.md` 等），确保修改类 diff 有多种 hunk。
- 用 `-c user.name=... -c user.email=...` 与 `GIT_AUTHOR_DATE`/`GIT_COMMITTER_DATE` 固定身份和日期，提交需成功；最后返回仓库根路径。

## 7. 质量要求

- `cargo test -p rt-core` 覆盖：仓库校验/非仓库、空仓库、状态解析（含暂存+未暂存、重命名、未跟踪、冲突）、暂存/取消暂存、提交（普通/amend/空消息/无改动）、diff 解析（增删改、多 hunk、二进制、重命名、根提交）、分支创建/检出/删除、合并快进/非快进/冲突、取消合并、变基与冲突继续/中止、拣选、重置、标签、stash push/apply/pop/drop、远程 add/fetch/pull/push/clone（用本地 bare 仓库，不联网）、init、书签/配置持久化与损坏恢复、graph 行不变量（每行 bottoms 与下一行 tops 一致、颜色/轨道合法）、demo 仓库、SSH 配置（OpenSSH/Plink 命令构造、空格/撇号/中文路径单引号转义、`~` 展开、Agent/IdentitiesOnly/StrictHostKeyChecking 选项、缺失文件错误、`~/.ssh` 密钥/配置/PPK 扫描顺序、SSH 远程 URL 主机解析、真实认证输出成功/失败判定与 GitHub 退出码 1 处理、认证探针参数、`system` 主题与旧配置兼容）。
- 代码通过 `cargo fmt --all -- --check` 与 `cargo clippy -p rt-core --all-targets -- -D warnings`。
- 不调用 shell 拼接字符串执行（除 Windows 下找不到 git 时可用 `where`），参数一律以 argv 传递；严格校验用户输入的路径/分支名（不把以 `-` 开头的名称作为选项传给 git，必要时用 `--` 或拒绝）。
- 在 `crates/rt-core/WORKLOG.md` 记录实现进度、测试命令与结果、已知限制。
