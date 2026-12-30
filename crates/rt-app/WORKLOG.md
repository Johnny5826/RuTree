# RuTree 界面开发记录

## 范围与环境

仅写入 crates/rt-app 与 assets。已读 docs/PRODUCT_SPEC.md、docs/CORE_API.md，参考本机 RuShell 的 GPUI 0.3 窗口与输入。项目根未发现 .git 元数据，不执行任何 Git 写操作。使用用户指定 PATH 与 CARGO_TARGET_DIR，实际编译指定 --target-dir crates/rt-app/target，CARGO_HOME、TEMP、TMP、截图及演示配置也放在该目录中。Cargo 采用 --frozen，避免改动工作区锁文件。

## 进度

- 2026-12-29　核对产品规格、公共接口和目录权限，准备独立的离线编译缓存。rt-core 由另一成员提供。
- 已完成 main.rs/cli.rs（窗口、字体、参数和演示隔离）、theme.rs/icons.rs（双主题与自制 SVG）、input.rs（RuShell 单行输入与 IME，保留 Apache 许可）、app.rs/model.rs（稳定输入实体、状态、键盘和持久化）、repository.rs/ops.rs（后台请求、过期丢弃、Git 操作与冲突流程）。
- 首轮 cargo build --frozen -p rt-app --target-dir crates/rt-app/target -j 5 在并行开发中的 rt-core 报 E0369、E0433、E0505，共 6 个错误，未改动其他模块。先分开预编译 GPUI，再重试。
- GPUI 和 rfd 独立预编译成功。第二轮 cargo check 的 rt-core 已通过，rt-app 尚缺 forms/dialogs/lists（17 条关联错误）。本机 GPUI 的 open_window 返回 Task，已按实际签名等待异步结果。
- layout.rs/menus.rs/sidebar.rs/widgets.rs/commands.rs 负责主窗口、拖动、快捷操作、下拉及右键菜单。history.rs 绘制图轨、虚拟化提交表和详情，diff_view.rs 使用 uniform_list 与可变行高 list，changes.rs 按冲突/暂存/未暂存/未跟踪分组，lists.rs 负责四种管理列表。
- forms.rs 负责 18 类表单提交、字段切换和校验，dialogs.rs 负责模态布局、选项、目标列表、设置导航和快捷键表。首轮完整 cargo check -p rt-app --frozen --target-dir crates/rt-app/target 于 15:00 UTC 成功。工作区根清单有 authors 未使用的 Cargo 提示。

## 队长接管后的最终收尾（2026-12-29）

- 开发成员完成全部界面模块与首轮真实窗口验证后因上游 503 中断；队长接管后完成核心联调、真实交互验证、文档与发布构建。
- 修复历史表格行宽：`uniform_list` 行增加 `.w_full()`，描述列 `flex_1` 正确撑满，作者/日期/哈希列与表头对齐，选中高亮铺满整行。
- 适配 `GraphRow.parent_lanes`：`history.rs::segments` 为贯穿列上的父提交轨道补充从圆点到父轨道的水平连线，修复非当前轨道合并提交缺少连线的问题。
- 工具栏/标签切换到「文件状态」时自动聚焦提交说明输入框（`commands.rs::switch`）。
- 新增 `build.rs`（winresource）嵌入 `assets/images/logo.ico` 与版本资源：ProductName RuTree、FileDescription「RuTree Git 客户端」、CompanyName OPC、版本 0.1.0；`scripts/make_icon.ps1` 原创绘制 logo.png/logo.ico（不读取 SourceTree 素材）。
- 最终验证（`CARGO_TARGET_DIR=crates/rt-app/target`，Rust 1.101 GNU，Git 2.53）：
  - `cargo test --workspace --offline`：rt-app 32 通过 + rt-core 22 通过（4 单元 + 6 core + 12 extended），共 54 通过、0 失败（审查后补充 5 个核心回归测试，最终为 rt-core 27 + rt-app 32 = 59 通过，见下）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：通过。
  - `cargo fmt --all -- --check`：通过。
  - `cargo build -p rt-app --release --offline`：通过，`crates/rt-app/target/release/rutree.exe` 26.2 MB（已嵌入图标/版本资源）。
  - CLI：`--version` 输出 `RuTree 0.1.0`；`--help` 列出参数与 23 个演示页面；未知参数/页面退出码 2 并输出中文错误。
