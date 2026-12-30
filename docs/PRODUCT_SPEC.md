# RuTree 产品与界面规格（rt-app）

目标：用 Rust + GPUI 0.3 在 `crates/rt-app` 中实现 **SourceTree 桌面版的一比一风格复刻**，软件名 **RuTree**，可执行文件名 `rutree.exe`，窗口标题 `RuTree`。界面使用简体中文，保留 SourceTree 经典的菜单栏 + 大图标工具栏 + 书签/分支侧栏 + 提交流水线（提交图）+ 提交详情/文件列表 + Diff 查看器 + 文件状态暂存/提交 + 状态栏的布局与视觉语言。要求真实操作本机 Git 仓库，而不是只做静态界面。

依赖：`gpui 0.3.0`、`gpui_platform 0.3.0`、`rt-core`（见 `docs/CORE_API.md`）、`rfd`（原生文件夹选择）、`image`、`serde`、`serde_json`、`unicode-segmentation`。不要新增其他第三方依赖。GPUI 0.3 用法可参考同工作区 `F:\WorkSpace\RuShell\crates\fs-app` 与 `fs-ui-kit`（只读参考，勿修改）。

## 1. 启动参数与数据

```
rutree [--data-dir DIR] [--repo PATH] [--demo] [--demo-view PAGE] [--help] [--version]
  --data-dir DIR   配置目录（默认 %APPDATA%\RuTree），config.json 存放书签与界面偏好
  --repo PATH      启动时打开该 Git 仓库并加入书签
  --demo           在隔离数据目录中创建演示仓库（rt_core::Git::create_demo_repo）并选中；
                   未显式给 --data-dir 时使用 %TEMP%\rutree-demo-<pid>，不得读写真实用户配置
  --demo-view PAGE 配合 --demo 使用，启动后定位到指定标签页或对话框：
                   welcome | history | file-status | branches | tags | remotes | stashes | search |
                   settings | about | shortcuts | add-repo | clone | new-repo | create-branch | merge |
                   rebase | stash | tag | push | pull | fetch | reset | confirm-discard
  --help / -h      中文用法说明，退出码 0
  --version / -V   输出 "RuTree 0.1.0"
```

- 未知参数或缺失值：stderr 输出错误并以非 0 退出。
- 启动：读取配置；解析 `Git`（`config.git_path` 优先，否则 `Git::discover()`）；恢复窗口大小/位置（不超出主屏，最小 1100×680）；打开窗口标题 `RuTree`，默认 1440×900 居中；加载选中仓库（`--repo` > 配置的 selected_repo > 第一个书签；失效则跳过/清理选中）。
- 配置保存采用防抖（约 400ms）或在关键操作后保存，窗口关闭时立即保存窗口 bounds。配置损坏时 `load_config` 已回退默认。
- 字体：启动时从 `assets/fonts` 加载 TTF（若存在；exe 同目录 assets 或 `CARGO_MANIFEST_DIR/../../assets` 回退），UI 字体 `Microsoft YaHei UI`，等宽字体 `JetBrains Mono`（回退 `Consolas`）。图标可用文字/矢量 div/Unicode 绘制，不必依赖 PNG。

## 2. 视觉规范（浅色 SourceTree 风格；同时实现深色）

集中定义在 `theme.rs` 的 `Palette`，按 `ThemeKind` 切换，所有组件不得硬编码颜色散落：

| 语义 | 浅色 | 深色 |
| --- | --- | --- |
| window（主背景） | `#eef0f2` | `#1e2126` |
| toolbar/topbar | `#f7f8f9` | `#252a31` |
| sidebar | `#f2f3f5` | `#20242a` |
| content / 面板 | `#ffffff` | `#1b1e23` |
| border | `#d5d8dd` | `#343a42` |
| border_strong | `#b9bec6` | `#454c56` |
| text | `#1f2328` | `#e6e8eb` |
| text_secondary | `#5c6470` | `#a7adb7` |
| muted | `#8a919c` | `#7d8590` |
| accent（SourceTree 蓝） | `#1f7ae0` | `#3d95f2` |
| accent_hover | `#1668c4` | `#5aa4f5` |
| accent_soft | `#e6f1fd` | `#1f3550` |
| selection（侧栏/列表选中） | `#cfe4fb` | `#26486e` |
| hover | `#e9f2fc` | `#2b3440` |
| header（表头） | `#f5f6f8` | `#242931` |
| success | `#1e8e3e` | `#4cc26a` |
| warning | `#b26a00` | `#e0a030` |
| error | `#d93025` | `#ff6b61` |
| diff_add_bg | `#e6ffec` | `#1f3b2a` |
| diff_add_line（行号列） | `#ccffd8` | `#2a4d38` |
| diff_del_bg | `#ffebe9` | `#472326` |
| diff_del_line | `#ffd7d5` | `#5c2b2f` |
| diff_hunk_bg | `#f0f5fb` | `#232d3b` |
| diff_hunk_text | `#5a7599` | `#8fb4e6` |

