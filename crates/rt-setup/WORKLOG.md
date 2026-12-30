# RuTree 安装器（rt-setup / rt-ui-kit）开发记录

## 模块职责

| 文件 | 职责 |
| --- | --- |
| `crates/rt-setup/src/options.rs` | 安装/卸载参数解析、帮助与版本、默认目录（`%LOCALAPPDATA%\Programs\RuTree`）、路径规范化与安全校验（盘符、保留名称、系统/用户根目录） |
| `crates/rt-setup/src/payload.rs` | 负载打包/解包共享格式（魔数 `RUTREEPAY1`，逐文件 Deflate 或原样存储，路径/重名/重解析/大小校验，100000 项 / 1 GiB 上限） |
| `crates/rt-setup/src/engine.rs` | 安装：校验目录 → 解压负载 → 写 `uninstall.exe` 与 `install.json` → 注册表与快捷方式；卸载：校验清单防篡改 → 删除主程序与清单文件 → 清理空目录 → 默认保留用户数据，`--purge-data` 才清理 `%APPDATA%\RuTree`（可用 `RUTREE_DATA_DIR` 覆盖并做安全校验）→ 移除快捷方式/注册表/清单，运行中的卸载器使用延迟清理脚本 |
| `crates/rt-setup/src/integration.rs` | 写入/读取/移除 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree`（11 个值）与 `HKCU\Software\RuTree\InstallDir`；通过隐藏 PowerShell 执行内嵌 `shortcuts.ps1` / `cleanup.ps1`（路径只经环境变量 `RT_*` 传入，不拼入脚本） |
| `crates/rt-setup/src/gui.rs` | GPUI 0.3 安装/卸载向导（610×440 逻辑像素）：选项 → 进度 → 完成/失败；路径输入与「选择路径」（rfd 异步文件夹对话框）、Tab 焦点循环、Enter/Esc；后台线程 + `mpsc` 通道 33ms 节流进度；完成页可勾选运行 RuTree（只消费一次）；原生标题栏 + 嵌入图标 |
| `crates/rt-setup/src/main.rs` | `windows_subsystem="windows"` 入口、GUI/静默分发、`AttachConsole` 输出、退出码 |
| `crates/rt-setup/build.rs` | 复用 `payload.rs` 编码器把 `RT_SETUP_PAYLOAD_DIR`（默认 `dist/payload`）打包为 `OUT_DIR/payload.bin` 并 `include_bytes!` 嵌入；为每个负载文件输出 `rerun-if-changed`；通过 `scripts/windows_resource.rs` 嵌入 `logo.ico` 与版本资源（ProductName `RuTree`、FileDescription `RuTree 安装程序`） |
| `src/shortcuts.ps1` / `src/cleanup.ps1` | 创建/移除桌面与开始菜单 `RuTree.lnk`（检查重解析点与已有快捷方式归属）；卸载器退出后删除 `uninstall.exe` 与空目录 |
| `crates/rt-ui-kit/` | 安装器共用 GPUI 文本输入（IME/UTF-8 安全，源自 GPUI 示例 / RuShell 适配）与 RuTree 调色板；含 Apache 许可文件 |
| `scripts/build_installer.ps1` | 构建 release 版 `rt-app` → 暂存 `dist/payload/`（`RuTree.exe`、`README.md`、`docs/`、`assets/`、`licenses/`）→ 设置 `RT_SETUP_PAYLOAD_DIR` 构建 `rt-setup` → 核对两端 ProductName/版本 → 输出 `dist/RuTree-Setup-0.1.0.exe` 与字节数/SHA256 |
| `scripts/test_installer.ps1` | 真实端到端安装/卸载测试（仅限未安装 RuTree 的 Windows 账户；使用临时目录，结束后清理） |

## 正式产物

- `dist\RuTree-Setup-0.1.0.exe`：**42,902,016 字节**，SHA256 `5A21AFE44FF3D51E9DC8BC524897CBBA690575D65E5406C57115D5548D6E126B`；负载 29 个文件、29,606,432 字节（含 `RuTree.exe` 26.4 MB，SHA256 `F7E507D6F81C5F59485D2311B4CA2B51C7519576E4BA90BD11009C9F2BCB6EBD`、README、docs/ARCHITECTURE 与 20 张截图、assets、licenses）。安装器内嵌与客户端相同的原创图标和版本资源（ProductName `RuTree`、FileVersion/ProductVersion `0.1.0`）。
- 说明：上表的 `scripts\test_installer.ps1` 三轮实测是在安装器引擎与负载结构相同的 `A2039E8F…` 构建上完成的；随后主程序先后修复单层标题栏、重排文件状态（提交）页、增加标签栏折叠与历史分支选择器、修复 release Console 黑框与 git 子进程控制台闪现并重新生成 `F94423C3…`、`B9582BBD…`、`3E3C3519…`、`72A127B9…`、`5A21AFE4…` 安装包（仅客户端 EXE、README 与截图更新，安装器代码未变）。重新运行 `test_installer.ps1` 时检测到本机已有真实安装（`D:\RuTree` 及 `D:\桌面\RuTree.lnk`、`HKCU\...\Uninstall\RuTree`），脚本按保护逻辑拒绝覆盖测试，故未再次执行安装/卸载，也未改动该真实安装。

## 验证记录（2026-12-30）

- `cargo test -p rt-setup --offline --locked`：20 通过、0 失败（options 4、payload 3、engine 3、integration 2、gui 8）。`rt-ui-kit` 5 通过（文本输入 4 + 图标缓存 1）。
- `cargo clippy -p rt-ui-kit -p rt-setup --all-targets --offline -- -D warnings` 与 `cargo fmt --all -- --check` 通过。
- 安装器 CLI：`--version` → `RuTree 0.1.0`；`--help` 输出中文用法（含 `--silent`、`--dir`、`--no-desktop`、`--no-start-menu`、`--run/--no-run`、`--uninstall`、`--purge-data`），退出码 0。
- GUI 向导（PrintWindow 截图 `docs/screenshots/installer.png`、`installer_done.png`、`uninstaller.png`、`uninstaller_done.png`，769×585，125% DPI，标题为「RuTree 安装向导」/「RuTree 卸载」）：用真实 OS 鼠标点击完成「开始安装 → 安装成功」，安装目录生成 `RuTree.exe`、`uninstall.exe`、`install.json` 等；点击「完成」退出后启动该目录 `uninstall.exe`，点击「卸载 → 卸载成功」，再点击「完成」退出（code 0、stderr 为空），随后安装目录、快捷方式与 `HKCU\...\Uninstall\RuTree` 全部清除。
- `scripts\test_installer.ps1` 三轮全部通过：
  - A 静默安装（无快捷方式）→ 校验 29 个负载文件、客户端/卸载器哈希、清单；启动安装后的 `RuTree.exe --demo --data-dir ...`，3.7 秒内窗口存活响应且生成隔离配置；`uninstall.exe --uninstall --silent` 后目录/HKCU 清除，隔离用户数据保留。
  - B 含空格/撇号/&/中文路径（`B's App & 测试`）完整集成：桌面 `RuTree.lnk` 与开始菜单 `RuTree\RuTree.lnk` 的目标/工作目录/图标/描述；`HKCU\Software\RuTree\InstallDir` 与卸载键 11 个值及类型（含 EstimatedSize、NoModify/NoRepair）；卸载后全部清除。
  - C 重装并添加未知用户文件 `assets\images\user file.txt` → 重装后保留；篡改 `install.json` 指向外部路径时卸载被拒绝且不删除任何文件；恢复后 `uninstall.exe --silent --purge-data` 删除程序与隔离数据目录、仅保留用户文件、真实 `%APPDATA%\RuTree` 未受影响、无 HKCU/快捷方式残留。