- 真实窗口（`tools/check-window.ps1`，125% DPI，隔离数据目录，无 APPDATA 写入、stderr 为空、退出码 0）覆盖：history、file-status、branches、tags、remotes、stashes、search、settings、about、shortcuts、add-repo、clone、new-repo、create-branch、merge、rebase、stash、tag、push、pull、fetch、reset、confirm-discard、welcome 共 24 个页面/对话框；深色主题切换并保存后重绘正常。
- 真实鼠标/键盘交互验证（均在 `--demo` 隔离仓库，结束后用 git 校验）：
  - 文件状态页输入提交说明并点击「提交」→ 生成提交 `Test commit from UI` / `Second UI commit`，staged 文件进入提交，剩余 README/main 修改与 scratch.txt 未跟踪，自动回到历史并选中新 HEAD，toast 显示短哈希。
  - 历史行单/双击选择：点击第 4 行切换提交详情与多 hunk diff；标签页切换保持状态；文件菜单展开并点击「设置…」打开设置对话框，Esc 关闭。
  - 新建分支对话框：取消勾选「创建后立即检出」后鼠标提交 → 仓库新增 `ui-click-test` 且 HEAD 留在 main；勾选时回车提交 → 新增并检出 `feature/ui-test2`，侧栏当前分支、历史 HEAD 徽标同步更新。
  - 储藏对话框输入说明并包含未跟踪文件提交 → `git stash list` 出现 `On main: ui stash test`，工作区变干净，文件状态徽标归零、toast「已储藏更改」。
  - 新建标签对话框创建附注标签 → `v0.3.0-ui` 为 tag 对象且说明为 `UI release tag`。
  - 推送对话框提交 → 本地 main 与 bare `origin/main` 同步，历史顶部 `origin/main` 徽标移动，状态栏变为 ↑0 ↓0，toast 显示推送汇总。
- 已知限制：提交说明与描述为单行输入（GPUI 单行 `TextInput`），不支持多行编辑；Diff 无语法高亮（仅增删/行号/底色）；冲突无逐块采用我方/对方；终端以新 cmd 窗口打开；未实现多仓库标签页并行打开。

## 只读审查后的修复（2026-12-30）

只读审查成员返回 20 条意见，界面侧修复并复验：

- 关闭窗口保护：`AppView::new` 的关闭回调改为只要 `m.busy.is_some()` 就拒绝关闭（toast「操作进行中，请稍后关闭窗口」），不再仅限打开表单的写操作；提交/暂存/检出/储藏/合并等无表单操作进行中同样受保护。
- 合并/变基安全性：`forms.rs::show` 仅在 `selected.branch` 是有效候选时预填目标，不再默认选第一个分支；`commands.rs::enabled` 在 Merge/Rebase 目标为空时禁用 Submit，回车不会误合并/误变基（截图确认按钮置灰且无默认单选项）。
- Hard 重置：`validated_submit` 对 `ResetMode::Hard` 转为 `confirm("确认硬重置？", …)` 二次确认危险对话框，即使按 Enter 提交也先确认；已用真实窗口点击 Hard + Enter 验证弹出确认框。
- 未跟踪文件删除始终确认（不可撤销），`confirm_discard` 设置只控制已跟踪文件丢弃；设置页文案更新为「丢弃已跟踪更改前确认（未跟踪文件删除始终确认）」。
- 文件状态「全部暂存」按段执行：新增 `Operation::StageMany`，未暂存段只暂存 `status.unstaged`，未跟踪段只暂存 `status.untracked`，不再互相连带。
- 设置页默认身份：新建仓库时通过 `Git::configure_identity` 写入本地 `user.name`/`user.email`；文案改为「新建仓库时写入该仓库的 user.name / user.email；现有仓库与全局 Git 配置保持不变」。
- 重新打开当前仓库时清除旧的 revision 过滤，避免 chip/侧栏高亮与默认历史不一致。
- `test_git` 回调先清理 `busy` 再判断表单类型，避免极端路径卡在「正在测试 Git…」。
- Clone 对话框拒绝把默认克隆目录本身作为目标目录（防止 `clone_name("C:\\")` 为空时直接克隆进配置目录）。
- 重新构建 debug 与 release、重新生成 `dist\\RuTree\\`；重新截图确认 Merge 对话框无默认目标且提交按钮禁用、Hard 重置出现二次确认。
- 最终验证：`cargo test --workspace --offline --locked` 共 59 通过（rt-app 32 + rt-core 27）；`cargo clippy --workspace --all-targets --offline --locked -- -D warnings` 通过；`cargo fmt --all -- --check` 通过；发布版 `dist\\RuTree\\RuTree.exe` 重新启动截图验证通过（exit=0、无 panic、stderr 为空）。

## 最终复核（界面开发）

