# RuTree rt-core 开发记录

## 模块职责

| 文件 | 职责 |
| --- | --- |
| `src/model.rs` | 公共数据模型：`RepoInfo` / `RepoSnapshot` / `Commit` / `Branch` / `Tag` / `Remote` / `Stash` / `FileChange` / `DiffHunk` / `GraphRow`（含 `parent_lanes`）/ `OpOutcome` 等 |
| `src/process.rs` | `Git` 句柄与子进程封装：`Git::discover`、Windows 常见 Git 路径、统一 `-c core.quotepath=false -c color.ui=false`、`GIT_TERMINAL_PROMPT=0` / `GIT_EDITOR=true`、禁止分页、`run_env`、`strip_verbatim`（去除 `\\?\` 前缀）、路径规范化、失败摘要提取 |
| `src/lib.rs` | 全部 Git 查询与写操作：`repo_info`、`snapshot`、`history` / `history_for`、`search_commits`、`status`、`commit_detail`、`commit_file_diff`、`working_file_diff`、暂存/丢弃/提交、分支/检出/合并/变基/拣选/重置、标签、储藏、远程、fetch/pull/push、init/clone、提交图 `build_graph` |
| `src/diff.rs` | 单文件统一 diff 解析（多 hunk、行号、`\ No newline`、二进制标记、内容行以 `++`/`--` 开头时不误判为文件头），含 4 个单元测试 |
| `src/config.rs` | `AppConfig` / `UiPrefs` / `Bookmark` 持久化（`%APPDATA%\RuTree\config.json` 或 `--data-dir`），原子写、损坏备份 `.bak`、数值夹紧、书签增删改与去重 |
| `src/demo.rs` | `create_demo_repo`：确定性演示仓库（24 个提交、4 个本地分支、2 次 `--no-ff` 合并、轻量 `v0.1.0` + 附注 `v0.2.0`、bare `origin`、`main` ahead 1、1 条 stash、2 已暂存 + 2 未暂存 + 1 未跟踪），提交/合并/tag 均通过 `run_env` 固定作者/提交者日期 |
| `tests/core.rs` | 6 个端到端冒烟集成测试（初始化/提交/历史/diff、分支标签储藏配置、diff 解析+demo、bare 远程克隆与 bare 信息、合并冲突中止+丢弃、空仓库与取消暂存全部） |
| `tests/extended.rs` | 17 个扩展集成测试：提交图连续性与远端引用分类、自定义远端名、状态解析（暂存+未暂存、重命名、中文/空格路径）、暂存/提交/amend/丢弃/删除未跟踪、根提交/合并/重命名/二进制/过大/冲突 diff、分支/标签/远程/stash、fetch/pull/push 冲突与失败摘要、rebase/cherry-pick/reset/merge --no-ff、init/clone/搜索/配置/书签/非法参数、demo 契约、丢弃暂存重命名、选项注入防护 |

## 验证记录（2026-12-29，队长接管后最终结果）

环境：Rust 1.101.0 GNU、Git 2.53.0.windows.1、w64devkit gcc，`CARGO_TARGET_DIR=F:\WorkSpace\RuTree\crates\rt-app\target`。

| 命令 | 结果 |
| --- | --- |
| `cargo test -p rt-core --offline` | 27 通过、0 失败（4 单元 + 6 `core.rs` + 17 `extended.rs`） |
| `cargo clippy --workspace --all-targets --offline -- -D warnings` | 通过（0 警告） |
| `cargo fmt --all -- --check` | 通过 |

## 开发过程与队长接管修复

- 开发成员完成首版并跑通 `cargo check`，随后因上游服务 503 中断；队长接管后逐项修复并补齐测试。
- 修复 `refs/stash` 泄漏进历史：`LogScope::All` 改用 `--branches --remotes --tags HEAD`，不再使用 `--all`。
- 修复引用分类：根据仓库真实 remote 名判定远程分支，`feature/x` 这类本地分支不再误判；`origin/x` 以外远端名同样正确。
- 提交图 `build_graph` 重写为稳定轨道算法并新增 `GraphRow.parent_lanes`，`rows[i].bottoms == rows[i+1].tops` 恒成立；修复非当前轨道合并/分叉缺少连线的问题（UI `segments()` 同步支持）。
- 修复 `commit_detail` / `commit_file_diff`：合并提交相对第一父提交、根提交使用 `git show --root`、`-z` 解析重命名/复制与数字统计，支持中文路径。
- 修复 diff 解析：hunk 内以 `++`/`--` 开头的内容行不再被误判为文件头；`Binary files` 只在 hunk 外识别；未跟踪文件合成 diff 时检测二进制/空文件/过大（>1MB）；冲突文件显示工作区内容（含冲突标记）作为上下文行；暂存重命名同时传入新旧路径。
- 修复 `unstage_all`：有 HEAD 时使用 `git reset -q HEAD`（正确处理重命名），空仓库逐项 `git rm --cached`。
- 重写 `discard_tracked`：按 HEAD 文件集合分类，恢复已跟踪修改/删除、取消暂存新增文件（保留在磁盘为未跟踪）、还原暂存重命名（恢复旧路径并删除新路径）、忽略纯未跟踪文件；修复空仓库下对未暂存新增文件报错。
- 修复路径：`canonical_path` / `strip_verbatim` 去掉 Windows `\\?\` 前缀，书签和 demo 远端路径不再出现扩展前缀。
- 统一 Git 调用：`-c core.quotepath=false -c color.ui=false`，失败摘要优先提取 `fatal:`/`error:`/`CONFLICT` 行，冲突时摘要为中文冲突提示；`git switch --detach`、远端分支名保留斜杠（`origin/feature/x` → `feature/x`）。
- 修复 `pull`/`push` 仅给分支不给远程时被误当作远程名的问题（默认 `origin`）；`add_remote`/`set_remote_url` 拒绝空值或 `-` 开头 URL。
- 修复 `stash_push` 在无改动时 git 仍返回 0 的问题：输出含 `No local changes to save` 时返回 `ok: false`。
- 修复 demo：合并与附注 tag 使用 `run_env` 固定 `GIT_COMMITTER_DATE`，全部演示提交/合并/标签日期确定（2024-01）；首个分支颜色改为蓝（0 号色），主轨为品牌蓝。
- 补充 `tests/extended.rs` 覆盖上表场景；修复测试自身依赖 CRLF 换行、坐标假设等不稳定点。

## 已知限制

- `history` 默认最多 1000 条（`limit == 0` 即 1000），搜索也只在前 1000 条历史内过滤；超大仓库不会全量加载。
- 通过本机 `git` CLI 执行操作，未链接 libgit2；凭据认证交给系统 Git 凭据管理器，UI 不弹出用户名/密码输入（`GIT_TERMINAL_PROMPT=0`，失败信息返回界面）。
- 冲突解决提供工作区文件查看、`git add` 标记已解决、继续/中止入口，未实现逐块采用我方/对方。
- commit/tag 创建按本机 Git 配置的签名设置执行；若开启 `commit.gpgsign` 且签名环境不可用会返回 Git 错误（由 UI 展示）。
- 附注标签/分支/储藏时间使用 Git `format-local` 本地时区；`FileDiff` 解析器不解析组合冲突 diff（`@@@`），冲突文件改用工作区内容展示。

## 只读审查后的修复（2026-12-30）

只读审查成员返回 20 条意见后，核心侧逐项修复并补测：

- `GIT_LITERAL_PATHSPECS=1`：所有 git 调用统一启用字面量 pathspec，`pages/[id].tsx`、`[ab].txt` 等文件名不再被当作 glob/魔法；新增 `literal_pathspecs_never_expand_wildcards_or_magic` 覆盖暂存/丢弃/删除未跟踪/diff。
- `commit(stage_all=true)` 检查 `git add -A` 的 `ok`，失败直接返回，不再提交陈旧暂存区。
- 单文件取消暂存暂存重命名：`unstage` 自动把 `old_path` 一并加入 pathspec；新增 `single_file_unstage_of_staged_rename_restores_both_index_entries`。
- `search_commits` 复用完整历史的 `GraphRow`，不再对稀疏结果重建轨道；新增 `search_results_reuse_full_history_graph_rows` 验证行与完整历史一致且轨道不膨胀。
- 未跟踪/冲突文件先 `fs::metadata` 判断大小（>1MB 直接返回/跳过计数）再读取，避免大文件读入内存；status 仅对 ≤1MB 未跟踪文件统计行数。
- `branches/tags/remotes/stashes` 检查退出码并返回 `GitError`；`branches` 用 `for-each-ref %(upstream:track)` 解析 ahead/behind、用 `symbolic-ref` 取当前分支；`tags` 用 `%(*objectname)` 解引用，移除逐条 `rev-list`。
- `remotes()` 修复 push 地址查找（`git remote -v` 用制表符分隔导致之前总回退为 fetch 地址）；`set_remote_url` 在 fetch/push 地址原本不同时同步更新 push URL；新增 `remote_edit_updates_distinct_push_url_and_identity_configures_new_repo`。
- 新增 `Git::configure_identity(repo, name, email)` 写入仓库本地 `user.name`/`user.email`（供新建仓库使用配置的默认身份），已记入 CORE_API 并测试。
- 配置结构 `AppConfig`/`UiPrefs` 加 `#[serde(default)]`、`Bookmark.group` 缺省容忍；`save_config` 直接 `rename` 覆盖旧文件（不再先删后改名），失败清理临时文件；新增 `config_tolerates_missing_fields_when_loading_older_files`。
- `numstat` 改用 `-z -M` 并解析重命名记录，暂存重命名的增删统计正确。
- `parse_unified_diff` 仅把独立 `Binary files ... differ` / `GIT binary patch` 头识别为二进制，路径中含该字样不再误判。
- 最终验证：`cargo test --workspace --offline --locked` 共 59 通过（rt-core 27、rt-app 32）；clippy / fmt 通过；见 rt-app WORKLOG 的最终记录。

