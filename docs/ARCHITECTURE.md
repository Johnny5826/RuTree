# RuTree 架构说明

## 1. 总览

```
┌──────────────────────────── rt-app (GPUI 0.3) ────────────────────────────┐
│  main.rs  CLI/窗口/字体            AppView (app.rs) ── Render ── layout.rs │
│  cli.rs --data-dir/--repo/--demo/--demo-view        ├─ menus.rs 菜单/右键浮层  │
│                                                     ├─ sidebar.rs 书签/引用树  │
│  forms.rs  表单草稿/校验/提交        model.rs 状态   ├─ history.rs 提交图/详情  │
│  dialogs.rs 模态/设置/关于/快捷键     │  AppModel    ├─ diff_view.rs Diff 视图 │
│  commands.rs 命令分发/剪贴板/外部程序 │  UiPrefs     ├─ changes.rs 文件状态     │
│  repository.rs 打开/刷新/搜索/提交详情 │  Config      ├─ lists.rs 分支/标签/…   │
│  ops.rs 类型化 Git 变更 + 冲突处理     │             └─ widgets/icons/theme   │
│  input.rs 单行 TextInput（IME 安全）  │                                      │
└───────────────────────────────────────┬────────────────────────────────────┘
                                        │ 同步函数调用（后台线程执行）
┌───────────────────────────────────────▼────────────────────────────────────┐
│                        rt-core（纯 Rust，无 UI 依赖）                        │
│  Git 句柄（process.rs）── 调用本机 git CLI（argv 传参，无 shell 拼接）        │
│  repo_info / snapshot / history(_for) / search_commits / commit_detail      │
│  commit_file_diff / working_file_diff / parse_unified_diff / build_graph    │
│  stage / unstage / discard_tracked / delete_untracked / commit              │
│  create_branch / checkout_* / merge / rebase / cherry_pick / reset          │
│  tag / stash_* / remote / fetch / pull / push / init / clone / demo         │
│  config.rs（AppConfig 原子持久化 + 书签）   demo.rs（确定性演示仓库）          │
└────────────────────────────────────────────────────────────────────────────┘
```

- **rt-core** 不知道 GPUI，也不持有任何全局可变状态；`Git` 句柄保存 `git` 可执行文件路径以及可选的 `GIT_SSH_COMMAND` / `GIT_SSH_VARIANT`，`Clone + Send + Sync`，所有函数均可在后台线程安全调用。
- **rt-app** 是单窗口立即模式 UI 的保留模式外壳：`AppModel` 保存所有状态，`AppView` 实现 `Render`，每帧根据状态生成 GPUI 元素树；交互通过 `cx.listener` 修改 `AppView`/`AppModel` 后 `cx.notify()` 触发重绘。
- 主程序不使用 `unsafe` 执行外部命令；唯一的小段 `unsafe` 在 `theme.rs` 中通过 `advapi32!RegGetValueW` 只读查询 Windows 个性化设置（`AppsUseLightTheme`）。外部进程执行包括 `git`（参数数组）、SSH 客户端版本测试（OpenSSH/Plink `-V`）以及用户触发的 `explorer.exe`/`cmd.exe`；安装器使用少量 Win32/注册表 API。

## 2. 核心引擎关键设计

### 2.1 Git 进程封装（`process.rs`）