提交图 10 色调色板（light/dark 均可微调）：`#2f80ed #e2574c #27ae60 #9b51e0 #f2994a #00a3a3 #d64fa8 #7a8a99 #b8860b #4f6bed`。
排版：正文 13px / 行高 20px；表头 11.5px 半粗；次要文字 12px；等宽 diff 12px / 行高 19px。圆角 3–4px；按钮高度 28px；工具栏高 60px；菜单栏高 30px；标签栏高 34px；状态栏高 24px；列表行高：历史 27px、文件 25px。

## 3. 主窗口布局

```
┌──────────────────────────────────────────────────────────────────────────────┐
│ 菜单栏: [RuTree 小标] 文件 视图 帮助                                   [－ □ ×] │ 32
├──────────────────────────────────────────────────────────────────────────────┤
│ 工具栏: [蓝色 RuTree 标志] 提交 拉取 推送 获取 分支 合并 储藏 标签 | 终端 资源管理器 刷新 设置 │ 60
├───────────────────┬──────────────────────────────────────────────────────────┤
│ 书签侧栏 280px     │ 标签栏: 历史 | 文件状态 | 分支 | 标签 | 远程 | 储藏 | 搜索      │ 34
│ 书签  [+ 克隆 新建]│──────────────────────────────────────────────────────────│
│ [筛选书签…]        │                                                          │
│ ▸ 仓库列表         │                  当前标签页内容                            │
│ ─────────────     │                                                          │
│ 分支               │                                                          │
│  ● main           │                                                          │
│  ○ develop        │                                                          │
│ 远程               │                                                          │
│  origin/main      │                                                          │
│ 标签               │                                                          │
│  v0.2.0           │                                                          │
├───────────────────┴──────────────────────────────────────────────────────────┤
│ 状态栏:  ⎇ main  ↑1 ↓0   ● 5 个未提交更改   路径…             Git 2.53.0 · RuTree 0.1.0 │ 24
└──────────────────────────────────────────────────────────────────────────────┘
```

### 3.1 菜单栏与工具栏
- 菜单栏左侧小号蓝色树形标志 + 粗体 `RuTree`，随后仅 3 项精简菜单：**文件 / 视图 / 帮助**（右侧为原生最小化/最大化/关闭按钮；菜单栏原则：下边区域已有的功能不在菜单栏重复，可合并的尽量合并）。
- 菜单点击展开下拉浮层（绝对定位、白底、1px 边框、阴影、圆角 4px、宽约 236px；条目 28px，高亮蓝底，右侧显示快捷键，分隔线，禁用项灰显）。点击外部或 Esc 关闭。菜单内容：
  - **文件**：添加仓库… (Ctrl+O)、克隆仓库… (Ctrl+Shift+O)、新建仓库… (Ctrl+N)、退出 (Ctrl+Q)。（刷新 F5 与设置 Ctrl+, 在工具栏提供，不重复。）
  - **视图**：显示侧边栏（唯一隐藏侧栏入口）、显示提交图、浅色主题、深色主题、跟随系统、重置布局。（Diff 自动换行在 Diff 工具条；标签页切换在标签栏；均不重复。）
  - **帮助**：关于 RuTree、快捷键一览。
- 其余操作全部由下方区域提供，不在菜单栏重复：提交/拉取/推送/获取/分支/合并/储藏/标签/终端/资源管理器/刷新/设置 → 工具栏；新建/检出/合并/变基/重命名/删除分支 → 分支标签页；新建/删除/游离检出/历史查看标签 → 标签页；添加/获取/编辑/移除远程 → 远程标签页；储藏更改/应用/弹出/删除 → 储藏标签页；重置/复制提交哈希/拣选 → 历史详情与右键菜单；复制文件路径/自动换行 → Diff 工具条；继续/中止合并、变基、拣选 → 标签栏状态按钮；最小化/最大化/关闭 → 标题栏窗口按钮；标签页切换 → 标签栏本身。
- 工具栏按钮：大图标（约 20px，使用矢量图形/符号/Unicode 绘制，风格统一）+ 下方 11px 文案，宽约 58px，hover 浅蓝底；无仓库时禁用（提交/分支/合并/储藏/标签/终端/资源管理器/拉取/推送/获取/刷新）。分组竖线分隔。左侧为约 30px 的 RuTree 树形 logo（蓝色圆角方块内分叉节点与提交点，用 div 绘制或 PNG）；logo 右侧可用粗体显示当前仓库名与灰色路径，但空间不足时省略路径。执行耗时操作时禁用或显示忙碌。

