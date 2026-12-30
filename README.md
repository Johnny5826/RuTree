# RuTree

RuTree 是用 **Rust + GPUI 0.3** 构建的桌面 Git 图形客户端，按 **SourceTree 桌面版的经典工作流与视觉语言一比一风格复刻**（菜单栏 + 大图标工具栏 + 书签/分支侧栏 + 彩色提交图 + 提交详情/文件列表 + 统一 Diff + 文件状态暂存/提交 + 状态栏）。软件名称、标志、可执行文件与文档均为 **RuTree**，所有 Git 操作都通过本机 `git` 真实执行。

![RuTree 历史视图（演示仓库）](docs/screenshots/history.png)

## 功能总览

| 模块 | 能力 |
| --- | --- |
| 仓库与书签 | 添加已有仓库（支持工作区子目录，自动解析到仓库根）、克隆（HTTPS/SSH/本地路径、递归子模块）、新建仓库（`git init -b main`）；书签分组、筛选、去重、重命名、移除（不删除磁盘文件）；书签侧栏保持精简（无书签时仅显示提示文字，操作入口位于「文件」菜单与欢迎页）；最近仓库与欢迎页；`--repo` 直接打开 |
| 历史视图 | 分支选择器（默认当前分支；下拉可选「所有分支」、任意本地分支或远程分支，也可由侧栏分支/远程/标签点击切换）；文本筛选；虚拟化提交表；10 色提交图（分叉、合并、贯穿轨道与 `parent_lanes` 连线）；本地/远程/标签/`HEAD ->` 徽标；提交详情（作者头像、时间、父提交、提交者、完整哈希、refs）与变更文件列表（重命名、二进制、统计） |
| Diff 查看器 | 统一 diff：旧/新行号、`+`/`−` 标记、增删底色、hunk 头、`\ No newline`；二进制、空文件、仅重命名、文件过大提示；自动换行 / 横向滚动切换；复制文件路径；冲突文件展示工作区冲突标记 |
| 文件状态（提交页） | SourceTree 风格布局：顶部「待定的文件，已依照文件状态/名称/路径排序 ▾」+ 倒序按钮 + 搜索框；左侧与右侧 Diff 等宽分栏，左侧上下等分为「已暂存文件 (N 文件)」与「未暂存文件 (N 文件)」（未暂存含冲突、已修改与未跟踪，按状态图标区分），行尾 +/− 暂存/取消暂存，段头提供「取消所有暂存 / 取消选定暂存」「暂存所有 / 暂存所选」；底部通栏提交面板：Git 身份 `姓名 <邮箱>`、填入最近提交说明按钮、「提交选项... ▾」浮层（提交前暂存全部更改 / 修改最后一次提交 / 清空说明）、大号提交说明 + 详细描述输入框、「立即推送变更到 <remote>/<branch>」「修改最后一次提交」复选框与「提交」按钮；右键文件可丢弃/删除未跟踪/复制路径；支持 Ctrl+Enter 提交并推送后自动回到历史选中新 HEAD |
| 分支 | 本地/远程分支列表、当前标记、上游、ahead/behind、最新提交、更新时间；新建、检出、检出远程分支、合并到当前、变基、重命名、删除（未合并时二次确认强制删除）；双击检出 |
| 标签 | 轻量/附注标签列表（说明、目标提交、时间、作者）；新建、删除、游离检出、在历史中查看；双击定位历史 |
| 远程 | 远程列表（获取/推送 URL）；添加、编辑 URL、移除；获取、推送快捷入口 |
| 储藏 | 储藏列表（`stash@{n}`、说明、分支、时间）；储藏更改（可选包含未跟踪）、应用、弹出、删除；双击应用 |
| 搜索 | 所有分支/当前分支范围内按标题、正文、作者、哈希搜索，结果复用提交表 + 提交图 + 详情/Diff |
| 合并 / 变基 / 拣选 / 重置 | 合并（可选 `--no-ff`，必须显式选择目标后才可提交）、变基、拣选、重置（Soft/Mixed/Hard，Hard 始终二次确认）；冲突或失败自动切到文件状态页并显示错误横幅；标签栏与状态栏显示「正在合并/变基/拣选」并提供「继续 / 中止」 |
| 设置与外观 | 浅色 SourceTree 风格、深色主题与**跟随系统**（读取 Windows `AppsUseLightTheme`，运行中约 0.9 秒轮询并随系统切换自动重绘）；默认克隆目录、搜索默认范围、丢弃确认、显示提交图、Diff 自动换行、自定义 Git 路径（测试/保存）、默认用户名称/邮箱（新建仓库时写入该仓库本地 `user.name`/`user.email`，不改全局配置）；窗口位置尺寸、分栏比例、侧栏宽度持久化 |
| SSH 设置 | 参考 SourceTree 的 SSH 客户端设置（设置 → SSH）：选择 **OpenSSH**（默认，优先推荐）或 PuTTY/Plink；打开设置页时**回显本机实际 SSH 环境**——自动检测并预填 `ssh.exe` 路径、`~/.ssh` 中默认私钥（`id_ed25519`/`id_ecdsa`/`id_rsa` 等）、`~/.ssh/config`、`plink.exe` 与 `.ppk`，并在私钥输入框下方列出「本机检测到密钥」芯片（多个密钥可点击切换）；仍可手动指定私钥（`-i`，支持 `~` 展开）、自定义配置（`-F`）、SSH Agent 开关（关闭且指定私钥时加 `IdentitiesOnly=yes`）与首次连接自动接受主机密钥（`StrictHostKeyChecking=accept-new`）。统一通过 `GIT_SSH_COMMAND` / `GIT_SSH_VARIANT` 注入所有 Git 远程操作；**「测试 SSH」执行真实认证**——用与 Git 相同的客户端/密钥/配置/Agent 设置连接 `git@<host>`（当前仓库的 SSH 远程主机，否则 `github.com`），显示服务器返回的认证结果（如 `Hi Johnny5826! You've successfully authenticated...`）与客户端版本，失败时显示真实错误（如 `Permission denied (publickey)`），不再仅检查 `-V` 版本 |
| 应用外壳 | 单层自绘顶部标题/菜单栏（隐藏系统原生标题栏；RuTree 小标 + **3 项精简菜单「文件 / 视图 / 帮助」**与最小化/最大化/关闭按钮同排，可拖动、双击最大化/还原；菜单栏只保留下方工具栏/标签页/详情区/右键菜单没有的入口——文件菜单：添加/克隆/新建仓库与退出；视图菜单：显示侧边栏、显示提交图、浅色/深色/跟随系统、重置布局；帮助菜单：关于与快捷键一览；拉取/推送/获取/分支/合并/储藏/标签/远程/终端/资源管理器/刷新/设置/复制/变基/重置/删除操作均由下方工具栏、标签页、详情区按钮与右键菜单提供）、精简工具栏（「提交」直接位于最左侧，无大 logo/仓库信息块）、可折叠标签栏（右侧「«/»」一键收起为当前标签下拉选择器，展开时空间不足自动将多余标签收入「更多 ▾」菜单）、完整快捷键、右键菜单（书签/提交/分支/工作区文件）、可拖动分栏、toast 通知、原生文件夹/文件选择、资源管理器与终端启动、Windows 图标与版本资源 |