- 每次调用都注入 `-c core.quotepath=false -c color.ui=false`，环境变量 `GIT_TERMINAL_PROMPT=0`、`GIT_EDITOR=true`、`GIT_PAGER=cat`、`PAGER=cat`、`GIT_EXTERNAL_DIFF=`、`LC_ALL=C`、`LANG=C`、`GIT_OPTIONAL_LOCKS=0`、`GIT_LITERAL_PATHSPECS=1`，避免交互式挂起与本地化解析差异，并保证 `pages/[id].tsx`、`[ab].txt` 等含通配字符的文件名按字面路径处理（不会误删/误暂存其它文件）。若 `Git` 句柄已通过 `apply_ssh` 附加 SSH 配置，则额外注入 `GIT_SSH_COMMAND` 与 `GIT_SSH_VARIANT`，覆盖所有 clone/fetch/pull/push 等远程操作。
- `run_env` 允许演示仓库生成时固定 `GIT_AUTHOR_DATE` / `GIT_COMMITTER_DATE`。
- **SSH 配置（`ssh.rs`）**：`SshConfig`（`client` 默认 OpenSSH，可选 Plink；`openssh_path`、`private_key`、`config_file`、`use_agent`、`accept_new_host`、`plink_path`、`ppk_key`）持久化在 `AppConfig.ssh`（`#[serde(default)]` 兼容旧配置）。OpenSSH 自动检测顺序：`RUTREE_SSH`、`PATH` 中 `ssh.exe`、`C:\Windows\System32\OpenSSH\ssh.exe`、Program Files / `%LOCALAPPDATA%` 下 Git 的 `usr\bin\ssh.exe`，以及由当前 `git.exe` 祖先目录推导的 `<root>\usr\bin\ssh.exe`；可用 `openssh_path` 显式覆盖。`invocation()` 生成 `'<exe>' -o BatchMode=yes [-o StrictHostKeyChecking=accept-new] [-F '<cfg>'] [-i '<key>' [-o IdentitiesOnly=yes]]`（Plink：`'<plink>' -batch [-i '<ppk>']`），路径统一为 `/` 并用 POSIX 单引号转义（`'` → `'\''`），私钥/配置/可执行文件路径均先做 `~` 展开并校验存在。`test()` 以 `CREATE_NO_WINDOW` 运行 `<client> -V` 返回首行版本与路径。`detect_local_ssh()` 只读扫描 `~/.ssh`（`id_ed25519`/`id_ecdsa`/`id_rsa`/`id_dsa` 等默认名优先，其次带 `.pub` 的私钥）、`~/.ssh/config`、`~/.ssh` 与主目录的 `.ppk`，并解析当前可用 `ssh.exe`/`plink.exe`；`ssh_host_from_url()` 从 `git@host:path`、`ssh://user@host[:port]/path` 提取测试主机并拒绝 HTTPS/本地路径/选项注入。`test_auth(host)` 以与真实 Git 操作相同的客户端、密钥、配置与 Agent 选项执行 `ssh -T -o BatchMode=yes -o ConnectTimeout=15 ... git@<host>`（Plink：`plink -batch -T ... git@<host>`），25 秒超时并 `CREATE_NO_WINDOW`；GitHub 认证成功时退出码为 1，因此依据输出中的 `successfully authenticated`/`Welcome to GitLab` 等标记或退出码 0 判定成功，否则返回最后几行真实错误（如 `Permission denied (publickey)`）。启动与保存设置时对 `Git` 句柄调用 `apply_ssh`：失败不阻塞启动，错误存入 `AppModel.ssh_error` 并在 SSH 设置页显示；保存设置时 SSH 校验失败则切换到 SSH 页且不关闭对话框。
- `Git::discover` 依次检查 `RUTREE_GIT`、`PATH`、Windows 常见安装位置；`Git::with_program` 用于设置页自定义路径。
- 路径：`canonical_path` / `strip_verbatim` 去除 `fs::canonicalize` 在 Windows 上添加的 `\\?\` 前缀；仓库内路径统一 `/` 分隔、相对仓库根。
- 变更类操作返回 `OpOutcome { ok, summary, output, conflicts }`：Git 非 0 退出不抛 `Err`，失败摘要优先取 `fatal:`/`error:`/`CONFLICT` 行；仅基础设施错误（git 无法启动、路径不存在等）返回 `Err(GitError)`。
- 以 `-` 开头的用户输入（路径、分支、标签、URL、revision 等）在核心入口统一拒绝，防止选项注入；外部命令从不经 shell 拼接。

### 2.2 历史加载与提交图

- `history(repo, All, limit)` 使用 `git log --date-order --branches --remotes --tags HEAD --max-count=N --format=...`，排除内部 `refs/stash`；`Current` 只走 HEAD；`history_for(rev)` 用于历史分支选择器、侧栏分支/标签过滤。`limit == 0` 视为 1000。`search_commits` 在完整历史上过滤并复用原 `GraphRow`，不再对稀疏子集重建提交图。分支 ahead/behind 通过 `for-each-ref %(upstream:track)` 一次取得，标签通过 `%(*objectname)` 解引用，避免逐分支/逐标签派生查询进程；只读查询检查 `git` 退出码并把失败上报为错误而非空列表。
- 历史视图默认显示**当前分支**（打开仓库时 `open_repo` 以 `LogScope::Current` 加载快照，`AppModel.history_all = false`、`revision = None`）；顶部下拉选择器「当前分支/所选分支 ▾」替代旧的分段开关，弹出「选择分支」面板，含「所有分支」、本地分支（当前分支带「当前」标签与勾选）和远程分支；选择当前分支/其它本地或远程分支分别走 `revision(None)` / `revision(Some(full_ref))`，选择「所有分支」设置 `history_all = true` 并加载 `LogScope::All`。`refresh()` 依据 `history_all` 选择快照范围；从侧栏点击分支/标签或历史选择器选中具体 ref 时清除 `history_all`。`UiPrefs::default().log_scope` 改为 `Current`，设置页对应项改为「搜索默认范围」（搜索标签页仍保留自己的所有/当前分支开关）。
- `%D` 装饰解析时用仓库真实 remote 名区分远程分支与带斜杠的本地分支，去重并标记 `HEAD ->` / 标签。
- `build_graph(commits)`（`lib.rs`）：
  - 活跃轨道 `Vec<(目标提交ID, 颜色)>`，`tops` 为本行前轨道，`bottoms` 为本行后轨道，因此 `rows[i].bottoms == rows[i+1].tops`。
  - 提交位于等待它的轨道；否则在右侧新增轨道（首条轨道颜色为 0/蓝，新分支取未占用颜色）。
  - 第一父提交优先复用提交自己的轨道；若该父提交已有轨道，则保持原轨道并通过 `GraphRow.parent_lanes` 记录连接位置；额外合并父提交复用已有轨道或在右侧新建轨道。
  - UI `history.rs::segments` 绘制：所有 tops/bottoms 竖线；消失于圆点/从圆点新增的轨道在 `mid` 处画水平连接；`parent_lanes` 中贯穿其他轨道的父提交额外画圆点到该轨道的水平线。
- 过滤/搜索不重算图，只用原始索引挑行；节点与连接仍按原始 `GraphRow` 绘制。

### 2.3 状态与 Diff

- `git status --porcelain=v1 -z --untracked-files=all` 解析为 `staged` / `unstaged` / `conflicts` / `untracked` 四组；重命名/复制读取后续 NUL 分隔的旧路径；冲突编码（`UU AA DD AU UA DU UD`）进入 `conflicts`；`numstat` 与未跟踪文件行数补充增删统计。
- `commit_detail`：合并提交与第一父提交比较，根提交用 `git show --root`，`-z --name-status -M` 与 `--numstat -z -M` 处理重命名/中文/空格路径与统计。
- `parse_unified_diff`（`diff.rs`）：hunk 内任何以 `+`/`-`/空格 开头的行都是内容（包括 `+++`/`---` 开头的代码行）；`Binary files`/`GIT binary patch` 仅在没有活动 hunk 时识别；`\ No newline` 生成 `NoNewline` 行；多 hunk 重建新旧行号。
- `working_file_diff`：未跟踪文件读取原始字节，检查 >1 MB、NUL/非 UTF-8（二进制）、空文件，再合成新增 hunk；冲突文件把工作区内容（含冲突标记）作为上下文行返回；其余情况按暂存/未暂存执行 `git diff [-M] [--cached] -- <新路径> [旧路径]`。
- `commit_file_diff`：有父提交时 `git diff parent commit -M -U3 -- paths`，根提交用 `git show --root`；路径同时包含重命名的新旧路径。

### 2.4 写操作

- 暂存/取消暂存：`git add --`、`git reset -q HEAD --`；无 HEAD 的空仓库使用 `git rm --cached -r -q --`；整库取消暂存区分有 HEAD（整索引 reset，正确还原重命名）与空仓库（枚举已暂存路径）。
- `discard_tracked` 先根据 `ls-tree HEAD` 与当前 status 规划三类操作：HEAD 中存在（reset + `checkout HEAD --` 恢复）、仅索引中存在（reset 取消暂存，文件留在磁盘为未跟踪）、纯未跟踪（忽略）；暂存重命名恢复旧路径并删除新路径。未跟踪文件删除使用 `git clean -f -q --` 且只允许当前 status 中的未跟踪路径。
- 合并/变基/拣选/拉取冲突：Git 失败后查询冲突文件列表放入 `OpOutcome.conflicts`，仓库状态通过 `MERGE_HEAD` / `rebase-merge|rebase-apply` / `CHERRY_PICK_HEAD` 判定，UI 显示继续/中止入口。
- 重置：`git reset --soft|--mixed|--hard <commit>`，仅在 UI 的重置对话框（Hard 红色警示）触发。
- 配置：`AppConfig` 序列化到 `config.json`，写入临时文件后替换；损坏文件备份 `config.json.bak` 并回退默认；数值夹紧。

### 2.5 演示仓库

`demo.rs` 使用真实 `git init` / commit / merge / tag / push 构建确定性历史（详见 README），通过 `run_env` 设置作者与提交者日期、`-c user.name/user.email` 设置身份，合并使用 `--no-ff`，附注标签用 `-a -m` 并固定 `GIT_COMMITTER_DATE`。只有带 `.rutree-demo` 标记的目录会被重建，避免误删用户数据。

## 3. 界面状态与交互（rt-app）

### 3.1 状态模型

- `AppModel`（`model.rs`）：`config: AppConfig`、`dir`（`--data-dir`）、`git`、`version`、`repo: Option<RepoSnapshot>`、`revision`、各列表选中项 `Selection`、两块面板 `Panel`（历史历史/搜索各自独立的 `id/detail/preview/request/scroll`）、`working: Preview`、`details` LRU 缓存（≤64）、表单状态 `Form`（含外观草稿 `prefs: UiPrefs`、SSH 草稿 `ssh: SshConfig` 与打开设置时检测的本机环境 `local_ssh: LocalSshInfo`）、`ssh_error`、菜单、toast、`busy`、`generation` 与请求票据 `counter`。
- `AppView`（`app.rs`）：持有 `AppModel`、20 个长期存在的 `TextInput` 实体（`Field` 枚举：保留的快捷输入槽、侧栏筛选、提交筛选、提交说明/描述、搜索页、四个列表筛选、文件状态搜索框、9 个通用表单槽 `Form(0..=8)`——0 克隆目录、1 Git 路径、2/3 用户名/邮箱、4–6 OpenSSH 可执行文件/私钥/配置文件、7–8 Plink 可执行文件/`.ppk`）、焦点句柄、分栏拖动状态、文件状态排序方向与「提交选项」浮层开关。提交说明/描述与文件状态搜索框以 `frameless` 模式渲染（无独立边框），嵌入共享边框的提交说明框与搜索框；输入框不随对话框重建，打开表单时只 `set_value` 与更新 placeholder，保证焦点/IME 稳定。应用启动后另有一个 0.9 秒间隔的前台轮询任务，仅在主题为「跟随系统」时读取系统主题并在变化时 `Palette::apply` + `cx.notify()`。
- `theme.rs`：线程本地 `DARK`/`HAS_MONO` 开关 + `Palette` 语义色（`colors!` 宏生成浅/深双值 getter）；`ThemeKind::{Light, Dark, System}` 经 `Palette::resolve_dark_with(kind, system_dark)` 解析，`System` 在 Windows 上读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`（DWORD 0=深色，读取失败回退浅色），`preview(System)` 按当前系统方向返回预览色；`icons.rs` 用 24×24 描边 SVG 路径绘制全部图标与 RuTree 标志。