- 在 RuTree 根目录执行，`CARGO_TARGET_DIR=crates/rt-app/target`。`cargo test -p rt-app --offline --locked` 通过 32 项，失败 0 项，忽略 0 项。`cargo clippy -p rt-app --all-targets --offline --locked -- -D warnings`、`cargo fmt -p rt-app -- --check` 和 `cargo build -p rt-app --offline` 均通过。
- 用 `./crates/rt-app/tools/check-window.ps1` 检查调试版隔离窗口，以下截图路径相对 `crates/rt-app/target`。各次窗口均响应正常，截图 1800×1013（125%），`print=True`、`exit=0`、`panic=False`、`stderr-bytes=0`。
  - `-Page history` 见 `smoke-history-0e0568ab/history.png`，提交图、HEAD、提交详情与 Diff 正常显示。
  - `-Page merge -Steps @('click:904,600','frame:empty-click','key:13','frame:empty-enter','click:510,314','frame:selected')` 见 `smoke-merge-9e276bdf/merge.png` 及同目录交互截图。初始 7 项均未选中，合并按钮禁用，点击或按 Enter 后对话框不变。选中 `develop` 后按钮启用。
  - `-Page reset -Steps @('click:502,465','wait:1300','frame:hard-selected','key:13','wait:1600','frame:hard-confirm','key:27','wait:1500','frame:after-escape')` 加入重绘等待后复验，见 `smoke-reset-76529621/hard-confirm.png`。选择 Hard 并按 Enter 弹出「确认硬重置？」，按 Esc 取消。只读核对三个演示仓库，均仍在 `main` 的 `be54fd7`，5 项工作区更改均保留。
- 未发现回归，未修改源码。

## 用户界面反馈调整（2026-12-30 晚）

按用户四条界面精简要求修改并验证：

1. 顶部菜单栏与窗口控制按钮合并为一行（32px 自绘标题栏）：左侧 RuTree 小标 + 10 项菜单，中间空白为 `WindowControlArea::Drag` 拖动区（支持双击最大化/还原），右侧为最小化/最大化或还原/关闭三个 46px 按钮（`WindowControlArea::Min/Max/Close`）。窗口 bounds 变化回调增加 `cx.notify()` 以刷新最大化/还原图标。实测真实 OS 鼠标输入（窗口置顶后 SetCursorPos + mouse_event）：点击最大化 → IsZoomed=true 且客户区 1920×991；再次点击 → 还原为 1800×1013；点击最小化 → IsIconic=true；点击关闭 → 进程退出码 0、stderr 为空；悬停关闭按钮显示红底白 X。
2. 移除工具栏左侧 34px 大 logo：工具栏直接从当前仓库名与分支开始（无仓库时显示 RuTree 文本），提交/拉取/推送等按钮组不再带大标志。
3. 移除标题栏右侧的快捷提交搜索框与齿轮设置按钮：设置通过「文件/工具」菜单或工具栏最右的设置按钮进入，搜索使用搜索标签页/Ctrl+F。
4. 书签侧栏精简：移除头部添加/克隆/新建/刷新/收起五个图标按钮以及空书签状态的三个文字按钮；空书签时仅保留「还没有仓库书签」提示与一行「通过『文件』菜单添加、克隆或新建仓库」文字（由 `welcome-empty.png` 截图验证）。书签筛选框、书签列表、分支/远程/标签树保留；添加/克隆/新建入口仍可在「文件」菜单与欢迎页使用。
- 同步更新 `docs/screenshots/` 全部 15 张截图并新增 `welcome-empty.png`；更新 README、ARCHITECTURE、rt-app 图标（新增 Minimize/Maximize/Restore，移除未用的 Plus/Collapse）。
- 最终验证：`scripts/build_release.ps1` 完整流水线通过（fmt/clippy/test 59 通过/rt-app 32 通过）；重新生成 `dist\\RuTree\\RuTree.exe`（26.2 MB，SHA256 9D33D9BCF9B50A1F7A790D796F904A8F9ECA343492AF08D374279A2E02D7FBA4）；release exe 在空数据目录启动、截图并正常关闭（exit=0、stderr=0）。

## 标题栏去重与工具栏左侧文字清理（2026-12-30 晚二）

用户反馈真实窗口中出现了两层关闭/最大化/最小化栏，且无仓库时工具栏左侧仍显示大号 RuTree 文字：