### 3.2 左侧书签栏（可拖动宽度 200–420）
- 顶部标题行「书签」+ 右侧小按钮：添加仓库（＋）、克隆（⧉/云朵）、新建仓库、刷新、收起侧栏（«）。
- 书签筛选输入框（带放大镜，占位「筛选书签或分支…」）：过滤书签名称/路径；若当前仓库已打开，同时过滤下方分支/远程/标签（不区分大小写）。
- 书签列表：每行 44px，仓库图标、名称（13px，选中粗体）、第二行灰色小字路径（中间/尾部省略）。选中行 `selection` 底色 + 左侧 2.5px 蓝色竖条；hover 高亮。右键菜单：打开、在资源管理器中显示、从书签移除；双击重新加载。有 `group` 的书签在对应分组标题下展示（无分组在前）。
- 空书签状态：小图标 + 「还没有仓库书签」+ 三个文字链接按钮 添加仓库 / 克隆仓库 / 新建仓库。
- 已选仓库时显示分隔线与仓库树：
  - 「分支」分组标题（11px 大写样式/半粗、灰、右侧可显示数量），本地分支列表行 25px：状态点 + 分支名（当前分支蓝色圆点 + 粗体 + 右侧「当前」小标签或 ✓）；hover 高亮。单击选中并让历史列表只显示该分支的提交（顶部出现过滤 chip，可点 × 清除）；双击本地分支执行检出（有未提交更改时仍按 git 结果提示失败）。
  - 「远程」子分组：远程分支行，如 `origin/main`，图标云/远程；单击筛选历史，双击检出为本地跟踪分支。
  - 「标签」子分组：标签行 `🏷 v0.2.0`；单击筛选历史，双击在历史中查看。
  - 过滤框非空时仅显示匹配分支/远程/标签，分组标题保留数量。
  - 当前选中分支/标签/远程以 `accent_soft` + 蓝色文字标识；仓库切换后清除筛选。

### 3.3 主区域标签栏
- 7 个标签：历史、文件状态（标题可带未提交数量徽标）、分支、标签、远程、储藏、搜索。选中标签白底、上/下蓝线或底部 2px 蓝线、文字加粗；未选中灰底/hover 提亮。右侧若有进行中的 merge/rebase/cherry-pick 状态显示彩色状态 chip（如「正在合并」「正在变基」）+ 对应中止按钮。`--demo-view` 可指定激活标签。
- 无仓库：主区域显示欢迎页（居中 RuTree 大标志、标题「欢迎使用 RuTree」、副标题、三个主按钮 克隆仓库 / 添加仓库 / 新建仓库、下方最近书签列表可点击打开）；不显示 7 个标签的内容。没有书签时显示相同欢迎页。
- 空仓库（无提交）：历史页显示「还没有提交」插画/说明 + 前往「文件状态」首次提交按钮；其他页正常。