### 3.2 后台任务与竞态防护

`AppView::background(cx, work, receive)` 把闭包提交到 GPUI 后台执行器，完成后回到 UI 线程；若 `generation` 已变化则丢弃结果。

- `generation` 在切换/关闭仓库与每次 `accept(snapshot)` 时递增，使旧仓库或旧快照派生的任务（提交详情、diff、搜索等）失效。
- 面板内另有请求票据：`Panel.request`（选中提交）、`Preview.request`（文件 diff）、`revision_request`、`search_request`；迟到结果只能更新与其票据匹配的目标。
- `busy: Option<&'static str>` 在打开/克隆/刷新/变更操作/设置检测期间阻止其它命令（`enabled()` 统一判定）并显示在状态栏/按钮文案；只要 `busy` 非空（任何写操作或刷新在途）就拒绝关闭窗口，避免在 Git 子进程运行中退出造成 `index.lock` 或半完成状态。
- 安全提交：合并/变基对话框只有在用户显式选择目标后才允许提交（不会预填任意第一个分支）；Hard 重置始终弹出二次确认；未跟踪文件永久删除始终确认；「全部暂存」按分段只暂存该段路径；关闭窗口与 `AppModel::busy` 全量联动。
- 配置保存防抖：`changed(cx)` 记录 `save_request` 票据并在 410 ms 后仅当票据仍匹配时写盘；窗口关闭/退出时同步保存并记录窗口 bounds。