- 根因：`main.rs` 的 `TitlebarOptions` 中 `appears_transparent` 默认为 `false`，GPUI Windows 后端因此保留系统原生标题栏（WS_CAPTION）并额外绘制自绘标题/菜单栏；此前的 PrintWindow 客户区截图只捕获客户区，未暴露原生标题栏。
- 修复：主窗口 `TitlebarOptions { title: Some("RuTree"), appears_transparent: true, .. }` 隐藏原生标题栏，仅保留单层 32px 自绘标题/菜单栏（保留 title 供任务栏/Alt-Tab 与 WM_CLOSE 使用）。实测窗口 `GetWindowRect` 1818×1022（客户区 1800×1013，仅 9px 不可见缩放边框，无原生标题栏高度）；真实 OS 鼠标与 WM_NCHITTEST 验证：空白标题区域返回 HTCAPTION(2) 可拖动，最大化按钮命中 HTMAXBUTTON(9)，真实点击最大化 → 1920×1020、还原 → 1800×1013、最小化 → IsIconic=true、关闭 → 进程退出码 0、stderr 为空。
- 工具栏：移除无仓库时左侧的大号 `RuTree` 文字及其后的分隔线，无仓库时工具栏直接从提交/拉取等按钮开始；有仓库时仍从仓库名与分支开始。
- 安装器 `rt-setup` 保持原生标题栏不变（不受主窗口设置影响）。
- 重新构建 debug/release 与安装器，重拍全部界面截图；`cargo test --workspace` 84 通过、clippy/fmt 通过。

## 文件状态（提交）页按 SourceTree 截图重排（2026-12-30 晚三）

按用户提供的 SourceTree 文件状态截图重构 `changes.rs` 布局与交互：

- 顶部 32px 工具条：左侧「待定的文件，已依照文件状态排序 ▾」按钮（点击在状态/名称/路径排序间循环，倒序时文案含「倒序」）、倒序切换按钮「⇅」，右侧带放大镜的搜索框（新增 `Field::WorkSearch`、无边框 TextInput 嵌入共享边框）。
- 主区左右各 `flex_1` 等宽：左侧上下等分「已暂存文件 (N 文件)」与「未暂存文件 (N 文件)」（未暂存包含冲突/已修改/未跟踪，徽标分别为红色 !、橙色 ✓、紫色 ? 等；数量随搜索过滤更新）；段头按钮「取消所有暂存 / 取消选定暂存」「暂存所有 / 暂存所选」根据选中态启用，行尾 `−`/`+` 直接取消暂存/暂存（冲突文件 + 即标记已解决），右键菜单继续提供丢弃/删除未跟踪/复制路径；右侧直接复用 Diff 查看器，无选中文件时显示「选择文件以查看差异」。
- 底部 142px 通栏提交面板：Git 身份 `姓名 <邮箱>`、填入最近一次提交说明按钮（History 图标，复用 HEAD 的 summary/body）、「提交选项... ▾」浮层（提交前暂存全部更改 / 修改最后一次提交 / 清空提交说明，Esc 或点击外部关闭）、共享边框的 70px 提交说明框（Title 30px + Body 38px，两个无边框 TextInput）、「立即推送变更到 <remote>/<branch>」（无远程/游离 HEAD/空仓库时禁用）、「修改最后一次提交」复选框与右下「提交」按钮。
- 新功能与状态：`AppView` 增加 `work_sort`/`work_desc`/`work_options_open`，`AppModel` 增加 `push_after_commit`；`Operation::PushAfterCommit` 在提交成功后自动推送到默认远程当前分支并 `refresh(true)` 选中新 HEAD，推送失败也会刷新选中新 HEAD；`enabled(Commit)` 要求存在已暂存文件、amend 或提交前暂存全部；移除不再使用的 `Icon::Trash/Back`、`Command::StageAll/UnstageAll` 与 `work_scroll`。
- 新增 4 个 `changes` 单元测试（分组顺序、按路径/旧路径搜索、三种排序与倒序、排序文案）。
- 真实窗口验证：真实鼠标点击提交说明框输入 `New layout commit`、勾选「立即推送变更到 origin/main」、点击提交 → 生成提交 d9d4423 并自动推送，`git` 校验本地与 bare origin/main 一致，界面回到历史且选中新 HEAD（HEAD -> main 与 origin/main 徽标、↑0 ↓0）；点击「取消选定暂存」将 staged_one 退回未跟踪、staged_two 保持已暂存；「提交选项...」浮层、搜索过滤 `main`（列表 1 文件/0 文件并更新计数）均实测正常。
- 文档与截图：更新 `docs/screenshots/file-status.png`、`confirm-discard.png`，README 功能表与测试数、ARCHITECTURE 文件状态页说明与输入框计数。

## 标签栏可折叠与历史分支选择器（2026-12-30 晚四）