### 界面截图

| 文件状态（暂存 / 提交 / Diff） | 分支管理 |
| --- | --- |
| ![文件状态](docs/screenshots/file-status.png) | ![分支](docs/screenshots/branches.png) |

| 深色主题 | 合并对话框 |
| --- | --- |
| ![深色主题](docs/screenshots/dark.png) | ![合并](docs/screenshots/merge.png) |

| 克隆仓库 | 推送 |
| --- | --- |
| ![克隆](docs/screenshots/clone.png) | ![推送](docs/screenshots/push.png) |

| 设置（常规） | 关于 |
| --- | --- |
| ![设置](docs/screenshots/settings.png) | ![关于](docs/screenshots/about.png) |

| 外观主题（浅色 / 深色 / 跟随系统） | SSH 设置（本机密钥回显与真实认证测试） |
| --- | --- |
| ![外观](docs/screenshots/settings-appearance.png) | ![SSH 设置](docs/screenshots/settings-ssh.png) |

| 安装向导（自动检测已有安装） | 安装完成 |
| --- | --- |
| ![安装向导](docs/screenshots/installer.png) | ![安装完成](docs/screenshots/installer_done.png) |

| 卸载向导 | 卸载完成 |
| --- | --- |
| ![卸载向导](docs/screenshots/uninstaller.png) | ![卸载完成](docs/screenshots/uninstaller_done.png) |

更多截图见 [docs/screenshots](docs/screenshots/)：`tags.png`、`remotes.png`、`stashes.png`、`search.png`、`confirm-discard.png`、`welcome.png`、`welcome-empty.png`。

## 安装与运行

### 使用安装包（推荐）

GitHub Releases 发布页：<https://github.com/Johnny5826/RuTree/releases/tag/v0.1.0>（附带 `SHA256SUMS.txt`）。

| 平台 | 架构 | 安装包 |
| --- | --- | --- |
| Windows | x64（64 位 Intel/AMD） | `RuTree-Setup-0.1.0-windows-x64.exe` |
| Windows | x86（32 位） | `RuTree-Setup-0.1.0-windows-x86.exe` |
| Windows | arm64（Windows on ARM） | `RuTree-Setup-0.1.0-windows-arm64.exe` |
| macOS | x64（Intel，即 x86 环境） | `RuTree-0.1.0-macos-x64.dmg` |
| macOS | arm64（Apple Silicon） | `RuTree-0.1.0-macos-arm64.dmg` |

