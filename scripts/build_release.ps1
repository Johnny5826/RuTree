# Builds, tests and stages the RuTree release folder (dist\RuTree).
[CmdletBinding()]
param(
    [switch]$SkipTests,
    [string]$TargetDir = '',
    [string]$Triple = ''
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\tools\w64devkit\w64devkit\bin;E:\Git\bin;" + $env:Path
if (-not $TargetDir) {
    $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'crates\rt-app\target' }
}
$env:CARGO_TARGET_DIR = $TargetDir

if (-not $SkipTests) {
    Write-Host '== cargo fmt --all -- --check'
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { throw 'cargo fmt check failed' }
    Write-Host '== cargo clippy'
    cargo clippy --workspace --all-targets --offline -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw 'clippy failed' }
    Write-Host '== cargo test --workspace'
    cargo test --workspace --offline
    if ($LASTEXITCODE -ne 0) { throw 'tests failed' }
}

Write-Host '== cargo build -p rt-app --release'
$targetArgs = @()
if ($Triple) { $targetArgs = @('--target', $Triple) }
& cargo build -p rt-app --release --locked @targetArgs
if ($LASTEXITCODE -ne 0) { throw 'release build failed' }

$built = if ($Triple) {
    Join-Path $TargetDir "$Triple\release\rutree.exe"
} else {
    Join-Path $TargetDir 'release\rutree.exe'
}
if (-not (Test-Path -LiteralPath $built)) { throw "missing release binary: $built" }
$dist = Join-Path $root 'dist\RuTree'
if (Test-Path -LiteralPath $dist) { Remove-Item -LiteralPath $dist -Recurse -Force }
New-Item -ItemType Directory -Force -Path $dist | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $dist 'assets\fonts'), (Join-Path $dist 'assets\images'), (Join-Path $dist 'licenses') | Out-Null
Copy-Item -LiteralPath $built -Destination (Join-Path $dist 'RuTree.exe')
Copy-Item -LiteralPath (Join-Path $root 'assets\fonts\JetBrainsMono.ttf'), (Join-Path $root 'assets\fonts\README.md') -Destination (Join-Path $dist 'assets\fonts')
Copy-Item -LiteralPath (Join-Path $root 'assets\images\logo.ico'), (Join-Path $root 'assets\images\logo.png') -Destination (Join-Path $dist 'assets\images')
Copy-Item -LiteralPath (Join-Path $root 'third_party\gpui-shaders\LICENSE-APACHE') -Destination (Join-Path $dist 'licenses\GPUI-APACHE')
Copy-Item -LiteralPath (Join-Path $root 'crates\rt-app\LICENSE-GPUI-APACHE') -Destination (Join-Path $dist 'licenses\GPUI-EXAMPLE-APACHE')
Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination (Join-Path $dist 'README.md')
New-Item -ItemType Directory -Force -Path (Join-Path $dist 'docs\screenshots') | Out-Null
Copy-Item -Path (Join-Path $root 'docs\screenshots\*.png') -Destination (Join-Path $dist 'docs\screenshots')
Copy-Item -LiteralPath (Join-Path $root 'docs\ARCHITECTURE.md') -Destination (Join-Path $dist 'docs\ARCHITECTURE.md')

$exe = Get-Item -LiteralPath (Join-Path $dist 'RuTree.exe')
$hash = (Get-FileHash -LiteralPath $exe.FullName -Algorithm SHA256).Hash
Write-Host ("staged: {0}" -f $exe.FullName)
Write-Host ("size:   {0:N1} MB" -f ($exe.Length / 1MB))
Write-Host ("sha256: {0}" -f $hash)