- 标签栏折叠：`AppView.tabs_collapsed` + 右侧「«/»」按钮；收起时只显示当前标签名 + 文件状态计数徽标 + 「▾」，点击通过 `Menu::TabList` 菜单选择任意标签；展开时按主区可用宽度估算标签宽度，`visible_tabs(widths, budget, active_idx)` 计算能展示的标签并将多余标签收入「更多 ▾」菜单（始终保留当前标签）；「更多」与收起后的选择器均复用现有菜单浮层（勾选当前标签、Esc/点击外部关闭）。
- 历史分支选择器：移除「所有分支 / 当前分支」分段开关与旧 revision chip，改为顶部下拉按钮（分支图标 + 当前选择 + ▾）。默认显示并加载**当前分支**（`open_repo` 使用 `LogScope::Current`，`AppModel.history_all=false`、`revision=None`）；点击弹出「选择分支」面板：所有分支、本地分支（当前分支带「当前」标记与勾选）、远程分支；选择分支后分别以 `revision(None)` 加载当前分支或以 `revision(Some(full_ref))` 加载指定 ref；选择「所有分支」设置 `history_all=true` 加载 `LogScope::All`；侧栏点击分支/标签仍联动选择器；`UiPrefs::default().log_scope` 改为 `Current`，设置页标签改为「搜索默认范围」（搜索页仍保留自己的所有/当前分支开关）。
- 测试：新增 `tabs_overflow_keeps_active_tab_visible`、`history_defaults_to_current_branch_and_search_scope`，rt-app 38 个测试通过。
- 真实窗口验证：默认选择器显示 `main`；弹出面板选择 `feature/diff-viewer` 后历史仅显示该分支（不包含 main 独有的 Local work after release），切回 `所有分支` 显示所有引用，切回 `main` 恢复当前分支；点击「«」收起标签栏后仅显示「历史 ▾」，通过弹出菜单切换到「分支」页后折叠态保持并显示「分支 ▾」。

## 隐藏发布版命令行黑框（2026-12-30 晚五）

- 现象：双击/快捷方式启动安装后的 RuTree 时弹出黑色命令行窗口。
- 根因：`crates/rt-app/src/main.rs` 未声明 Windows 子系统，release 产物为 Console 子系统（PE Subsystem=3），Windows 会为 GUI 程序额外创建控制台窗口。
- 修复：`main.rs` 顶部加入 `#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]`，release 构建改为 GUI 子系统（PE Subsystem=2），debug 构建保持 Console 便于开发与测试；为保留终端 CLI 能力，`main()` 在存在命令行参数时先检查 `GetStdHandle(STD_OUTPUT_HANDLE)`，为空则调用 `AttachConsole(ATTACH_PARENT_PROCESS)`（kernel32 原始 FFI，无新依赖），使 `--version`/`--help`/错误信息在终端或重定向管道中仍可输出，而正常无参数启动不附加控制台。
- 验证：解析 PE 头确认 release `RuTree.exe` 与安装器 Subsystem=2（GUI），debug `rutree.exe` 为 3；release `--version` 输出 `RuTree 0.1.0`（退出码 0），`--help` 正常输出，未知参数输出到 stderr 且退出码 2；release 通过 check-window 正常打开历史页（exit=0、stderr 为空）。
- 重新构建并暂存 release 与安装包。

## 修复 GUI 版启动后持续闪现黑色命令行框（2026-12-30 晚六）

- 现象：修成 GUI 子系统后，打开应用持续弹出黑色命令行框（刷新/演示仓库构建/选中提交/Diff 时）。
- 根因：release 版 RuTree.exe 不再拥有控制台，而 `rt-core::process::Git::run_env` 通过 `std::process::Command` 启动的 `git.exe` 是控制台程序；未设置 `CREATE_NO_WINDOW` 时 Windows 会为每个 git 子进程新建控制台窗口（快照刷新会串行调用多个 git 命令）。
- 修复：`crates/rt-core/src/process.rs::run_env` 在 Windows 上统一设置 `creation_flags(0x08000000 /* CREATE_NO_WINDOW */)` 并将 stdin 重定向到 null；`rt-app` 的终端启动保持 CREATE_NEW_CONSOLE（仅用户点击「终端」时打开）、资源管理器为 GUI 程序、安装器 PowerShell 已使用 CREATE_NO_WINDOW。
- 验证：用 Win32 EnumWindows 在 release exe 启动并构建演示仓库/执行 git 命令期间持续采样新出现的可见顶层窗口，仅出现 `Zed::Window | RuTree`，`console-windows=0`；发布版仍为 GUI 子系统（Subsystem=2）；工作区 90 个测试、clippy、fmt 通过。

## 工具栏左侧仓库信息块移除（2026-12-30 晚七）