## 最终复核（开发成员）

- `cargo test -p rt-core --offline --locked`：通过，27 个测试全部通过（4 个单元测试、6 个 `core` 集成测试、17 个 `extended` 集成测试），无失败；Doc-tests 0 个。
- `cargo clippy -p rt-core --all-targets --offline --locked -- -D warnings`：通过，无警告。
- `cargo fmt -p rt-core -- --check`：通过，格式无需修改。

## 主题跟随系统与 SSH 配置（2026-12-30 晚八）

- `ThemeKind` 增加 `System`（serde `"system"`，旧配置 `"light"`/`"dark"` 与缺少 `ssh` 字段均向后兼容），默认仍为 `Light`。
- 新增 `crates/rt-core/src/ssh.rs`（顶层 re-export）：`SshClientKind::{OpenSsh, Plink}`、`SshConfig`（`client`、`openssh_path`、`private_key`、`config_file`、`use_agent`、`accept_new_host`、`plink_path`、`ppk_key`，`#[serde(default)]`）、`SshInvocation`、`quote_ssh_path`、`openssh_candidates`、`plink_candidates`、`SshConfig::resolve_openssh/resolve_plink/invocation/test`；支持 `~` 展开，OpenSSH 自动检测 `RUTREE_SSH` → `PATH` → `C:\Windows\System32\OpenSSH\ssh.exe` → Git for Windows 自带 `usr\bin\ssh.exe`（含从当前 git.exe 祖先目录推导），可执行文件/私钥/配置文件均校验存在。
- `GIT_SSH_COMMAND` 构造：OpenSSH `'<ssh>' -o BatchMode=yes [-o StrictHostKeyChecking=accept-new] [-F '<cfg>'] [-i '<key>' [-o IdentitiesOnly=yes]]`（`GIT_SSH_VARIANT=ssh`）；Plink `'<plink>' -batch [-i '<ppk>']`（variant `plink`）；路径统一 `/` 并做 POSIX 单引号转义（含空格、撇号）。`test()` 以 `CREATE_NO_WINDOW` 执行 `<client> -V` 返回版本摘要。
- `Git` 句柄新增 `ssh_command`/`ssh_variant` 字段与 `apply_ssh(&SshConfig)`、`ssh_command()`、`ssh_variant()`；`run_env` 注入 `GIT_SSH_COMMAND` / `GIT_SSH_VARIANT`（失败不影响旧配置）。
- `AppConfig` 新增 `ssh: SshConfig`（`#[serde(default)]`）。
- 测试：新增 `ssh::tests` 6 个（OpenSSH 默认/Agent 选项、空格/撇号/配置文件引号转义、Plink `-batch`+`.ppk`、缺失文件报错、`~` 展开、配置往返与 `system` 主题/旧配置兼容）。`cargo test -p rt-core --offline --locked`：33 通过（10 lib + 6 core + 17 extended），clippy/fmt 通过。
- 真实链路验证：临时集成测试中以 `SshConfig::default()` 生成 `'C:/Windows/System32/OpenSSH/ssh.exe' -o BatchMode=yes -o StrictHostKeyChecking=accept-new`，`Git::clone_repo("git@github.com:Johnny5826/RuTree.git", …)` 成功（验证后已删除临时测试文件，未留在仓库）。