### 3.4 历史页（核心视图）
- 顶部筛选行 34px：左侧分段切换「所有分支 / 当前分支」（或下拉样式）绑定 `UiPrefs.log_scope`；若从侧栏选择了分支/标签/远程，显示 chip「分支: feature/x ×」并优先按该 revision 加载；右侧紧凑筛选输入框「筛选提交…」，按标题/作者/哈希即时过滤已加载提交（保留图行对齐）；右侧刷新按钮。
- 上下分栏（可拖动分隔条 4px，比例持久化到 `history_split`，默认 0.46）：
  - **上：提交历史表格**。表头 26px：`提交图`(宽约 `max(150, lanes*14+24)`) `描述`(flex) `作者`(130) `日期`(132) `提交`(74)。行高 27px，斑马纹或纯白 + hover `#f3f7fc`，选中行蓝色淡底 (`selection`) 且左侧 2.5px accent 竖条。列：
    - 提交图：每行是一个 `relative` 的固定宽度容器，根据 `GraphRow.lane/tops/bottoms` 用 2px 宽的绝对定位 div 绘制轨道竖线、水平连接线（从圆点到 tops 中终止列 / bottoms 中新建列）与 9px 圆点（外圈白边 1px 可选）。轨道 x = 8 + lane*14；颜色取 10 色调色板。行的 `tops` 应与上一行 `bottoms` 连续；快速滚动时仍对齐。
    - 描述：若提交有 refs，在文字前显示小徽标：本地分支（蓝底白字圆角）、远程分支（灰蓝）、标签（黄/橙底）和 `HEAD -> main` 的 HEAD 标识；再显示 summary（截断）。也可把 refs 徽标单独放描述列前，不要超出列宽。
    - 作者（截断）、日期（相对时间优先或 `MM-DD HH:MM`，悬停/详情显示完整 `YYYY-MM-DD HH:MM`）、短哈希（等宽、灰）。
    - 单击选中提交并加载详情（有缓存）；选中后异步加载 `commit_detail` 和第一个/当前文件 diff。键盘 ↑/↓ 切换选中。
    - 超过 1000 条时底部显示「仅显示最近 1000 条提交」提示。
  - **下：提交详情**。左右分栏（左侧详情列 `details_width` 默认 360，可拖动 260–560；右侧 Diff 自适应）：
    - 左列之上「提交信息」区（约 180–220px，可滚动）：作者圆形头像（按姓名生成低饱和颜色 + initials，白色字母）、作者名粗体、`author_date` 灰色、邮箱小字；提交标题加粗 14px、正文 12.5px 灰色保留换行；父提交短哈希（可点击复制或选中）、提交者、完整/短哈希（等宽小字 + 复制图标按钮）；refs 徽标。操作按钮行（小号）：「创建分支」「创建标签」「拣选」「重置…」或至少 创建分支 / 创建标签 / 复制哈希（触发对应对话框，目标为当前提交）。Merge 提交显示「合并提交」小标签。
    - 左列之下「变更的文件 (N)」：小标题 + 过滤框或直接列表；行 25px：状态字母徽标（A 绿 / M 蓝或橙 / D 红 / R 紫 / C 青 / T 灰）、文件名加粗/路径灰色目录分段（显示完整相对路径，目录部分变灰，尾部截断可接受）、右侧 `+add` 绿 / `-del` 红 小字（numstat 可用时）。选中文件行浅蓝底；单击切换右侧 diff。
    - 右侧 Diff 查看器：顶部 30px 工具条：文件名 + 状态徽标 + `+N −M` 统计 + 右侧按钮「自动换行」开关（绑定 `diff_wrap`）、「复制路径」。下方滚动区：
      - 若有 hunk：每个 hunk 先显示一行 `diff_hunk_bg` 的 hunk 头（`@@ -a,b +c,d @@ header`，等宽蓝灰字），随后行：旧行号列(44px 右对齐、灰、diff_del_line/diff_add_line 底色)、新行号列(44px)、标记列(`+`/`-`/空格, 16px)、内容（等宽 12px；`diff_add_bg` 绿色整行背景加 `+` 标记 + 较深文字；`diff_del_bg` 红色整行背景；`NoNewline` 行灰斜体显示 `\ No newline at end of file`）。行与行之间背景铺满整个 diff 宽度。自动换行开启时内容 `whitespace_normal`，关闭时横向滚动（行 `whitespace_nowrap`，滚动容器同时支持纵向）。
      - 无选中文件显示居中灰色提示「在此查看文件差异」；二进制/过大/仅重命名等显示 note 居中或横幅；空文件/无差异显示「没有差异」。
      - 加载中显示「正在加载差异…」。错误显示红色错误文本。
- 历史加载/切换仓库/刷新时显示加载指示（状态栏文字或内容区顶部细条），旧数据不得串到新仓库。所有异步结果带请求代号/仓库路径校验，过期结果丢弃。

### 3.5 文件状态页（暂存、提交、丢弃）
- 左列宽约 420px（可沿用 `details_width` 或固定 400），右列为 Diff 查看器（与历史页共用组件）。
- 左列顶部「提交到 <当前分支>」面板：提交说明输入框（占位「提交说明（必填）」）、详细描述输入框（可选）、一行选项：`修正上次提交 (--amend)` 复选、`提交前暂存全部更改` 复选；主按钮「提交」（accent 蓝，宽 100% 或 96px，带 Ctrl+Enter 提交）；无仓库/空消息时仍可点击但给出提示/禁用；提交中禁用。提交成功清空说明、刷新 snapshot、跳到历史并选中新 HEAD、toast「已提交 abc1234」。
- 其下滚动列表，分四段（空段隐藏；顺序：冲突、已暂存的文件、更改（未暂存）、未跟踪文件）：
  - 段标题行：名称 + 数量，右侧小按钮「全部暂存」「全部取消暂存」「丢弃全部…」（有对应项时显示）。
  - 行 26px：勾选框样式（已暂存勾选）或状态徽标 + 路径 + 右侧悬停/常显小图标按钮：未暂存行有「暂存」(＋)、「丢弃」(↩)；已暂存行有「取消暂存」(－)；未跟踪行有「暂存」、「删除」(🗑)；冲突行有「标记为已解决」(✓)、「放弃冲突」?（只保留 标记已解决 + 打开 diff）。点击行在右侧展示对应 `working_file_diff`；点击按钮用 stop_propagation，不要让行点击同时触发。丢弃/删除未跟踪必须经确认对话框（若 `confirm_discard` 为 true），确认文案包含文件名，危险按钮红色。
  - 空工作区提示：「工作区干净，没有未提交的更改」+ 绿色勾。