> macOS 32 位 x86（i386）不受支持：现代 macOS 已移除 32 位应用运行环境，Rust 也不再提供 32 位 Apple 目标；Intel Mac 请使用 `macos-x64`（x86_64）安装包。

#### Windows 安装包

本地构建的 Windows x64 单文件安装包位于 `dist\RuTree-Setup-0.1.0.exe`；发布页按架构提供 `-windows-x64` / `-windows-x86` / `-windows-arm64` 三个独立安装器（安装器与内嵌的客户端、卸载器架构一致）。

1. 双击运行 **RuTree 安装向导**，确认安装目录：安装器会读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree\InstallLocation` 与 `HKCU\Software\RuTree\InstallDir` 自动检测已有 RuTree 安装，若该目录仍含 `RuTree.exe`/`install.json` 则预填并提示「检测到已安装的 RuTree，将覆盖更新到此目录（书签、配置和用户数据保留）」，未检测到时默认 `%LOCALAPPDATA%\Programs\RuTree`（可点「选择路径」更换；命令行显式 `--dir` 优先于自动检测）。按需勾选「创建桌面快捷方式」「创建开始菜单快捷方式」「安装完成后运行 RuTree」，点击「开始安装」。
2. 安装完成后可在完成页勾选「运行 RuTree」并点击「完成」。安装范围是当前 Windows 用户（`HKCU`），无需管理员权限。安装包尚未进行代码签名，SmartScreen 可能提示未知发布者（选择「更多信息 → 仍要运行」）。
3. 卸载：在 Windows「设置 → 已安装的应用」中找到 **RuTree 0.1.0**，或运行安装目录中的 `uninstall.exe`；卸载向导默认保留用户数据（`%APPDATA%\RuTree` 中的书签、配置与窗口偏好），勾选「同时删除用户数据（书签、配置与窗口偏好）」或使用 `--purge-data` 才会清除。自行添加到安装目录的其他文件不会被删除。

安装目录包含：`RuTree.exe`、`uninstall.exe`、`install.json`（安装清单）、`README.md`、`docs/`（架构说明与全部界面截图）、`assets/`（字体与图标）、`licenses/`。安装后会写入 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree` 与 `HKCU\Software\RuTree`，支持通过 Windows 设置或命令行静默卸载。

#### macOS 安装包（DMG）

1. 根据 Mac 芯片选择 `RuTree-0.1.0-macos-arm64.dmg`（Apple Silicon，M1/M2/M3/M4…）或 `RuTree-0.1.0-macos-x64.dmg`（Intel Mac）。
2. 双击打开 DMG，将 **RuTree.app** 拖入 `Applications`（应用程序）文件夹，然后从启动台或应用程序目录打开。
3. 构建为 ad-hoc 签名且未经过 Apple 公证：首次打开如被 Gatekeeper 阻止，请右键 `RuTree.app` 选择「打开」并确认，或执行：
   ```bash
   xattr -dr com.apple.quarantine /Applications/RuTree.app
   ```
4. 配置位于 `~/Library/Application Support/RuTree/config.json`；`.app` 已内置字体与图标资源，SSH 使用系统 `/usr/bin/ssh` 与 `~/.ssh` 密钥/配置，需本机已安装 Git。卸载只需将 `RuTree.app` 移到废纸篓（可选删除上述配置目录）。

#### 安装器命令行

```
RuTree-Setup-0.1.0.exe [--silent] [--dir PATH] [--no-desktop] [--no-start-menu] [--run | --no-run]
RuTree-Setup-0.1.0.exe --uninstall [--silent] [--dir PATH] [--purge-data]
uninstall.exe [--silent] [--dir PATH] [--purge-data]
```

| 参数 | 作用 |
| --- | --- |
| `--silent` | 不显示向导；静默安装默认不启动应用 |
| `--dir PATH` | 指定安装目录（绝对路径；未指定时先自动沿用已检测到的已有 RuTree 安装目录，否则 `%LOCALAPPDATA%\Programs\RuTree`；支持 `%LOCALAPPDATA%` 等环境变量） |
| `--no-desktop`、`--no-start-menu` | 不创建桌面 / 开始菜单快捷方式 |
| `--run`、`--no-run` | 安装后启动或不启动 RuTree（静默模式默认不启动） |
| `--uninstall` | 切换到卸载模式（`uninstall.exe` 自动进入） |
| `--purge-data` | 仅用于卸载，同时删除用户数据目录 `%APPDATA%\RuTree` |
| `--help`、`--version` | 显示用法 / 版本并退出 |

PowerShell 中可用 `Start-Process` 等待安装器结束并读取退出码：