- 按用户截图反馈，移除工具栏最左侧的「仓库名 + 分支」信息块及其后的分隔线，「提交」按钮直接位于工具栏最左端（保留 12px 内边距）；当前仓库名与分支仍显示在侧栏书签、状态栏与窗口/历史上下文中。无仓库时的工具栏布局保持一致。
- 更新 ARCHITECTURE、README 与全部界面截图；release 重新构建并重拍 15 张文档截图。

## 跟随系统主题与 SSH 设置页（2026-12-30 晚八）

- 主题：`theme.rs` 增加 `Palette::resolve_dark_with(kind, system_dark)`、`resolve_dark`、`is_dark`，Windows 下通过 `advapi32!RegGetValueW` 只读查询 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`（0=深色，失败回退浅色）；`preview(System)` 按当前系统方向返回预览；`AppView::new` 启动 0.9s 轮询任务，仅在主题为跟随系统时检查变化并 `cx.notify()`；视图菜单与设置外观新增「跟随系统」第三张卡片。`tests.rs` 增加 System 解析/预览/忽略显式主题等断言。
- SSH 设置：设置对话框导航改为 常规 / 外观 / Git / SSH / 关于；SSH 页参考 SourceTree，支持 OpenSSH（默认）与 PuTTY/Plink；OpenSSH：可执行文件（自动检测/浏览）、私钥（`-i`）、配置文件（`-F`）、SSH Agent 复选、首次连接自动接受主机密钥复选；Plink：`plink.exe` 与 `.ppk`；「测试 SSH」后台调用 `SshConfig::test` 显示版本/路径或错误；提示 `GIT_SSH_COMMAND` 非交互模式。
- `model.rs`：`Form` 新增 `ssh: SshConfig` 草稿、`AppModel` 新增 `ssh_error`；`app.rs` 输入槽扩展为 9 个（`Form(0..=8)`，共 20 个 TextInput）；`forms.rs`：`ssh_draft`、`browse_file`、`test_ssh`；`form_fields` 按当前客户端过滤 SSH 字段；`test_git` 后台同时执行 `ssh.test`，保存时 SSH 无效则切到 SSH 页报错不关闭，成功后写入 `config.ssh` 并应用到新 `Git` 句柄；`repository.rs::startup` 对新句柄 `apply_ssh`，失败只记录 `ssh_error` 不阻塞启动。SSH 设置页内容区可滚动并避免标题在窄高度下压缩。
- 界面验证（真实鼠标 `SetCursorPos`/`mouse_event`，DPI-aware 物理坐标，隔离演示数据目录）：设置 → 外观显示浅色/深色/跟随系统三卡片；选择跟随系统并保存后 `config.json` 写入 `"theme": "system"` 且界面按系统浅色显示、其余设置正常保存；设置 → SSH 点击「测试 SSH」显示 `SSH 就绪 · OpenSSH_for_Windows_9.5p2, LibreSSL 3.8.2 — C:\Windows\System32\OpenSSH\ssh.exe`；切换到 PuTTY/Plink 后字段与说明正确切换。未修改用户系统主题设置，系统深色分支由 `resolve_dark_with(System, true)` 单元测试覆盖。
- 文档与截图：重拍 `docs/screenshots/settings.png`，新增 `settings-appearance.png`、`settings-ssh.png`；更新 README、ARCHITECTURE、PRODUCT_SPEC、CORE_API。
- 验证：`cargo test --workspace --offline --locked` 96 通过（rt-core 33、rt-app 38、rt-setup 20、rt-ui-kit 5），clippy `-D warnings`、fmt 通过；release 版 `dist\RuTree\RuTree.exe` 26.5 MB，SHA256 `4181875C1FC663D7DFA2930D68A274B02A6BB6E4D9848BF82E1AC154E9655883`。

## SSH 设置页回显本机密钥与真实认证测试（2026-12-30 晚九）

- 用户反馈本机已有 SSH 密钥但界面为空、测试 SSH 只显示成功无法确认。`Form` 新增 `local_ssh: LocalSshInfo`；`show(Settings)` 调用 `detect_local_ssh`，对配置中为空的 SSH 字段自动预填本机检测结果：4 号 OpenSSH 可执行文件、5 号 `~/.ssh` 默认私钥、6 号 `~/.ssh/config`、7 号 `plink.exe`、8 号 `.ppk`；已保存的显式路径优先不被覆盖。私钥输入框下方新增「本机检测到密钥」芯片行（最多 5 个，当前选中高亮，点击切换并写入输入框，多个时提示「点击切换」；无密钥时提示仍会尝试 Agent 与 config）。
- `test_ssh` 改为依次后台运行 `ssh.test`（版本）与 `ssh.test_auth(host)`（真实认证）：`ssh_test_host()` 从当前仓库远程 URL（优先默认远程）用 `ssh_host_from_url` 提取 SSH 主机，无 SSH 远程时用 `github.com`；界面提示明确显示「测试 SSH 会实际连接 git@github.com 验证认证」。成功显示绿色「SSH 认证成功 · github.com：Hi Johnny5826! You've successfully authenticated, but GitHub does not provide shell access. · OpenSSH_for_Windows_9.5p2, LibreSSL 3.8.2」；失败显示红色「SSH 认证失败，<真实错误>」；忙碌文案改为「正在验证 SSH 认证…」。
- 真实窗口验证（debug 构建，1800×1013 逻辑/物理 DPI-aware 截图，隔离数据目录）：打开 SSH 页即回显 `C:\Windows\System32\OpenSSH\ssh.exe`、`C:\Users\Admin\.ssh\id_ed25519` 与「本机检测到密钥 id_ed25519」芯片（本机无 `~/.ssh/config`，该字段保持空白可选）；点击「测试 SSH」真实连接 GitHub 后显示上述绿色认证成功信息；点击「保存」后 `config.json` 持久化 `openssh_path` 与 `private_key`。更新 `docs/screenshots/settings-ssh.png`。

## SSH 回显与真实认证收尾验证（2026-12-30 晚九）

- 全量测试：`cargo test --workspace --offline --locked` 100 通过（rt-core 37 = lib 14 + core 6 + extended 17；rt-app 38；rt-setup 20；rt-ui-kit 5），clippy `-D warnings`、fmt 通过（测试期间机器上有其他 RuShell 构建并发导致耗时较长，结果全部通过）。
- 最终 release 版（`dist\RuTree\RuTree.exe`，27,838,976 字节，SHA256 `6DA4FFDBCD6BA7773AD7927FF495392540D82262EA171960D87B5008ADC20CDD`）打开真实 RuTree 仓库后验证：设置 → SSH 自动回显 `C:\Windows\System32\OpenSSH\ssh.exe` 与 `C:\Users\Admin\.ssh\id_ed25519` + 密钥芯片；点击「测试 SSH」显示 `SSH 认证成功 · github.com：Hi Johnny5826! You've successfully authenticated, but GitHub does not provide shell access. · OpenSSH_for_Windows_9.5p2, LibreSSL 3.8.2`。
- 最新安装器（含更新后的客户端与文档截图）：`dist\RuTree-Setup-0.1.0.exe`，43,195,392 字节，SHA256 `AA6B3A460004E22BF7CC1B45E1557F2B48750D4589D9FB944C2E7E9C899E53C6`。

