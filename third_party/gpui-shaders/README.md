# GPUI 0.3.0 的 Windows D3D11 着色器

本目录的 16 个 DXBC 文件由 [GPUI](https://github.com/zed-industries/gpui/tree/531fd5df2f7fb9c6f8406f885c5254dfa5755ba9/crates/gpui_renderer_d3d11) 的 `gpui_renderer_d3d11 0.3.0` 发布包中未修改的 `src/shaders.hlsl` 编译而成。版权归 Zed Industries, Inc. 所有，按 [Apache-2.0](LICENSE-APACHE) 分发。HLSL 源文件的 SHA256 为 `2AD091DC17A94084F160656F1BEDD7FB76DBE0691E6A2908BD952CD94695B8E2`。

仓库根目录的 `.cargo/config.toml` 将 `GPUI_SHADERS_DIR` 指向此处。从仓库根目录或其子目录运行 Cargo 时，渲染器的构建脚本会把这些文件复制到 `OUT_DIR`。debug 和 release 共用优化版本，均无需为着色器安装 Windows SDK。已有的同名环境变量优先。更新渲染器时请同时核对上游 `build.rs` 中的模块名、入口、目标配置和 HLSL 源码。

## 重新生成

仅重建着色器需要 Windows SDK 的 `fxc.exe`。在仓库根目录用 PowerShell 执行以下命令。示例使用 Windows SDK 10.0.26100.0 的 x64 编译器和与上游 release 构建一致的 `/O3` 参数。Cargo 元数据用于定位当前锁定版本的源码，兼容不同的镜像和 Cargo 缓存位置。

```powershell
$ErrorActionPreference = 'Stop'
$fxc = "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.0.26100.0\x64\fxc.exe"
$metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-gnu | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
$crate = $metadata.packages | Where-Object { $_.name -eq 'gpui_renderer_d3d11' -and $_.version -eq '0.3.0' }
$source = Join-Path (Split-Path -Parent $crate.manifest_path) 'src\shaders.hlsl'
$dest = Join-Path (Get-Location) 'third_party\gpui-shaders'
foreach ($module in 'quad','opaque_quad','shadow','path_tile','underline','monochrome_sprite','subpixel_sprite','polychrome_sprite') {
    foreach ($stage in 'vs','ps') {
        $entry = if ($stage -eq 'vs') { "${module}_vertex" } else { "${module}_fragment" }
        $file = Join-Path $dest "${module}_$stage.cso"
        & $fxc /nologo /T "${stage}_4_1" /E $entry /Fo $file /O3 $source
        if ($LASTEXITCODE) { throw "fxc failed for $entry" }
    }
}
```

上游 `quad` 和 `path_tile` 的编译可能产生关于 `pow` 负底数的 X3571 警告。请确认编译器退出码为 0，生成的文件均非空。