```powershell
(Start-Process '.\dist\RuTree-Setup-0.1.0.exe' -ArgumentList '--silent --dir "D:\Apps\RuTree" --no-desktop --no-run' -PassThru -Wait).ExitCode
(Start-Process 'D:\Apps\RuTree\uninstall.exe' -ArgumentList '--uninstall --silent --purge-data' -PassThru -Wait).ExitCode
```

### 直接运行（免安装发布版）

`dist\RuTree\RuTree.exe` 是已编译的 Windows x64 发布版（约 26 MB），把 `assets` 目录与可执行文件放在同一目录即可（`dist\RuTree\` 已包含）。也可以直接运行 Cargo 产物 `target\release\rutree.exe`（开发目录中会自动回退加载 `assets/fonts`）。

发布版为 Windows **GUI 子系统**程序：双击或从快捷方式启动时不会弹出命令行黑框；在终端中使用 `--help`、`--version`、`--demo` 等参数时仍能正常输出（自动附加到父控制台，重定向管道同样有效）。Debug 构建保留控制台子系统以便开发调试，测试不受影响。

系统要求：Windows 10/11（x64 / x86 / ARM64）或 macOS 12+（Intel x64 / Apple Silicon），已安装 Git（Windows 建议 **Git for Windows 2.40+**）。RuTree 会依次查找 `RUTREE_GIT` 环境变量、`PATH`、`C:\Program Files\Git\cmd\git.exe`、`E:\Git\bin\git.exe`、`%LOCALAPPDATA%\Programs\Git\cmd\git.exe` 等位置，也可以在「设置 → Git」中指定 `git.exe` 路径（macOS 使用系统 `/usr/bin/git` 或 `PATH` 中的 `git`）。SSH 远程默认使用 OpenSSH：Windows 自动检测 `RUTREE_SSH`、`PATH` 中的 `ssh.exe`、`C:\Windows\System32\OpenSSH\ssh.exe` 以及 Git for Windows 的 `usr\bin\ssh.exe`；macOS 使用 `PATH` 中的 `ssh` 与 `/usr/bin/ssh`；可在「设置 → SSH」中指定私钥、配置文件或切换到 PuTTY/Plink。

### 从源码构建

环境：Rust 1.85+（本项目在 `rustc 1.101.0`、`x86_64-pc-windows-gnu` 工具链验证）、`gcc`（w64devkit 或 MinGW）或 MSVC Build Tools、Git；macOS 需要 Xcode Command Line Tools（`xcrun metal` 编译 Metal 着色器）。Windows 上 GPUI 使用预编译着色器（仓库已包含 `third_party/gpui-shaders`，由 `.cargo/config.toml` 的 `GPUI_SHADERS_DIR` 指向）。

Windows 多架构构建（x64 / x86 / arm64）：

```powershell
rustup target add i686-pc-windows-msvc aarch64-pc-windows-msvc
# x64（默认宿主 MSVC 工具链）
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build_release.ps1 -SkipTests
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build_installer.ps1 -SkipClientBuild -Triple x86_64-pc-windows-msvc -OutputName "RuTree-Setup-0.1.0-windows-x64.exe"
# x86 与 arm64：build_release.ps1 / build_installer.ps1 传入对应 -Triple 与 -OutputName
```

macOS 构建（`.app` + DMG，可在同一台 Mac 上构建两个架构）：

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash scripts/build_macos.sh        # 产物：dist/macos/RuTree-0.1.0-macos-arm64.dmg 与 -x64.dmg
bash scripts/build_macos.sh aarch64-apple-darwin arm64   # 仅构建单个架构
```

`scripts/build_macos.sh` 生成 `RuTree.app`（`Contents/MacOS/RuTree`、`Contents/Resources/assets`、`RuTree.icns`、`Info.plist`），进行 ad-hoc 签名（`codesign --sign -`），并以 `hdiutil` 打包为压缩 DMG（内含 `Applications` 链接）。

发布流水线：`.github/workflows/release.yml` 在推送 `v*` 标签（或手动 `workflow_dispatch`）时触发——`windows-latest` 构建 Windows x64 与 x86、`windows-11-arm` 原生构建 Windows arm64、`macos-15-intel` 原生构建 macOS x64 并交叉构建 macOS arm64，随后汇总校验和（`SHA256SUMS.txt`）并通过 GitHub CLI 自动创建/更新 GitHub Release。无 Apple Developer ID 与 Windows 代码签名证书，因此产物均未签名/未公证。

本地单架构开发构建（Windows x64）：

```powershell
Set-Location F:\WorkSpace\RuTree
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\tools\w64devkit\w64devkit\bin;E:\Git\bin;" + $env:Path
cargo build --release -p rt-app
# 产物：target\release\rutree.exe（或指定 CARGO_TARGET_DIR）
```