### 3.3 主要数据流

- **启动**：`AppModel::new(args)` 读取配置（`--demo` 自动隔离 `--data-dir`）→ `AppView::new` → `startup` 后台 `detect` 查找 Git、读取版本并对新 `Git` 句柄调用 `apply_ssh(config.ssh)`（失败记录到 `ssh_error` 但不阻塞启动）→ `--demo` 调用 `Open::Demo`，否则依次尝试 `--repo` / 上次仓库 / 首个书签 → 后台 `open_repo`（校验、初始化/克隆/生成演示、加书签、`snapshot`）→ `accept`。
- **open 成功**：`accept(snapshot)` 递增 `generation`、保留有效选择、重建工作区文件选择并异步加载其 diff、重建过滤列表并触发当前提交详情；`--demo-view` 在 `accept` 后打开对应对话框（`Confirm` 特殊处理为选中第一个未暂存文件并弹出丢弃确认）。
- **刷新**：`refresh(head)` 后台 `snapshot`；若存在 revision 过滤且 ref 仍存在，则用 `history_for` 重新加载过滤历史，否则清除过滤；`accept` 替换状态。提交成功时 `head=true` 选中新 HEAD。
- **选中提交**：`select_commit` 设置票据 → 命中缓存直接 `show_detail`，否则后台 `commit_detail` → 选择文件（保留原文件名）→ `load_diff` 后台计算 diff → `DiffData::new` 预处理行模型。
- **文件状态**：`changes.rs` 渲染编辑器与四段列表；行点击/右键加载工作区 diff；按钮/右键菜单通过 `Operation` 枚举执行暂存、取消暂存、丢弃（确认框）、删除未跟踪或标记冲突已解决；`continue` 对合并状态切到文件状态并提示提交，对变基/拣选调用 `--continue`。
- **命令分发**：`Command` 枚举统一描述工具栏、菜单、右键、快捷键和按钮动作；`AppView::enabled(cmd)` 集中计算可用性；`dispatch` 执行导航、剪贴板、偏好切换、外部程序或 `show(dialog)`/`perform(operation)`。
- **对话框**：`forms.rs::show(kind)` 根据当前上下文初始化 `Form`（目标分支候选、默认远程、当前分支、重置目标提交、外观草稿 `prefs`、SSH 草稿 `ssh` 等）与 9 个输入槽；打开设置时同步调用 `detect_local_ssh`，若配置中对应 SSH 路径为空则把检测到的 `ssh.exe`、`~/.ssh` 默认私钥、`~/.ssh/config`、`plink.exe`、`.ppk` 预填进 4–8 号输入框并存入 `form.local_ssh`，在 SSH 页「私钥文件」下方显示本机密钥芯片（点击切换并写入输入框），从而回显本机真实 SSH 环境。`validated_submit` 做纯校验并构造 `Operation`/调用 `open`；`test_git(true)` 在后台检测 Git、运行 `SshConfig::test` 并准备带 `GIT_SSH_COMMAND` 的 Git 句柄，成功时一次性应用设置草稿（含 `AppConfig.ssh`）、清空 `ssh_error` 并刷新；SSH 校验失败时切到 SSH 页显示错误且不保存。`test_ssh` 后台依次运行 `ssh.test`（版本）与 `ssh.test_auth(host)`（真实认证），`host` 由 `ssh_test_host()` 从当前仓库远程 URL 提取（无 SSH 远程时默认 `github.com`），成功显示「SSH 认证成功 · <host 认证输出> · <版本>」，失败以错误条显示「SSH 认证失败，<真实错误>」；`ssh_draft` 从 4–8 号输入框读取路径。`dialogs.rs` 只负责布局与命中区域，统一“遮罩 + 面板 + 页脚”结构，忙碌时覆盖遮挡层禁止关闭；设置页导航为常规/外观/Git/SSH/关于，内容区可滚动。

