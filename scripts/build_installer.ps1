# Builds the RuTree Windows installer (dist\RuTree-Setup-<version>.exe).
# The installer embeds a compressed payload of the release client, assets and docs.
[CmdletBinding()]
param(
    [switch]$SkipClientBuild,
    [string]$TargetDir = '',
    [string]$Triple = '',
    [string]$OutputName = ''
)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT') { throw 'The Windows installer must be built on Windows.' }
$root = Split-Path -Parent $PSScriptRoot
$oldPath = $env:Path
$oldTarget = $env:CARGO_TARGET_DIR
$oldPayload = $env:RT_SETUP_PAYLOAD_DIR
Push-Location -LiteralPath $root
try {
    $env:Path = "$env:USERPROFILE\.cargo\bin;C:\tools\w64devkit\w64devkit\bin;E:\Git\bin;" + $env:Path
    if (-not $TargetDir) {
        $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'crates\rt-app\target' }
    }
    $env:CARGO_TARGET_DIR = $TargetDir
    $target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($env:CARGO_TARGET_DIR)
    $shaders = if ($env:GPUI_SHADERS_DIR) { $env:GPUI_SHADERS_DIR } else { Join-Path $root 'third_party\gpui-shaders' }
    foreach ($module in 'quad','opaque_quad','shadow','path_tile','underline','monochrome_sprite','subpixel_sprite','polychrome_sprite') {
        foreach ($stage in 'vs','ps') {
            $file = Join-Path $shaders "$($module)_$stage.cso"
            if (-not (Test-Path -LiteralPath $file -PathType Leaf) -or (Get-Item -LiteralPath $file).Length -eq 0) {
                throw "Missing or empty shader $file. See third_party/gpui-shaders/README.md."
            }
        }
    }
    if (-not (Test-Path -LiteralPath 'assets\images\logo.ico' -PathType Leaf)) {
        & (Join-Path $PSScriptRoot 'make_icon.ps1')
    }
    $cargoTargetArgs = @()
    if ($Triple) { $cargoTargetArgs = @('--target', $Triple) }
    $releaseDir = if ($Triple) { Join-Path $Triple 'release' } else { 'release' }
    if (-not $SkipClientBuild) {
        & cargo build --release -p rt-app --locked @cargoTargetArgs
        if ($LASTEXITCODE -ne 0) { throw "rt-app release build failed ($LASTEXITCODE)" }
    }

    $client = Get-Item -LiteralPath (Join-Path (Join-Path $target $releaseDir) 'rutree.exe')
    if ($client.VersionInfo.ProductName -cne 'RuTree') {
        throw 'Rebuild the RuTree client before building the installer.'
    }
    $dist = Join-Path $root 'dist'
    $payload = Join-Path $dist 'payload'
    foreach ($path in $dist, $payload, (Join-Path $root 'assets')) {
        if ((Test-Path -LiteralPath $path) -and
            ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw "Refusing redirected directory $path"
        }
    }
    if (Get-ChildItem -LiteralPath (Join-Path $root 'assets') -Recurse -Force -Attributes ReparsePoint) {
        throw 'Assets contain a reparse point.'
    }
    if (Test-Path -LiteralPath $payload) {
        $actual = (Resolve-Path -LiteralPath $payload).ProviderPath
        if ($actual -ne [IO.Path]::GetFullPath((Join-Path $root 'dist\payload'))) {
            throw "Unexpected staging location $actual"
        }
        if (Get-ChildItem -LiteralPath $actual -Recurse -Force -Attributes ReparsePoint) {
            throw 'Staging directory contains a reparse point.'
        }
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
    [void][IO.Directory]::CreateDirectory($payload)
    [void][IO.Directory]::CreateDirectory((Join-Path $payload 'docs\screenshots'))
    [void][IO.Directory]::CreateDirectory((Join-Path $payload 'licenses'))
    Copy-Item -LiteralPath $client.FullName -Destination (Join-Path $payload 'RuTree.exe')
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $payload
    Copy-Item -LiteralPath (Join-Path $root 'assets') -Destination $payload -Recurse
    Copy-Item -LiteralPath (Join-Path $root 'docs\ARCHITECTURE.md') -Destination (Join-Path $payload 'docs\ARCHITECTURE.md')
    Copy-Item -Path (Join-Path $root 'docs\screenshots\*.png') -Destination (Join-Path $payload 'docs\screenshots')
    Copy-Item -LiteralPath (Join-Path $root 'third_party\gpui-shaders\LICENSE-APACHE') -Destination (Join-Path $payload 'licenses\GPUI-APACHE')
    Copy-Item -LiteralPath (Join-Path $root 'crates\rt-app\LICENSE-GPUI-APACHE') -Destination (Join-Path $payload 'licenses\GPUI-EXAMPLE-APACHE')
    $env:RT_SETUP_PAYLOAD_DIR = $payload
    & cargo build --release -p rt-setup --locked @cargoTargetArgs
    if ($LASTEXITCODE -ne 0) { throw "rt-setup build failed ($LASTEXITCODE)" }

    $binary = Get-Item -LiteralPath (Join-Path (Join-Path $target $releaseDir) 'rt-setup.exe')
    $normalizeVersion = {
        param([string]$value)
        if ($value -match '^(\d+\.\d+\.\d+)') { $Matches[1] } else { $value }
    }
    $version = & $normalizeVersion $binary.VersionInfo.ProductVersion
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Missing installer version resource.' }
    if ($binary.VersionInfo.ProductName -cne 'RuTree' -or
        $version -ne (& $normalizeVersion $client.VersionInfo.ProductVersion)) {
        throw 'Installer and client product name or version mismatch.'
    }
    if (-not $OutputName) { $OutputName = "RuTree-Setup-$version.exe" }
    if ($OutputName -match '[\\/:*?"<>|]') { throw 'Invalid output file name.' }
    $output = Join-Path $dist $OutputName
    Copy-Item -LiteralPath $binary.FullName -Destination $output -Force
    $count = (Get-ChildItem -LiteralPath $payload -Recurse -File).Count
    Write-Output "Payload $count files, $((Get-ChildItem -LiteralPath $payload -Recurse -File | Measure-Object Length -Sum).Sum) bytes"
    Write-Output "Setup   $output"
    Write-Output "Bytes   $((Get-Item -LiteralPath $output).Length)"
    Write-Output "SHA256  $((Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash)"
} finally {
    $env:Path = $oldPath
    $env:CARGO_TARGET_DIR = $oldTarget
    $env:RT_SETUP_PAYLOAD_DIR = $oldPayload
    Pop-Location
}