也可以运行 `.\scripts\build_release.ps1` 一键构建、运行测试并生成 `dist\RuTree\` 免安装发布目录。重新生成应用图标可运行 `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\make_icon.ps1`（仅使用 System.Drawing 原创绘制蓝底白色分叉树标志，不依赖外部素材）。

构建 Windows 安装器：

```powershell
Set-Location F:\WorkSpace\RuTree
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build_installer.ps1
# 产物：dist\RuTree-Setup-0.1.0.exe（暂存负载位于 dist\payload\，供测试脚本比对）
```

`build_installer.ps1` 会构建 release 版 `rt-app`，将 `RuTree.exe`、`README.md`、`docs/`（架构与截图）、`assets/`、`licenses/` 暂存到 `dist\payload\`，再通过 `RT_SETUP_PAYLOAD_DIR` 让 `rt-setup` 的 `build.rs` 把负载用 Deflate 压缩嵌入安装器，最后核对客户端与安装器的 `ProductName`（`RuTree`）与版本（`0.1.0`）并输出到 `dist\RuTree-Setup-0.1.0.exe`。

安装器端到端验证脚本（可选，需当前 Windows 账户没有真实 RuTree 安装；会在临时目录执行静默安装/启动/卸载并核对 HKCU 与快捷方式，结束后自动清理）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\test_installer.ps1
```

### 启动参数

```
rutree [--data-dir DIR] [--repo PATH] [--demo] [--demo-view PAGE] [--help] [--version]
```

| 参数 | 说明 |
| --- | --- |
| `--data-dir DIR` | 配置目录（默认 `%APPDATA%\RuTree`），`config.json` 保存书签与界面偏好 |
| `--repo PATH` | 启动时打开该 Git 仓库并加入书签 |
| `--demo` | 在隔离数据目录中创建演示仓库并打开；未显式指定 `--data-dir` 时使用 `%TEMP%\rutree-demo-<pid>`，不会读写真实用户配置 |
| `--demo-view PAGE` | 自动启用 `--demo` 并定位页面/对话框：`welcome`、`history`、`file-status`、`branches`、`tags`、`remotes`、`stashes`、`search`、`settings`、`about`、`shortcuts`、`add-repo`、`clone`、`new-repo`、`create-branch`、`merge`、`rebase`、`stash`、`tag`、`push`、`pull`、`fetch`、`reset`、`confirm-discard` |
| `--help` / `-h` | 中文用法说明 |
| `--version` / `-V` | 输出 `RuTree 0.1.0` |

未知参数、缺失值或未知演示页面会向 stderr 输出中文错误并以退出码 2 结束。

### 演示仓库

`--demo` 通过 `rt_core::Git::create_demo_repo` 在隔离目录创建真实 Git 仓库，包含：

- 24 个确定性提交（作者/提交者时间固定在 2024-01，多作者：张伟、Alice Smith、李明、陈晨、Bob Jones）；
- 本地分支 `main`、`develop`、`feature/graph-lanes`、`feature/diff-viewer`，两次 `--no-ff` 合并；
- 轻量标签 `v0.1.0` 与附注标签 `v0.2.0`；
- 同级 bare 远程 `origin`（已推送 `main`、`develop` 与标签），随后 `main` 领先 1 个本地提交（`↑1 ↓0`）；
- 1 条 stash（`demo stash`）；
- 工作区：2 个已暂存新增文件、2 个未暂存修改文件、1 个未跟踪文件（`scratch.txt`）。

演示仓库可以反复重建（仅当目录含 `.rutree-demo` 标记时才会删除重建，不会碰其它非空目录）。

## 快捷键

| 操作 | 快捷键 |
| --- | --- |
| 刷新仓库 | `F5` |
| 添加仓库 | `Ctrl+O` |
| 克隆仓库 | `Ctrl+Shift+O` |
| 新建仓库 | `Ctrl+N` |
| 新建分支 | `Ctrl+B` |
| 设置 | `Ctrl+,` |
| 切换标签页（历史→搜索） | `Ctrl+1` … `Ctrl+7` |
| 聚焦当前筛选/搜索框 | `Ctrl+F` |
| 提交更改（文件状态页） | `Ctrl+Enter` |
| 上一条/下一条提交 | `↑` / `↓`（焦点不在输入框时） |
| 表单字段切换 | `Tab` / `Shift+Tab` |
| 提交表单 / 执行搜索 | `Enter` |
| 关闭浮层/对话框，清除筛选或 revision | `Esc` |
| 退出 | `Ctrl+Q` |

顶部菜单栏仅保留无法从下方区域直接触发的入口（文件/视图/帮助）；分支、标签、远程、储藏、合并、变基、重置、复制、终端、资源管理器、刷新、设置等操作均在工具栏、标签页工具条、历史详情按钮与右键菜单中提供，不再在菜单栏重复。

## 项目结构