- 状态变化后保持/恢复选中文件（按 path+staged 匹配），文件消失则清除 diff 或选第一项。
- 冲突行优先展示；合并/变基/拣选冲突后的错误信息进入 toast，并把用户留在文件状态页便于解决。

### 3.6 分支 / 标签 / 远程 / 储藏 页
统一风格：顶部 38px 操作栏（标题 + 主按钮 + 次要按钮 + 右侧搜索框），表头 26px，行 28px，选中行 `selection`，hover，空状态文案，双击执行最常用动作。
- **分支页**：分组「本地分支」「远程分支」。列：当前/名称（当前分支带蓝色圆点 + `当前` 徽标）、上游跟踪（如 `origin/main` 或 `—`）、状态（`↑a ↓b` 绿/红小字）、最新提交（summary 截断）、更新时间（相对时间）。操作栏：新建分支、检出、合并到当前分支、变基、重命名、删除；按钮根据选中行启用（当前分支不可检出/删除/合并自身；远程分支可检出为本地分支）。双击本地分支检出、双击远程分支检出为本地跟踪分支。删除未合并分支先 `delete_branch(force=false)`，失败且输出提示未完全合并时弹确认框「强制删除分支？」，确认后 force=true。检出/合并/删除成功 toast + 刷新；冲突则 toast 错误并切文件状态。
- **标签页**：列：标签名（徽标图标）、说明（附注说明或提交标题）、目标提交（短哈希）、创建时间、作者。操作栏：新建标签、删除、检出（detached）、在历史中查看。空状态「还没有标签」。
- **远程页**：顶部按钮 添加远程、获取、推送；每行显示远程名（粗体）、Fetch URL、Push URL（不同时显示）、右侧按钮「获取」「编辑」「移除」。添加/编辑用简单对话框（名称、URL）。移除需确认。空状态说明可添加远程。
- **储藏页**：顶部按钮「储藏更改…」；列表行：`stash@{0}` 等宽徽标、说明、分支、时间；右侧/操作栏：应用（apply）、弹出（pop）、删除（drop，需确认）。空状态「没有储藏记录」。
- 所有列表均应有选中状态管理，切换仓库时清空选中。

### 3.7 搜索页
- 顶部大搜索输入框（自动聚焦可选），范围分段「所有分支 / 当前分支」，搜索按钮/回车触发 `git.search_commits`（空查询则列最近提交）；显示结果数。
- 结果列表复用历史表格+提交图样式（或简化列），选中后下方复用提交详情+Diff；无结果时显示「没有找到匹配的提交」。搜索在后台执行，输入防抖 250ms 或回车触发（二者皆可）。

### 3.8 状态栏
- 高 24px，顶部细边框，浅灰底，12px 次要文字。左起：分支图标 + 当前分支名（detached 显示「游离 HEAD」/ 短哈希；空仓库「尚无提交」）；若有上游则 `↑ahead ↓behind`（ahead 绿色/behind 红色/0 灰）；紧跟 `● N 个未提交更改`（有更改时橙/蓝点）；进行中状态标签（合并/变基/拣选）；右侧：当前仓库路径（截断省略）· `Git <版本>` · `RuTree 0.1.0`。busy 时左侧显示「正在…」。

## 4. 对话框（模态覆盖层）

统一外观：窗口内容上方半透明黑色遮罩 `rgba(0,0,0,0.28)`（点击遮罩/Esc 关闭非危险对话框，忙时不可关闭），居中白色/深色面板（圆角 6px、边框、明显阴影，宽 420–560px，标题栏 42px 带标题与 ×，内容 padding 18px，底部按钮右对齐：次要按钮灰边 + 主按钮蓝，危险按钮红）。输入框：高 30px、1px 边框、聚焦蓝色描边、圆角 3px；标签 12px 次要文字位于输入框上方或左侧；错误信息红字显示在按钮上方或字段下方。回车提交主操作（输入框聚焦时可提交），Tab 在字段间切换（尽量支持）。按钮操作中禁用并显示「正在…」。