## 菜单栏精简合并（2026-12-30 晚十）

- 用户反馈菜单栏与下方区域功能重复，要求下方已有的功能不在菜单栏显示、能合并的尽量合并。
- `menus.rs`：`TITLES` 由 10 项缩减为 3 项「文件 / 视图 / 帮助」；文件菜单仅保留添加仓库/克隆仓库/新建仓库/退出（刷新、设置移至工具栏已有入口，不重复）；视图菜单仅保留显示侧边栏（唯一隐藏入口）、显示提交图（唯一快捷开关）、浅色/深色/跟随系统主题、重置布局（由原窗口菜单合并而来）；帮助菜单保留关于 RuTree 与快捷键一览。移除编辑、仓库、分支、标签、远程、工具、窗口 7 个菜单：复制哈希/复制路径、重置/拣选、分支/标签/远程/储藏操作、终端/资源管理器、刷新/设置、继续/中止、Diff 换行、标签切换、最小化/关闭均已在历史详情、Diff 工具条、工具栏、各标签页工具条、标签栏状态按钮、标签栏本身与窗口按钮中提供。
- `model.rs` / `commands.rs`：删除不再使用的 `Command::Minimize`（窗口最小化由原生标题栏按钮处理），busy 时 `enabled()` 直接返回 false；其余菜单与右键菜单（`Menu::Commit/Branch/Work/Bookmark/TabList`）保持不变。
- 新增单元测试 `menus::tests::menubar_is_merged_to_three_menus`（rt-app 测试 39 个通过）；`cargo clippy -p rt-app --all-targets --offline --locked -- -D warnings` 与 `cargo fmt --all` 通过。
- 用最终 release 版重新拍摄全部 18 张界面截图（1800×1013，包含新 3 项菜单栏与真实 SSH 认证结果）；更新 README、ARCHITECTURE、PRODUCT_SPEC。
- 最终产物：`dist\RuTree\RuTree.exe` 27,835,392 字节 SHA256 `8A0264AE6BA90550FCBB485A0C79BD0108933C97B755A50F67155583B192CB4B`；安装器 SHA256 见 rt-setup WORKLOG。

