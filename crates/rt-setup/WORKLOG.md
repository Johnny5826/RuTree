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

- `dist\RuTree-Setup-0.1.0.exe`：**42,883,584 字节**，SHA256 `D605CC5243D50DDC01E661F83284AED3ED32871BB61EC44A69AD15AD3D4F120D`；负载 29 个文件、29,586,921 字节（含 `RuTree.exe` 26.4 MB，SHA256 `39A531EF14C7FAD6E316D4C9E79EF3756FEF36FC900F177122240E478056BAF3`、README、docs/ARCHITECTURE 与 20 张截图、assets、licenses）。安装器内嵌与客户端相同的原创图标和版本资源（ProductName `RuTree`、FileVersion/ProductVersion `0.1.0`）。
- 说明：上表的 `scripts\test_installer.ps1` 三轮实测是在安装器引擎与负载结构相同的 `A2039E8F…` 构建上完成的；随后主程序先后修复单层标题栏、重排文件状态（提交）页、增加标签栏折叠与历史分支选择器、修复 release Console 黑框与 git 子进程控制台闪现、移除工具栏左侧仓库信息块并重新生成多版安装包（仅客户端 EXE、README 与截图更新，安装器代码未变）。重新运行 `test_installer.ps1` 时检测到本机已有真实安装（`D:\RuTree` 及 `D:\桌面\RuTree.lnk`、`HKCU\...\Uninstall\RuTree`），脚本按保护逻辑拒绝覆盖测试，故未再次执行安装/卸载，也未改动该真实安装。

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

## 安装器自动检测已安装的 RuTree 路径（2026-12-30 晚八）

- 需求：重新运行安装器时没有自动检测已安装的 RuTree 路径。
- `options.rs`：新增 `choose_install_dir(explicit, detected)`（显式 `--dir` → 检测到的已有安装 → `default_dir()`），帮助文本与 `--dir` 说明更新为「默认自动沿用已安装的 RuTree 目录，否则 `%LOCALAPPDATA%\Programs\RuTree`」；补单元测试（检测值优先、显式覆盖、回退默认）。
- `integration.rs`：新增 `detected_install()`：读取 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree\InstallLocation`，为空/缺失时回退 `HKCU\Software\RuTree\InstallDir`；经 `options::normalize` 规范化后仅当目录存在且包含 `RuTree.exe` 或 `install.json` 才返回，避免陈旧/无效注册表路径被预填。
- `engine.rs::directory`：非卸载且未显式 `--dir` 时返回 `choose_install_dir(None, detected_install())`，GUI 向导与 `--silent` 安装均生效；显式 `--dir` 仍最优先；卸载流程保持「当前 exe 所在目录 → 注册表 → 默认目录」。
- `gui.rs`：`WizardApp` 记录检测结果，仅当输入目录规范化后仍等于检测目录时在路径下方显示蓝色提示「检测到已安装的 RuTree，将覆盖更新到此目录（书签、配置和用户数据保留）。」，改选其他目录后提示消失；安装向导截图 `docs/screenshots/installer.png` 已更新。
- 验证：本机存在真实安装 `D:\RuTree`（`HKCU` 两处注册表值均指向它，目录含 `RuTree.exe`/`install.json`）；不传 `--dir` 启动最终 `dist\RuTree-Setup-0.1.0.exe`，向导自动预填 `D:\RuTree` 并显示检测提示（769×585 真实截图核对，未点击「开始安装」，未覆盖真实安装）。
- 最终产物（文档与截图更新后重新打包）：负载 31 文件、29,980,908 字节；`dist\RuTree-Setup-0.1.0.exe` 43,164,160 字节，SHA256 `47D6FECAF1FC93047793AB4C0D1D64937133EB49E08646CB06BCE994AC3F37CE`；客户端 `dist\RuTree\RuTree.exe` 26.5 MB，SHA256 `4181875C1FC663D7DFA2930D68A274B02A6BB6E4D9848BF82E1AC154E9655883`。工作区 96 测试、clippy、fmt 通过。

## SSH 回显/真实认证修复后的重新打包（2026-12-30 晚九）

- 安装器代码未变；重新打包包含更新后的 release 客户端与 `settings-ssh.png` 等文档截图。
- 负载 31 文件、30,048,992 字节；`dist\RuTree-Setup-0.1.0.exe` 43,195,392 字节，SHA256 `AA6B3A460004E22BF7CC1B45E1557F2B48750D4589D9FB944C2E7E9C899E53C6`；客户端 `dist\RuTree\RuTree.exe` 27,838,976 字节，SHA256 `6DA4FFDBCD6BA7773AD7927FF495392540D82262EA171960D87B5008ADC20CDD`。

## 菜单栏精简后的重新打包（2026-12-30 晚十）

- 安装器代码未变；重新打包包含 3 项精简菜单栏的 release 客户端与全部重拍后的 18 张界面截图（README 同步更新）。
- 负载 31 文件、30,088,637 字节；`dist\RuTree-Setup-0.1.0.exe` 43,147,264 字节，SHA256 `D6E4E546ACD8045F4DDAF7A6ACD82EF8B322E0F2CE49A95401ABF5D1888DA677`；客户端 `dist\RuTree\RuTree.exe` 27,835,392 字节，SHA256 `8A0264AE6BA90550FCBB485A0C79BD0108933C97B755A50F67155583B192CB4B`。

## 多架构安装器与 CI 发布（2026-12-30 晚十一）

- `scripts/build_installer.ps1` 增加 `-Triple` / `-OutputName`，支持按目标三元组编译 `rt-app` 与 `rt-setup` 并在 `target\<triple>\release\` 取产物；`build_release.ps1` 同步支持 `-Triple` 并去掉本地 release 构建的 `--offline`；版本资源比较兼容 MSVC 的 ProductVersion 格式。本机 Windows PowerShell 5.1 实测脚本参数正常（默认产物不变）。
- GitHub Actions `Release installers` 成功构建 Windows 三架构安装器：`RuTree-Setup-0.1.0-windows-x64.exe`、`-windows-x86.exe`（`windows-latest` + MSVC i686 交叉）、`-windows-arm64.exe`（`windows-11-arm` 原生 ARM64），并连同 macOS DMG 自动发布到 Release `v0.1.0`。安装器代码本身未改（仅构建脚本与发布流程变更）。
- 最终 Release 见 https://github.com/Johnny5826/RuTree/releases/tag/v0.1.0 ；资产校验和见 rt-app WORKLOG 与 `SHA256SUMS.txt`。