对话框清单与字段/行为：
1. **添加仓库**：路径输入 + 「浏览…」（rfd 选择文件夹）；说明「选择本地已有的 Git 仓库或工作区子目录」；提交调用 `git.validate_repository` + `add_bookmark`，失败显示「不是有效的 Git 仓库」及 stderr 摘要；成功后选中打开、保存配置、toast。
2. **克隆仓库**：源 URL/路径、目标目录（含「浏览…」；当用户未手改目标时随 URL 变化自动建议 `clone_dir/<仓库名>`，去除 `.git` 后缀）、复选「递归克隆子模块」。提交后进入忙碌态，后台执行 `clone_repo`；成功加入书签并打开；失败保留对话框并红字显示错误（stderr 截取 2–3 行）。
3. **新建仓库**：仓库名称、父目录（含「浏览…」，默认 `clone_dir` 或用户主目录）、只读完整路径预览；校验名称非法字符/空；后台或同步调用 `init_repo`，成功加入书签并打开。
4. **新建分支**：分支名输入；起始点下拉/输入（当前 HEAD 或历史选中的提交，显示 `HEAD (main)` / 短哈希，可改）；复选「创建后立即检出」（默认勾选）；校验空名/非法名；错误内联显示（如已存在）。
5. **合并**：目标选择列表（本地分支（排除当前）、远程分支、标签；单选，选中高亮）；复选「即使可以快进也创建合并提交 (--no-ff)」；提示当前工作区有 N 个未提交更改时可能失败；提交调用 `merge`。冲突/失败：关闭对话框、toast/红色横幅提示、切到文件状态页；成功：toast + 刷新并选中新 HEAD。
6. **变基**：目标选择列表；说明「将当前分支的提交重放到目标分支之上」；提交 `rebase`；冲突同理提示，状态栏/标签栏出现「正在变基」并提供「继续」「中止」按钮（菜单仓库下也可操作）；成功 toast。
7. **储藏**：说明输入框（可空，为空则 git 默认 WIP 说明）、复选「包含未跟踪文件」。提交 `stash_push`；无改动时显示错误。
8. **新建标签**：标签名、说明（可空；非空创建附注标签）、目标（默认当前选中提交短哈希，无选中则 HEAD；可输入修改）；校验空名。
9. **推送**：远程下拉（默认 default_remote）、分支下拉/输入（默认当前分支；无当前分支可输入）、状态摘要（`main → origin/main` + `↑1 ↓0` 或「未设置上游」）、复选「设置上游 (-u)」、 「推送标签」、「强制推送 (--force-with-lease)」（红色提示）；按钮 取消/推送。完成显示汇总（含 git 输出摘要），失败红字，不关闭对话框以便重试（网络错误）。
10. **拉取**：远程下拉、远程分支（默认当前分支）、复选「使用变基 (--rebase)」；按钮；失败/冲突保留信息并关闭后刷新。
11. **获取**：远程下拉（含「所有远程」）、复选「清理已失效的远程分支 (--prune)」；按钮；完成后 toast「获取完成」。
12. **重置**：显示目标提交（短哈希 + summary），模式单选 Soft / Mixed / Hard 带说明（Hard：丢弃所有未提交更改，红色警告）；Hard 需要二次确认（确认对话框）或直接红色危险按钮 + 文案。
13. **设置**（较大 720×560）：左侧导航（常规 / 外观 / Git / SSH / 关于），右侧内容可纵向滚动：常规——默认克隆目录（输入+浏览）、搜索默认范围（所有/当前分支）、丢弃前确认；外观——主题卡片（浅色 / 深色 / 跟随系统，带色块预览；跟随系统读取 Windows `AppsUseLightTheme`，运行中约 0.9 秒轮询并随系统切换重绘）、显示提交图、Diff 自动换行；Git——git 可执行文件路径（空=自动检测，显示当前检测到的 git 版本/路径，可点「测试」验证）、用户名称/邮箱（保存到 RuTree 配置，仅展示/用于新仓库初始化可选）；SSH——参考 SourceTree：SSH 客户端单选 OpenSSH（默认）/ PuTTY/Plink；打开时回显本机环境——若未显式配置则自动预填检测到的 OpenSSH 可执行文件、`~/.ssh` 默认私钥（`id_ed25519` 等）、`~/.ssh/config`、`plink.exe`、`.ppk`，并在私钥下方列出「本机检测到密钥」芯片供点击切换（仍可手动浏览/指定，`~` 可展开）；可配置 `-i` 私钥、`-F` 配置文件、使用 SSH Agent、首次连接自动接受主机密钥（`StrictHostKeyChecking=accept-new`）；Plink 时显示 plink.exe 与 `.ppk` 私钥字段；「测试 SSH」先校验文件并执行 `-V`，再用相同的客户端/密钥/配置/Agent 选项实际连接 `git@<host>`（当前仓库 SSH 远程主机，否则 `github.com`）验证认证，成功显示服务器返回的成功信息（如 GitHub 的 `Hi <user>! You've successfully authenticated...`）与版本，失败显示真实错误输出；说明使用 `GIT_SSH_COMMAND` 与 `BatchMode=yes`/`-batch` 非交互模式；关于——版本、Rust + GPUI、Git 版本、致谢。按钮 取消 / 保存；保存时后台检测 Git 并校验 SSH 配置（无效时切到 SSH 页显示错误且不关闭），成功后应用主题/布局/SSH 配置并刷新有用部分。
14. **关于 RuTree**：蓝色 logo、RuTree、版本 0.1.0、简介「Rust + GPUI 构建的 Git 图形客户端」、Git 版本与许可证 MIT、关闭按钮。
15. **快捷键一览**：两列表格列出全部快捷键。
16. **确认对话框**：标题、说明、取消 / 危险或主要确认按钮；用于丢弃更改、删除未跟踪、强制删除分支、删除标签、删除储藏、移除远程、Hard 重置、中止合并/变基、退出未保存?（无未保存概念）。
17. **添加/编辑远程**：名称、URL；校验。
18. **重命名分支**：旧名只读、新名输入。