```
RuTree/
├─ Cargo.toml / Cargo.lock          Rust workspace（rt-core、rt-app、rt-ui-kit、rt-setup）
├─ .cargo/config.toml               GPUI_SHADERS_DIR 指向 third_party/gpui-shaders
├─ .github/workflows/release.yml    tag 触发：Windows x86/x64/arm64 + macOS x64/arm64 构建与 GitHub Release 发布
├─ .gitattributes                   强制 .sh / workflow 使用 LF
├─ crates/
│  ├─ rt-core/                      纯 Rust Git 引擎（无 GPUI 依赖，调用本机 git CLI）
│  │  ├─ src/{lib,model,process,diff,config,ssh,demo}.rs
│  │  └─ tests/{core,extended}.rs
│  ├─ rt-app/                       GPUI 0.3 桌面界面（二进制名 rutree）
│  │  ├─ build.rs                   Windows 图标与版本资源（winresource）
│  │  └─ src/{main,app,cli,model,repository,ops,commands,forms,dialogs,layout,menus,sidebar,history,diff_view,changes,lists,icons,input,theme,widgets,tests}.rs
│  ├─ rt-ui-kit/                    安装器共用的 GPUI 文本输入与调色板（输入法安全）
│  └─ rt-setup/                     Windows 安装/卸载器（GPUI 向导 + 静默 CLI + 压缩负载）
│     ├─ build.rs                   负载打包/嵌入与版本资源
│     └─ src/{main,options,payload,engine,integration,gui}.rs、{shortcuts,cleanup}.ps1
├─ assets/{fonts,images}/           JetBrains Mono 字体、原创 logo.png/logo.ico
├─ docs/{CORE_API.md,PRODUCT_SPEC.md,ARCHITECTURE.md,screenshots}/ 
├─ scripts/{make_icon.ps1,build_release.ps1,build_installer.ps1,build_macos.sh,test_installer.ps1,windows_resource.rs}
├─ third_party/gpui-shaders/        GPUI Direct3D 着色器
├─ dist/RuTree/                     免安装发布目录（RuTree.exe + assets + docs + licenses）
├─ dist/RuTree-Setup-0.1.0.exe      Windows 安装器（内嵌压缩负载、卸载器与图标）
└─ dist/payload/                    安装器暂存负载（仅供构建/测试核对）
```

- 核心引擎：`docs/CORE_API.md`
- 界面规格：`docs/PRODUCT_SPEC.md`
- 架构说明：`docs/ARCHITECTURE.md`
- 开发与验证记录：[`crates/rt-core/WORKLOG.md`](crates/rt-core/WORKLOG.md)、[`crates/rt-app/WORKLOG.md`](crates/rt-app/WORKLOG.md)、[`crates/rt-setup/WORKLOG.md`](crates/rt-setup/WORKLOG.md)

## 测试与验证