### 3.4 渲染要点

- 主窗口为 `col`：自绘标题/菜单栏（32，左侧 RuTree 小标 + 3 项菜单「文件 / 视图 / 帮助」，右侧最小化/最大化或还原/关闭按钮）→ 工具栏（60）→ 主体（`flex_1`）→ 状态栏（24）；主体内左侧栏（`sidebar_width`）+ 4px 分隔条 + 主区（标签栏 34 + 页面）。分隔条用 `MouseMove/MouseUp` 更新 `UiPrefs` 并夹紧范围。
- 菜单栏遵循「下方已有的功能不重复」：`TITLES = ["文件", "视图", "帮助"]`；文件菜单只保留添加/克隆/新建仓库与退出；视图菜单只保留显示侧边栏（唯一隐藏入口）、显示提交图（唯一快捷开关）、三种主题与重置布局；帮助菜单保留关于与快捷键一览。刷新、设置、拉取/推送/获取、分支/合并/变基、标签、远程、储藏、终端、资源管理器由工具栏提供；变基/重命名/删除分支、删除标签、添加/编辑/移除远程、应用/弹出/删除储藏由对应标签页工具条提供；重置、复制提交哈希、复制文件路径、拣选由历史详情/右键菜单提供；继续/中止合并、变基、拣选由标签栏状态按钮提供；Diff 自动换行由 Diff 工具条提供；最小化/关闭由标题栏原生按钮提供；标签页切换由标签栏本身提供。因此仓库/分支/标签/远程/工具/窗口/编辑菜单不再出现在顶栏。
- 标签栏可折叠：右端「«/»」按钮切换 `AppView.tabs_collapsed`，收起时只显示当前标签名 + 计数徽标 + 「▾」，点击打开 `Menu::TabList` 菜单（列出全部 7 个标签、当前项打勾）；展开时根据主区可用宽度估算各标签宽度，`visible_tabs(widths, budget, active_idx)` 计算可见标签，放不下的收入「更多 ▾」菜单并始终保留当前标签可见；合并/变基等状态按钮固定在右侧与折叠按钮同排。
- 窗口边框由 GPUI 在 Windows 上以无边框方式实现：主窗口的 `TitlebarOptions.appears_transparent = true` 隐藏系统原生标题栏（否则 Windows 会在自绘标题栏上方再画一层带关闭按钮的标题栏），因此整个窗口只有一层 32px 标题/菜单栏；`title` 仍保留为 `RuTree` 以便任务栏/Alt-Tab 标题与 WM_CLOSE 行为。标题栏空白区与品牌区使用 `window_control_area(Drag)`（OS 拖动与双击最大化/还原），三个窗口按钮分别使用 `WindowControlArea::Min/Max/Close` 命中区域，由 Windows 原生处理最小化、最大化/还原与关闭（关闭仍经过 `on_window_should_close` 的 busy 保护与配置保存）。窗口 bounds 变化时同时 `cx.notify()` 以刷新最大化/还原图标。安装器 `rt-setup` 保持原生标题栏（`appears_transparent = false`），与主程序互不影响。
- 顶部标题栏不再放置提交搜索框与齿轮设置按钮（设置通过工具栏最右侧齿轮按钮或 Ctrl+, 进入）；工具栏左侧不再放大号 logo、仓库名/分支信息块或分隔线，「提交」按钮直接位于工具栏最左端（当前仓库与分支显示在标题栏下方工作区、侧栏与状态栏中）；书签侧栏头部移除添加/克隆/新建/刷新/收起按钮，空书签状态只保留「还没有仓库书签」提示与一行文字指引（操作入口保留在「文件」菜单与欢迎页）。
- 提交历史使用 `uniform_list` 虚拟化，行高 27；`rows: Vec<usize>` 为过滤后的原始索引，行元素 `.w_full()` 确保各列与表头对齐。提交详情区左侧信息与文件列表、右侧 Diff 分栏宽度由 `details_width` 控制。
- Diff 非换行模式使用 `uniform_list` 横向不受限 + `with_width_from_item(最宽行索引)`；换行模式使用可变高度 `list` 与预处理后的 `ListState`，支持行内折行。文件状态/历史共用 `diff_view.rs::diff()`。
- 所有列表选中态由 `AppModel` 的 id/key 驱动，刷新后 `Selection::retain`、`choose_file` 与 `accept` 共同保持或清理选择。
- **文件状态（提交）页**（`changes.rs`）按 SourceTree 布局重排：顶部 32px 工具条含排序/过滤按钮（`work_sort` 在状态/名称/路径间切换，`work_desc` 控制倒序，纯函数 `pending_files` / `staged_files` 负责过滤与排序并配有单元测试）与右侧搜索框（`Field::WorkSearch`）。主区左右各 `flex_1` 等宽：左侧上下等分为已暂存与未暂存两段（未暂存段合并冲突、已修改与未跟踪文件，按状态着色徽标显示），段头按钮批量操作，行尾 `+`/`−` 单文件暂存/取消暂存，右键沿用 `Menu::Work` 丢弃/删除/复制；右侧直接复用 `diff()`，无选中文件时显示「选择文件以查看差异」。底部 142px 通栏提交面板显示 Git 身份、「填入最近一次提交说明」按钮、「提交选项... ▾」浮层（提交前暂存全部更改 / 修改最后一次提交 / 清空提交说明，Esc 或点击外部关闭）、共享边框的无边框提交说明/详细描述输入框、「立即推送变更到 <remote>/<branch>」与「修改最后一次提交」复选框及「提交」按钮。「立即推送」在提交成功回调中串联 `Operation::PushAfterCommit`（成功后 `refresh(true)` 选中新 HEAD；推送失败时保留已生成提交并刷新选中新 HEAD）。提交按钮仅在存在已暂存文件、amend 或「提交前暂存全部更改」时可用。