## 5. 交互与状态管理

- 用单一 `AppView`（实现 `Render`）持有一个 `AppModel`（放在 `rt-app` 内），包含：config、git、repos 缓存、当前 repo 路径、snapshot（info/history/branches/tags/remotes/stashes/status）、scope、revision 过滤、选中提交、提交详情与选中文件、各文件 diff、选中工作区文件、各标签页选中项、搜索状态、对话框状态、菜单/右键菜单状态、toast、busy 标志、请求代号、输入框实体等。逻辑尽量写成可单测的纯函数（格式化、过滤、状态转换、校验、diff 展示辅助）。
- 文本框：基于 `TextInput` 实体（可参考 RuShell `fs-ui-kit/src/input.rs` 适配并置于 `rt-app/src/input.rs`，保留其 UTF-8/IME 安全处理），通过 `cx.subscribe` 或读取 `.read(cx).value(cx)` 获得内容；每个对话框/表单输入框保持稳定 slot/key，避免每帧重建导致失焦。对话框打开时自动聚焦第一个输入框；输入框回车提交、Esc 取消；全局 Esc 优先关闭最上层浮层/对话框，其次关闭右键菜单。
- 快捷键（全局捕获，输入框聚焦时不要抢占字符键，仅处理 Esc/F5/Ctrl 组合等）：F5 刷新；Ctrl+O 添加仓库；Ctrl+N 新建仓库；Ctrl+B 新建分支；Ctrl+, 设置；Ctrl+Q 退出；Ctrl+1..7 切标签；Ctrl+Enter 在文件状态页提交；Esc 关闭浮层/对话框/清除筛选；Ctrl+F 聚焦当前搜索/筛选框；Alt+Left? no。
- 右键菜单：至少书签行（打开、在资源管理器中显示、移除书签）、历史提交行（复制哈希、创建分支、创建标签、拣选、重置…）、工作区文件行（暂存/取消暂存/丢弃/复制路径）、分支行（检出、合并到当前、重命名、删除、复制名称）。用简单浮层菜单实现。
- 外部命令：资源管理器 `explorer.exe <repo>`（windows）或 `open`/`xdg-open`；终端在仓库目录打开 `cmd.exe /K cd /d <repo>`（通过 `std::process::Command::new("cmd").args(["/C","start","cmd","/K","cd","/d",path])`，注意路径引号安全，不拼接 shell 字符串——`cmd /C start` 本身需要 command 字符串，可用 `Command::new("cmd").current_dir(repo).args(["/C","start","cmd"])`）。失败 toast。
- 操作完成后统一 `refresh()` 重新加载 snapshot（保留选中状态：若选中提交仍存在则保持并刷新详情；revision 过滤若失效则清除；标签页选中项按 key 保留）。刷新期间旧数据可保留显示，加载完成后替换；busy 防重复提交。
- Toast：底部居中、深色半透明圆角胶囊，成功/普通 3.2 秒、错误 6 秒自动消失；错误可带「查看详情」? 简单显示前 1–2 行即可。不要出现 panic；所有核心错误均转成界面提示。
- 长耗时操作（克隆、获取、拉取、推送、刷新、搜索、diff 加载）：在后台执行（`cx.background_executor().spawn` + `cx.spawn` 等待，或线程 + 通道 + 定时轮询），不得冻结窗口；完成回调中校验请求代号，过期结果丢弃。对话框打开期间后台结果只在对应对话框仍打开时应用。

## 6. 代码组织（建议，均在 `crates/rt-app/src`）

`main.rs`（参数、窗口、字体/资源初始化）、`app.rs`/`model.rs`（状态与操作）、`theme.rs`、`widgets.rs`、`input.rs`、`icons.rs`（logo/图标绘制辅助）、`layout.rs`（菜单栏、工具栏、侧栏、状态栏、浮层）、`history.rs`、`diff_view.rs`、`changes.rs`、`lists.rs`（分支/标签/远程/储藏）、`search.rs`、`dialogs.rs`（或 `dialogs/` 目录）、`welcome.rs`、`tests.rs`。可自行合并/拆分，但保持模块化与可读性。