## SSH 本机回显与真实认证测试（2026-12-30 晚九）

- 用户反馈：本机已有 SSH 密钥但界面字段为空未回显；「测试 SSH」仅运行 `-V` 即提示成功，无法确认是否真的可认证。
- 新增 `LocalSshInfo` 与 `detect_local_ssh(git_program)`：纯文件系统 + 可执行文件检测（不启动进程），扫描 `~/.ssh`：默认密钥 `id_ed25519`、`id_ecdsa`、`id_rsa`、`id_dsa`、`id_ed25519_sk`、`id_ecdsa_sk` 优先，其次带同名 `.pub` 的自定义私钥（忽略 `known_hosts`/`authorized_keys`）；检测 `~/.ssh/config`、`~/.ssh` 与主目录的 `*.ppk`、可用的 `ssh.exe` 与 `plink.exe`。
- 新增 `ssh_host_from_url`：从 `git@host:path` / `ssh://user@host[:port]/path` 提取并校验小写主机名；拒绝 HTTPS、本地路径（含 `C:\` 盘符路径）、相对路径及以 `-` 开头的选项注入。
- 新增 `SshConfig::test_auth(host, git_program)`：与真实 Git 操作一致的客户端/密钥/配置/Agent 选项，OpenSSH 执行 `-T -o BatchMode=yes -o ConnectTimeout=15 [-o StrictHostKeyChecking=accept-new] [-F cfg] [-i key [-o IdentitiesOnly=yes]] git@<host>`，Plink 执行 `-batch -T [-i ppk] git@<host>`，`CREATE_NO_WINDOW`、25 秒超时（超时 kill 子进程）。依据输出中 `successfully authenticated` / `Welcome to GitLab` / `authenticated via ssh key` / `authenticated using` 或退出码 0 判成功（GitHub `ssh -T` 认证成功但退出码为 1），否则返回最后至多 3 行真实错误。
- 新增 4 个单元测试（`local_ssh_scan_finds_default_and_custom_keys_config_and_ppk`、`ssh_hosts_parse_from_remote_urls`、`auth_probe_reports_github_success_and_real_failures`、`auth_command_targets_git_host_with_real_options`）；rt-core 单元测试 14 个（diff 4 + ssh 10）。
- 真实链路验证（临时测试，已删除）：本机检测到 `C:\Users\Admin\.ssh\id_ed25519` 与 `C:\Windows\System32\OpenSSH\ssh.exe`；默认配置真实认证返回 `github.com：Hi Johnny5826! You've successfully authenticated, but GitHub does not provide shell access.`；故意使用损坏私钥且关闭 Agent 时返回失败（`bad permissions ... Permission denied (publickey).`），证明测试不是固定成功提示。

- 最终验证：`cargo test --workspace --offline --locked` 100 通过（rt-core 37、rt-app 38、rt-setup 20、rt-ui-kit 5），clippy/fmt 通过；release 客户端 SHA256 `6DA4FFDBCD6BA7773AD7927FF495392540D82262EA171960D87B5008ADC20CDD`，安装器 SHA256 `AA6B3A460004E22BF7CC1B45E1557F2B48750D4589D9FB944C2E7E9C899E53C6`。