## 4. 资源与构建

- `.cargo/config.toml` 将 `GPUI_SHADERS_DIR` 指向 `third_party/gpui-shaders`（来自 GPUI 0.3 的预编译 HLSL 字节码，Apache-2.0）；Windows 下由 GPUI 的 Direct3D 11 渲染器加载。macOS 下 GPUI 使用 Metal 渲染器，`gpui_platform_apple` 的构建脚本在 macOS 宿主上通过 `xcrun -sdk macosx metal` 编译 `.metal` 着色器；`rt-app` 启用 `gpui_platform` 的 `font-kit` 特性（`zed-font-kit` + CoreText），否则 macOS 平台不渲染文字。
- `crates/rt-app/build.rs` 仅在 Windows 使用 `winresource` 嵌入 `assets/images/logo.ico` 与版本资源（不添加第二个 manifest，GPUI 平台层已内嵌 DPI/权限 manifest），macOS 无 Windows 资源步骤。
- 依赖：`gpui 0.3.0`、`gpui_platform 0.3.0`（`font-kit` 特性）、`rfd 0.17`、`image 0.25`（png/jpeg）、`serde`/`serde_json`、`unicode-segmentation`、`dirs 6`；开发依赖 `tempfile 3`；Windows 构建依赖 `winresource 0.1`。没有网络运行时依赖（除用户主动 clone/fetch/push 的远程仓库）。
- **跨平台适配**：`theme.rs` 在 macOS 使用 `PingFang SC` / `Menlo` 字体，并通过 `/usr/bin/defaults read -g AppleInterfaceStyle`（400ms 缓存）实现「跟随系统」主题；`main.rs` 字体查找增加 macOS bundle 的 `Contents/MacOS/../Resources/assets/fonts`，`TitlebarOptions` 设置 macOS 红绿灯位置；`menus.rs` 在 macOS 预留左侧 76px 给原生窗口按钮、隐藏自绘 Windows 最小化/最大化/关闭按钮，标题栏品牌区与空白区通过 `Window::start_window_move()` 拖动（Windows 保持 `WindowControlArea` 原生命中）；`commands.rs` 在 macOS 用 `open -a Terminal <path>` 打开终端，`open <path>` 打开 Finder。
- **Windows 安装器路径自动检测**（`rt-setup`）：`options::choose_install_dir(explicit, detected)` 实现优先级「显式 `--dir` → 自动检测已有安装 → `%LOCALAPPDATA%\Programs\RuTree`」；`integration::detected_install()` 依次读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree\InstallLocation` 与 `HKCU\Software\RuTree\InstallDir`，经 `options::normalize` 规范化后仅当目录存在且包含 `RuTree.exe` 或 `install.json` 才采信；`engine::directory` 对非卸载且未指定 `--dir` 的安装（GUI 向导与 `--silent` 均适用）返回检测结果，卸载逻辑保持「当前 exe 所在目录 → 注册表 → 默认目录」。GUI 向导在 `WizardApp::new` 记录检测结果，仅当输入目录仍等于检测目录时显示蓝色提示「检测到已安装的 RuTree，将覆盖更新到此目录（书签、配置和用户数据保留）」，用户改选其他目录后提示自动消失。
- **字体**：`assets/fonts/JetBrainsMono.ttf` 在启动时通过 `cx.text_system().add_fonts` 注册；Windows UI 字体使用系统 `Microsoft YaHei UI`、等宽回退 `Consolas`；macOS UI 字体使用 `PingFang SC`、等宽回退 `Menlo`。
- **多架构打包与发布**：`scripts/build_release.ps1` / `build_installer.ps1` 支持 `-Triple`（MSVC x86_64/i686/aarch64）与 `-OutputName`，在对应目标目录构建同架构客户端与 `rt-setup` 安装器；`scripts/build_macos.sh` 生成 `RuTree.app`（`Contents/MacOS/RuTree`、`Contents/Resources/assets/{fonts,images}`、`RuTree.icns`、`Info.plist`，`LSMinimumSystemVersion=12.0`）、ad-hoc `codesign` 签名并 `hdiutil` 打包 DMG（含 `Applications` 链接）。`.github/workflows/release.yml` 在 `v*` 标签推送时并行运行：`windows-latest`（x64 + x86）、`windows-11-arm`（arm64 原生）、`macos-15-intel`（x64 原生 + arm64 交叉编译），上传产物后由 Ubuntu 发布任务下载全部安装器、生成 `SHA256SUMS.txt` 与中文 Release Notes，并用 `gh release create/upload` 发布 GitHub Release。macOS 32 位 x86 无对应现代 Apple/Rust 目标，Intel 平台使用 x86_64 构建。

## 5. 测试策略

- **rt-core**：37 个测试（4 个 diff 解析单元测试 + 10 个 SSH 单元测试 + `tests/core.rs` 6 个 + `tests/extended.rs` 17 个）均在 `tempfile::tempdir()` 中运行真实 `git`：覆盖空仓库、根/合并/重命名/中文路径/二进制/冲突 diff、暂存与取消暂存、提交/amend、丢弃/未跟踪删除、合并冲突与中止、变基/拣选（含 `--continue`/`--abort`）、fetch/pull/push（本地 bare 远程、非快进拒绝、拉取冲突）、标签/储藏/远程（含不同 push URL 同步）、clone/init、配置损坏恢复与缺字段兼容、书签去重、demo 契约、参数注入拒绝、字面量 pathspec（`[id]`/`[ab]` 文件名）、单文件取消暂存重命名、搜索图复用、新仓库身份配置，以及 SSH 命令构造/转义/`~` 展开/错误、本机密钥扫描、SSH URL 主机解析、认证输出判定（含 GitHub 退出码 1）、认证探针参数、`system` 主题与旧配置兼容；不访问网络、不依赖全局 git 配置。
- **rt-app**：39 个纯逻辑单元测试（不创建窗口）覆盖 CLI、页面枚举、菜单栏合并为文件/视图/帮助、名称校验、路径/URL 克隆建议、过滤索引、提交图几何与 `parent_lanes`、文件状态分组/搜索/排序、标签栏溢出折叠、历史默认分支、「跟随系统」解析与预览、Diff 预处理、配置往返、输入法 UTF-8 边界等。
- **真实窗口**：`crates/rt-app/tools/check-window.ps1` 在隔离 `TEMP`/`APPDATA`/Git 配置下启动 `rutree.exe --demo --demo-view PAGE`，通过 `PrintWindow` 抓取客户端像素并核对非空、窗口标题、进程响应、退出码与 stderr；支持 `click/right/drag/key/text/frame/wait` 步骤用于真实鼠标键盘交互验证与截图生成。

## 6. 安装器与卸载器（rt-setup）

- **构成**：`crates/rt-setup` 是独立的 Windows GPUI 0.3 二进制（`#![windows_subsystem = "windows"]`，仅 `cfg(windows)` 构建，支持 MSVC x64/x86/arm64 目标），安装成功时把自身复制为 `<安装目录>\uninstall.exe`，同一可执行文件根据文件名/`--uninstall` 进入卸载模式；`crates/rt-ui-kit` 提供共用的文本输入与 RuTree 调色板。macOS 不构建 `rt-setup`，而是由 `scripts/build_macos.sh` 生成 `.app` 并打包为 DMG。
- **负载**：`scripts/build_installer.ps1` 先构建 release 版 `rt-app`，将 `RuTree.exe`、`README.md`、`docs/`、`assets/`、`licenses/` 暂存到 `dist/payload/`，设置 `RT_SETUP_PAYLOAD_DIR` 后构建 `rt-setup`。`crates/rt-setup/build.rs` 复用 `src/payload.rs` 的编码器，把每个文件独立 Deflate（无收益则原样存储）并写入 `OUT_DIR/payload.bin`，主程序用 `include_bytes!` 嵌入；同时为每个负载文件输出 `cargo:rerun-if-changed`，确保替换客户端后负载一定重新打包。
- **负载安全**：文件头魔数 `RUTREEPAY1`；编码与解码端都校验路径（禁止 `..`、绝对路径、盘符、保留设备名、重复大小写、文件/目录重名、`install.json`/`uninstall.exe` 作为负载名）、解压长度与条目上限（100000 项 / 1 GB）；写入前逐级拒绝重解析点（junction/symlink），使用同目录临时文件 + 重试式原子替换。
- **安装流程（`engine.rs`）**：校验安装目录（拒绝系统/用户根目录、Java 客户端目录与重解析点；`normalize()` 支持 `%VAR%` 展开并规范化盘符与分隔符）→ 解压负载 → 写入 `uninstall.exe` 与 `install.json`（产品、版本、时间、文件清单）→ 写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree`（11 个值：DisplayName/Version/Publisher/DisplayIcon/InstallLocation/UninstallString/QuietUninstallString/InstallDate/EstimatedSize/NoModify/NoRepair）与 `HKCU\Software\RuTree\InstallDir` → 通过内嵌 PowerShell 脚本创建桌面/开始菜单快捷方式（路径经环境变量传入，不拼接脚本代码）。
- **卸载流程**：优先使用当前 `uninstall.exe` 所在目录；校验 `install.json` 与内嵌负载清单完全一致（篡改清单即拒绝删除，防止任意路径删除）；先删除主程序以确认未在运行，再删除清单内文件、清理空子目录；默认保留 `%APPDATA%\RuTree` 与用户自行添加的文件，`--purge-data`（或 GUI 勾选）才清理数据目录（支持 `RUTREE_DATA_DIR` 覆盖，并拒绝与程序/项目目录冲突或结构不明的目录）；移除快捷方式、注册表项与 `install.json`；若卸载器自身正在运行则启动延迟清理 PowerShell（等待 PID 退出后删除 `uninstall.exe` 与空目录）。
- **界面（`gui.rs`）**：610×440 逻辑像素固定大小向导（原生标题栏），步骤为选项 → 进度 → 完成/失败；支持路径输入/文件夹选择（`rfd` 异步对话框）、Tab 焦点循环、Enter 提交、Esc 取消，安装/卸载在工作线程执行并通过 `mpsc` 通道合并进度更新（33ms 节流），完成后可勾选运行 RuTree（只消费一次）；错误与警告内联显示。重新运行时若 `integration::detected_install()` 检测到仍有效的已有安装，向导预填该目录并在路径下方显示覆盖更新提示。
- **命令行**：`--silent`、`--dir`、`--no-desktop`、`--no-start-menu`、`--run/--no-run`、`--uninstall`、`--purge-data`、`--help`、`--version`；GUI 子系统通过 `AttachConsole` 在重定向/终端场景输出文本。
- **资源与测试**：`scripts/windows_resource.rs` 为安装器嵌入与客户端相同的 `assets/images/logo.ico`、ProductName `RuTree`、FileDescription `RuTree 安装程序`、版本 `0.1.0`。`rt-setup` 含 20 个单元测试（参数/路径/负载/清单/注册表/快捷方式脚本注入/向导关闭逻辑），并由 `scripts/test_installer.ps1` 在隔离临时目录执行真实静默安装/启动/卸载/重装/篡改清单/清理测试。