## 7. 测试与验收

- `rt-app` 内至少 15 个单元测试（不启动窗口）：参数解析、配置默认与合并、对话框校验（分支名/标签名/仓库名/URL/路径）、提交过滤、refs 徽标分类、diff 行/颜色展示模型、时间/文件大小格式化、历史图路由/轨道 x 坐标计算、工作区文件分组与选择保持、快捷键映射、设置应用、路径截断等纯逻辑。可在不依赖真实窗口的情况下测试 `AppModel` 状态转换（使用 `rt-core` + tempfile 真实 git 仓库）。
- 运行 `cargo test -p rt-app`、`cargo clippy -p rt-app --all-targets -- -D warnings`（项目整体需通过 fmt 检查；若 clippy 个别警告需要调整代码解决）。
- 实际启动 `cargo run -p rt-app -- --demo` 窗口，确认：无 panic、布局正确、可点击标签页、选中提交显示详情与 diff、可在文件状态页暂存/提交/查看 diff、各对话框可打开/关闭、浅色/深色/跟随系统主题切换正常、SSH 设置页可测试并保存。
- 安装器：重新运行安装包时自动读取 HKCU 卸载项 `InstallLocation` / `Software\RuTree\InstallDir`，若指向仍存在的 RuTree 安装目录则预填并提示覆盖更新，否则使用 `%LOCALAPPDATA%\Programs\RuTree`；显式 `--dir` 始终优先。
- 在 `crates/rt-app/WORKLOG.md` 记录进度、文件职责、构建/测试命令与结果、已知限制。

## 8. 参考：GPUI 0.3 关键用法（来自本机可用版本）

- 入口：`gpui_platform::application().run(move |cx: &mut App| { ... cx.open_window(WindowOptions { window_bounds, window_min_size, titlebar: Some(TitlebarOptions { title: Some("RuTree".into()), ..Default::default() }), ..Default::default() }, |window, cx| cx.new(|cx| AppView::new(model, window, cx))).detach_and_log_err(cx); cx.activate(true); });`
- 组件：`div().flex().flex_col()/flex_row()/items_center()/justify_between()/gap(px(..))/size_full()/min_w_0()/min_h_0()/flex_1()/flex_none()/overflow_hidden()/overflow_y_scroll()/overflow_x_scroll()/relative()/absolute()/top_0()/left_0()/right_0()/bottom_0()/rounded(px(3.))/border_1()/border_b_1()/border_color(..)/bg(..)/text_color(..)/text_size(px(..))/font_family(..)/font_weight(FontWeight::SEMIBOLD)/line_height(px(..))/truncate()/whitespace_nowrap()/cursor_pointer()/hover(|s| ..)/when(cond, |d| ..)/when_some(opt, |d, v| ..)/child(..)/children(iter)/id(..)/on_click(..)/on_mouse_down(..)/on_mouse_move(..)/on_mouse_up(..)/track_scroll(&handle)/track_focus(&focus_handle)/shadow_md()`。
- 事件：`.on_click(cx.listener(|this, e: &ClickEvent, window, cx| { ... }))` 最稳妥；`cx.listener` 返回闭包；在根元素 `.capture_key_down(cx.listener(Self::keys))` 处理键盘；`cx.stop_propagation()`、`window.prevent_default()`、`cx.notify()`。
- 焦点：`cx.focus_handle()`；`window.focus(&handle, cx)`；输入框实体用 `window.focus(&entity.read(cx).focus_handle(cx), cx)`。
- 滚动：`ScrollHandle::new()` + `.id("...").overflow_y_scroll().track_scroll(&handle)`；`handle.scroll_to_item(i)` / `scroll_to_top()` / `scroll_to_bottom()`；滚动条为 GPUI 自动样式。
- 鼠标坐标：`MouseDownEvent.position` 为窗口坐标（Pixels）；`MouseMoveEvent.position`；`e.dragging()`；右键用 `MouseButton::Right`。`ClickEvent` 可检查点击次数（参考 gpui 0.3 `ClickEvent` 字段）或双击自行用时间差判断。
- 图片：`image::open(path)` 转 `RenderImage::new(vec![image::Frame::new(rgba_bgra)])`（BGRA 交换），`img(arc).size(px(..))`。本应用图标优先用 div/字符绘制，无需图标资源即可运行。
- 时间/定时：`cx.background_executor().timer(Duration::from_millis(n)).await`；`cx.spawn(async move |this, cx| { ... }).detach()`；`this.update(cx, |this, cx| { ... })`。
- 原生文件夹选择：`rfd::FileDialog::new().pick_folder()`（同步阻塞，仅在用户点击浏览时调用）。