## 跨平台适配与多架构 Release 发布（2026-12-30 晚十一）

- 目标：推送代码，构建 macOS 与 Windows 下 x86 / x64 / arm 安装包并发布 GitHub Release。
- macOS 适配：`Cargo.toml` 为 `gpui_platform` 启用 `font-kit` 特性（GPUI 提示：未启用时 macOS 不渲染任何文字）；`theme.rs` 使用平台 UI 字体（macOS `PingFang SC`、等宽回退 `Menlo`，Windows 保持微软雅黑/Consolas），macOS 「跟随系统」通过 `defaults read -g AppleInterfaceStyle`（400ms 线程本地缓存）读取；`main.rs` 字体目录增加 `.app/Contents/MacOS/../Resources/assets/fonts`，`TitlebarOptions` 在 macOS 设置红绿灯位置；`menus.rs` 在 macOS 预留 76px 左侧红绿灯空间、隐藏自绘 Windows 窗口按钮，品牌区/空白标题栏通过 `Window::start_window_move()` 拖动；`commands.rs` 在 macOS 使用 `open -a Terminal <path>` 打开终端；`theme.rs`/`commands.rs` 的 Windows FFI 与 `cfg` 保持仅 Windows 编译。
- 打包脚本：`scripts/build_release.ps1` / `scripts/build_installer.ps1` 支持 `-Triple` 与 `-OutputName`，可按 `x86_64/i686/aarch64-pc-windows-msvc` 构建同架构客户端与安装器（MSVC 版本资源比较做 `x.y.z` 规范化）；新增 `scripts/build_macos.sh` 生成 `RuTree.app`（Info.plist、`RuTree.icns`、内置 assets、ad-hoc codesign）并 `hdiutil` 打包 DMG；新增 `.gitattributes` 强制 `.sh`/workflow 使用 LF；`gpui_platform` 特性变更未改动 Cargo.lock。
- GitHub Actions：新增 `.github/workflows/release.yml`（tag `v*` 或 workflow_dispatch），矩阵构建 Windows x64/x86（`windows-latest`）、Windows arm64（`windows-11-arm` 原生）、macOS x64 原生 + arm64 交叉（`macos-15-intel`；`macos-15` arm64 公开 runner 排队 15 分钟后被取消，故合并到 Intel runner），发布任务下载全部产物、生成 `SHA256SUMS.txt` 与中文 Release Notes 并 `gh release create/upload`。
- 验证：本地 `cargo test -p rt-app --offline --locked` 39 通过，`cargo clippy -p rt-app --all-targets -- -D warnings` 与 `cargo fmt --all` 通过；Windows 安装器脚本在 Windows PowerShell 5.1 下实测 `-SkipClientBuild -OutputName` 输出正常。
- 发布：tag `v0.1.0`（指向 `a5c1e4b`）触发 run `52754562897` 全部 success（Windows x86/x64/arm64、macOS x64+arm64、Publish GitHub Release）。Release: https://github.com/Johnny5826/RuTree/releases/tag/v0.1.0 。资产：`RuTree-Setup-0.1.0-windows-x64.exe`（24,294,400 字节，SHA256 `0961de4f95d15497d34807bfb48473ba28aa93d48a840b98824f258e1e8003ae`）、`-windows-x86.exe`（21,715,456，`48ac68c1b1333dbaf910b2a00d8158f71934e369731fc64963abd0d7b3cd2dd3`）、`-windows-arm64.exe`（21,540,864，`15cb6a89b378b47353500ca6210645ee34cd99b6d399a435cc48b7bf248f8c6c`）、`RuTree-0.1.0-macos-x64.dmg`（5,708,417，`6cfeb5ce4f4a67cc3f27bf3ac68c4198e1bcf450f86e1688de2518edb849b4f3`）、`RuTree-0.1.0-macos-arm64.dmg`（5,333,704，`54d06d46d977927e2a06bf33fac93367efa5e9be5a9c3de8c91c28c408d5fd7d`）与 `SHA256SUMS.txt`。下载的两个 DMG 哈希与说明一致且尾部为 UDIF `koly`；全部资产 SHA256 与 GitHub Release API 摘要及 `SHA256SUMS.txt` 一致。macOS 32 位 x86 不受现代 macOS/Rust 支持，Intel 使用 x64 包。macOS 已通过编译/签名/DMG 打包，未在真实 Mac 上启动做界面回归。