在项目根目录执行（示例使用本机 GNU 工具链与已预热的 target 目录）：

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\tools\w64devkit\w64devkit\bin;E:\Git\bin;" + $env:Path
$env:CARGO_TARGET_DIR = 'F:\WorkSpace\RuTree\crates\rt-app\target'
cargo test --workspace --offline
cargo clippy --workspace --all-targets --offline -- -D warnings
cargo fmt --all -- --check
cargo build -p rt-app --release --offline
```

当前结果：

- **101 个自动化测试全部通过**：`rt-core` 37 个（diff 解析 4 个 + SSH 配置/参数转义/`~` 展开/错误处理/配置往返/本机密钥扫描/远程 URL 主机解析/认证输出判定/认证探针参数 10 个单元测试 + 6 个 `tests/core.rs` + 17 个 `tests/extended.rs`，使用 `tempfile` 创建真实 Git 仓库与 bare 远程，不联网、不依赖全局 git 配置），`rt-app` 39 个（参数解析、页面枚举、菜单栏合并为文件/视图/帮助、校验、过滤、提交图几何、文件状态排序/筛选/分组、标签栏折叠溢出、历史默认分支、「跟随系统」主题解析、输入法/UTF-8、配置往返、demo 隔离等），`rt-setup` 20 个（安装参数、路径校验、已有安装目录选择、负载打包/解压与安全校验、清单防篡改、卸载注册表值、快捷方式脚本注入防护、向导关闭/启动逻辑），`rt-ui-kit` 5 个（文本输入 UTF-8/IME 与图标缓存）。
- `cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo fmt --all -- --check` 均通过。
- 发布构建产物 `rutree.exe` 约 26.5 MB，已嵌入原创图标与版本信息（ProductName `RuTree`、FileDescription `RuTree Git 客户端`、CompanyName `OPC`、版本 `0.1.0`）。
- 使用 `crates/rt-app/tools/check-window.ps1` 在 125% DPI 的真实窗口中对全部 24 个演示页面/对话框截图检查，进程正常退出（退出码 0、stderr 为空、无 panic、未写入真实 `%APPDATA%`）。
- 通过真实鼠标/键盘消息在隔离演示仓库验证：暂存并提交（生成真实提交并选中新 HEAD）、选择提交查看 diff、切换标签页、文件菜单打开设置、取消勾选后点击创建分支、勾选后回车创建并检出分支、储藏更改（含未跟踪文件）、创建附注标签、推送到 bare 远程、设置页切换深色主题并保存，操作后均用 `git` 校验仓库状态；标题栏最小化/最大化/还原/关闭经真实 OS 鼠标输入验证。
- **本轮新增验证**：在隔离演示仓库中通过真实鼠标点击设置 → 外观切换为「跟随系统」并保存，`config.json` 写入 `"theme": "system"`，应用按当前 Windows `AppsUseLightTheme=1` 解析为浅色且其余设置正常保存；设置 → SSH 页面点击「测试 SSH」返回 `SSH 就绪 · OpenSSH_for_Windows_9.5p2, LibreSSL 3.8.2 — C:\Windows\System32\OpenSSH\ssh.exe`，切换到 PuTTY/Plink 时字段正确切换；另以 `Git::apply_ssh(SshConfig::default())` 生成 `GIT_SSH_COMMAND="'C:/Windows/System32/OpenSSH/ssh.exe' -o BatchMode=yes -o StrictHostKeyChecking=accept-new"` 并真实 `git clone git@github.com:Johnny5826/RuTree.git` 成功（临时测试，不留在仓库中）。系统深色分支由 `Palette::resolve_dark_with(System, true/false)` 单元测试覆盖（未改动用户系统主题设置）。
- **SSH 本机回显与真实认证验证**：打开设置 → SSH 时自动回显本机 OpenSSH 路径 `C:\Windows\System32\OpenSSH\ssh.exe`、私钥 `C:\Users\Admin\.ssh\id_ed25519`（并显示「本机检测到密钥：id_ed25519」芯片；本机无 `~/.ssh/config`，该字段保持可选留空）；点击「测试 SSH」真实连接 `git@github.com` 并显示 `SSH 认证成功 · github.com：Hi Johnny5826! You've successfully authenticated, but GitHub does not provide shell access. · OpenSSH_for_Windows_9.5p2, LibreSSL 3.8.2`；保存后 `config.json` 持久化 `openssh_path` 与 `private_key`。另用临时集成测试验证同一 `test_auth` 对错误私钥返回失败（`Permission denied (publickey)`），证明并非固定成功提示；验证后已删除临时测试文件。
- **菜单栏精简验证**：顶部菜单栏由 10 项合并为 3 项「文件 / 视图 / 帮助」——文件：添加/克隆/新建仓库与退出；视图：显示侧边栏、显示提交图、浅色/深色/跟随系统、重置布局；帮助：关于与快捷键一览。已核对原菜单中的刷新/设置/终端/资源管理器/拉取/推送/获取/储藏/分支/合并/变基/标签/远程/复制/重置/继续/中止/标签切换/Diff 换行/最小化/关闭均可在工具栏、标签页工具条、历史详情、Diff 工具条、标签栏状态按钮或右键菜单中直接触发；全部 18 张界面截图已用最终 release 版重拍。
- **跨平台构建与 Release 发布**（GitHub Actions run `52754562897`，标签 `v0.1.0`）：4 个构建任务全部成功——Windows x64 / x86（`windows-latest`，MSVC）与 Windows arm64（`windows-11-arm` 原生 ARM64）各自构建客户端、`rt-setup` 安装器并嵌入同架构客户端负载；macOS 任务在 `macos-15-intel` 上原生构建 x64 并交叉构建 arm64（`aarch64-apple-darwin`），生成两个 `RuTree.app`（Info.plist、icns、ad-hoc 签名）与 DMG。Release 任务自动生成 `SHA256SUMS.txt` 与中文发布说明并创建 GitHub Release：<https://github.com/Johnny5826/RuTree/releases/tag/v0.1.0>，包含 `windows-x64.exe`（24,294,400 字节）、`windows-x86.exe`（21,715,456 字节）、`windows-arm64.exe`（21,540,864 字节）、`macos-x64.dmg`（5,708,417 字节）、`macos-arm64.dmg`（5,333,704 字节）与 `SHA256SUMS.txt`；已下载校验两个 DMG 的 SHA256 与 Release 说明一致且为 UDIF（`koly`）格式；三个 Windows 安装器的 SHA256 与 GitHub Release 资产摘要（`sha256:`）逐一匹配 `SHA256SUMS.txt`。macOS 产物已通过编译、签名、打包与结构校验，但未在真实 Mac 桌面上启动做界面回归。
- **macOS 适配改动**：启用 `gpui_platform` 的 `font-kit` 特性（否则 macOS 不渲染文字），平台字体（PingFang SC / Menlo）、`AppleInterfaceStyle` 跟随系统主题、`.app/Contents/Resources/assets/fonts` 字体查找、macOS 原生红绿灯窗口按钮并隐藏自绘 Windows 按钮（标题栏空白区与品牌区通过 `start_window_move` 拖动）、`open -a Terminal` 打开终端。
- **安装器实测**（`scripts\test_installer.ps1`，真实临时安装目录与当前用户 HKCU/桌面/开始菜单）：静默安装/静默卸载、含空格/撇号/&/中文的安装路径、安装后 demo 客户端窗口存活与隔离数据目录、快捷方式目标/工作目录/图标/描述、`HKCU\Software\RuTree` 与卸载键 11 个值及类型、重装保留用户文件、篡改 `install.json` 被拒绝且不删文件、`--purge-data` 仅清理隔离数据目录；另用真实鼠标点击完成 GUI 向导「开始安装 → 完成」与卸载向导「卸载 → 完成」，卸载后目录、快捷方式与注册表项全部清除，stderr 为空、退出码 0。
- **安装器自动检测实测**：本机存在真实安装（`D:\RuTree`，注册表 `InstallLocation`/`InstallDir` 均指向该目录）；新构建的 `RuTree-Setup-0.1.0.exe` 不传 `--dir` 启动后，向导自动预填 `D:\RuTree` 并显示「检测到已安装的 RuTree，将覆盖更新到此目录（书签、配置和用户数据保留）」提示（见 `docs/screenshots/installer.png`）。未点击安装，未覆盖现有真实安装。