- 说明：安装器与客户端均未做 Authenticode 签名；SmartScreen 可能提示未知发布者。

## 已知限制

- 仅当前 Windows 用户安装（`HKCU` / `%LOCALAPPDATA%`），不支持管理员全机安装、按组件选择、旧版本数据迁移或自动更新。
- 安装器向导界面为中文、固定 610×440 逻辑像素；不提供多语言切换。
- 卸载器依赖 Windows PowerShell 5.1 执行内嵌的快捷方式与延迟清理脚本（系统自带组件）。

## 客户端 Console 黑框修复后的重新打包（2026-12-30 晚五）

- 主程序修复 release 的 Windows 子系统（Console → GUI）后重新构建安装包；安装器代码未变。
- 最新客户端 `dist\RuTree\RuTree.exe`：26.4 MB，SHA256 `402CED09A57EEC55A7DFD85DFB4C68FE5B302316CB47CC6878CA93D9949F7902`（PE Subsystem=2）。

## 客户端 git 子进程隐藏控制台后的重新打包（2026-12-30 晚六）

- 主程序修复 `rt-core` 启动 `git.exe` 时持续弹出黑色控制台窗口（增加 CREATE_NO_WINDOW）后重新构建安装包；安装器代码未变。
- 最新客户端 `dist\RuTree\RuTree.exe`：26.4 MB，SHA256 `F7E507D6F81C5F59485D2311B4CA2B51C7519576E4BA90BD11009C9F2BCB6EBD`；最新安装器 `dist\RuTree-Setup-0.1.0.exe`：42,902,016 字节，SHA256 `5A21AFE44FF3D51E9DC8BC524897CBBA690575D65E5406C57115D5548D6E126B`。