## 与 SourceTree 的对应与已知限制

RuTree 复刻的是 SourceTree 桌面端（Windows/macOS 3.x 经典浅色布局）的**交互结构与视觉语言**：菜单与工具栏图标布局、书签/分支/标签侧栏、提交图 + 历史表 + 详情/文件/Diff 分栏、文件状态暂存提交、分支/标签/远程/储藏页面、以及克隆/合并/推送/设置等对话框；同时使用原创名称、标志、SVG 图标、调色板与中文文案，**未使用 Atlassian/SourceTree 的任何图片、字体、代码或商标素材**，因此不是 Atlassian 产品的官方移植。

有意简化或未覆盖的能力：

- 提交说明/描述为单行输入（不提供多行编辑框）；Diff 为统一视图，无语法高亮与并排（side-by-side）模式；不提供逐词/逐块暂存。
- 冲突解决支持查看工作区冲突标记、标记已解决、继续/中止合并、变基、拣选，不提供逐块「采用我方/对方」或三方合并编辑器。
- 历史默认最多加载 1000 条提交（界面底部提示），搜索与筛选在该范围内工作；不加载仓库子模块内容（克隆时可选 `--recurse-submodules`）。
- 认证完全交给本机 Git（凭据管理器）与所选 SSH 客户端：HTTPS 走 Git 凭据管理器；SSH 通过「设置 → SSH」配置 OpenSSH（推荐）或 PuTTY/Plink，并以非交互模式（OpenSSH `BatchMode=yes`，Plink `-batch`）运行。RuTree 不弹出用户名/密码/私钥口令输入框，也不会在非交互环境中挂起等待凭据；受口令保护的 OpenSSH 私钥请先加载到 ssh-agent（如 Windows `ssh-agent` 服务 + `ssh-add`），Plink 使用 Pageant 或指定 `.ppk`。首次连接未知主机默认使用 `StrictHostKeyChecking=accept-new`（可在 SSH 设置中关闭后自行维护 `known_hosts`）。「测试 SSH」会实际向 `git@<host>` 发起一次非交互认证（默认当前仓库 SSH 远程主机，否则 `github.com`），需要网络可达；GitHub 的 `ssh -T` 在认证成功时退出码为 1，RuTree 依据服务器返回的认证成功文本判定成功，否则显示真实错误输出。
- 资源管理器与终端通过系统 `explorer.exe` / 新 `cmd.exe` 窗口在仓库目录打开；未实现内置终端、Git Flow、仓库组/工作树管理、交互式变基、提交签名界面。
- 安装器仅支持当前 Windows 用户（`HKCU`、`%LOCALAPPDATA%`），不提供管理员/全机安装、按组件选择或自动更新（重新运行安装包会自动检测已有安装目录并原地覆盖升级，保留用户数据）；安装器与客户端均未进行 Authenticode 代码签名，SmartScreen 可能提示未知发布者。
- macOS 版为同一套 Rust + GPUI 代码的 DMG 分发（`RuTree.app` 拖入 Applications），未做 Developer ID 签名与 Apple 公证，首次启动可能需要在 Gatekeeper 中右键「打开」或移除 quarantine 属性；菜单栏仍为应用内自绘（未接入 macOS 全局系统菜单栏），窗口控制使用原生交通灯按钮。macOS 仅支持 64 位（Intel x64 与 Apple Silicon arm64），不提供 32 位 x86 构建。
- 窗口 Chromium/WebView 类功能（Atlassian 账号、Bitbucket/GitHub 集成、Remote 仓库托管浏览）不在范围内。
