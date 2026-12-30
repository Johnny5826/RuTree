# Opt-in end-to-end installer test. Only use a Windows account without a RuTree installation.
# It performs silent installs into temporary folders, checks files/registry/shortcuts,
# launches the installed client in demo mode, then uninstalls and verifies cleanup.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$setup = Join-Path $root 'dist\RuTree-Setup-0.1.0.exe'
$reg = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\RuTree'
$other = 'HKCU:\Software\RuTree'
$desktop = Join-Path ([Environment]::GetFolderPath('Desktop')) 'RuTree.lnk'
$menuDir = Join-Path ([Environment]::GetFolderPath('Programs')) 'RuTree'
$menu = Join-Path $menuDir 'RuTree.lnk'
$userData = Join-Path $env:APPDATA 'RuTree'
$previousData = $env:RUTREE_DATA_DIR
$previousTemp = $env:TEMP
$previousTmp = $env:TMP
$work = Join-Path $root ('dist\verify-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
function Confirm-Result([bool]$Ok, [string]$Message) {
    if (-not $Ok) { throw "Check failed - $Message" }
}
function Confirm-Clean {
    foreach ($path in $reg, $other, $desktop, $menuDir) {
        Confirm-Result (-not (Test-Path -LiteralPath $path)) 'Existing installation, shortcut or registry entry. Refusing to proceed.'
    }
}
function Get-DataStamp {
    if (Test-Path -LiteralPath $userData) { return (Get-Item -LiteralPath $userData).LastWriteTimeUtc.Ticks }
    return -1
}
function Invoke-Setup([string]$Exe, [string]$Arguments, [int]$Expected = 0) {
    $info = [Diagnostics.ProcessStartInfo]::new($Exe, $Arguments)
    $info.WorkingDirectory = $work
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $info.RedirectStandardError = $true
    $info.StandardOutputEncoding = $info.StandardErrorEncoding = [Text.Encoding]::UTF8
    $p = [Diagnostics.Process]::Start($info)
    try {
        $outTask = $p.StandardOutput.ReadToEndAsync()
        $errTask = $p.StandardError.ReadToEndAsync()
        if (-not $p.WaitForExit(90000)) { $p.Kill(); throw 'Setup did not return in 90 seconds.' }
        $stdout = $outTask.Result
        $stderr = $errTask.Result
        if ($p.ExitCode -ne $Expected -or ($Expected -eq 0 -and $stderr.Trim())) {
            throw "Unexpected exit code or warning ($($p.ExitCode)) $stderr"
        }
    } finally { $p.Dispose() }
    if ($Expected -eq 0) {
        Confirm-Result ($stdout -like '*Uninstall\RuTree*') 'No uninstall key in stdout'
    }
}
function Confirm-Removed([string]$Dir, [int]$WaitMs = 10000) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-Path -LiteralPath $Dir) -and $timer.ElapsedMilliseconds -lt $WaitMs) {
        Start-Sleep -Milliseconds 80
    }
    $regTimer = [Diagnostics.Stopwatch]::StartNew()
    while ((Test-Path -LiteralPath $reg) -and $regTimer.ElapsedMilliseconds -lt 3000) {
        Start-Sleep -Milliseconds 80
    }
    Confirm-Result (-not (Test-Path -LiteralPath $Dir)) "Directory not removed in ${WaitMs}ms"
    Confirm-Clean
    Confirm-Result ((Get-DataStamp) -eq $initialData) 'Real user data directory changed'
    Write-Output "Uninstall exit 0, directory gone in $($timer.ElapsedMilliseconds) ms, shortcuts and HKCU clear, real data preserved"
}
function Confirm-Installed([string]$Dir) {
    foreach ($file in 'RuTree.exe', 'uninstall.exe', 'install.json', 'README.md', 'assets\images\logo.ico', 'assets\fonts\JetBrainsMono.ttf', 'docs\ARCHITECTURE.md') {
        Confirm-Result (Test-Path -LiteralPath (Join-Path $Dir $file) -PathType Leaf) "Missing $file"
    }
    $manifest = Get-Content -LiteralPath (Join-Path $Dir 'install.json') -Raw -Encoding UTF8 | ConvertFrom-Json
    $installed = (Get-ChildItem -LiteralPath $Dir -Recurse -File | Where-Object { $_.Name -notin 'uninstall.exe', 'install.json' }).Count
    Confirm-Result ($manifest.product -ceq 'RuTree' -and $manifest.files -ccontains 'RuTree.exe') 'Manifest product or executable'
    Confirm-Result ($installed -ge 18 -and $manifest.files.Count -eq $installed -and $manifest.version -eq '0.1.0' -and $manifest.installed_at) "Manifest or payload count ($installed installed, $($manifest.files.Count) listed)"
    Confirm-Result ((Get-FileHash -LiteralPath (Join-Path $Dir 'uninstall.exe')).Hash -eq (Get-FileHash -LiteralPath $setup).Hash) 'Uninstaller differs from setup'
    Confirm-Result ((Get-FileHash -LiteralPath (Join-Path $Dir 'RuTree.exe')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $root 'dist\payload\RuTree.exe')).Hash) 'Installed client differs from payload'
    Write-Output "Install exit 0, $installed payload files, README/docs/assets, manifest, client and uninstaller hashes OK"
}
function Confirm-Integration([string]$Dir) {
    $target = Join-Path $Dir 'RuTree.exe'
    $remove = Join-Path $Dir 'uninstall.exe'
    $shell = New-Object -ComObject WScript.Shell
    foreach ($link in $desktop, $menu) {
        Confirm-Result (Test-Path -LiteralPath $link) 'Missing shortcut'
        $shortcut = $shell.CreateShortcut($link)
        Confirm-Result ($shortcut.TargetPath -eq $target) 'Shortcut target'
        Confirm-Result ($shortcut.WorkingDirectory -eq $Dir) 'Shortcut working directory'
        Confirm-Result (($shortcut.IconLocation -replace ',\s*0$', ',0') -eq "$target,0") 'Shortcut icon'
        Confirm-Result ($shortcut.Description -eq 'RuTree Git 客户端') 'Shortcut description'
    }
    $sum = (Get-ChildItem -LiteralPath $Dir -File -Recurse | Measure-Object -Property Length -Sum).Sum
    $expected = @{
        DisplayName = 'RuTree 0.1.0'
        Publisher = 'OPC'
        DisplayIcon = '"' + $target + '"'
        InstallLocation = $Dir
        DisplayVersion = '0.1.0'
        UninstallString = '"' + $remove + '" --uninstall'
        QuietUninstallString = '"' + $remove + '" --uninstall --silent'
        InstallDate = (Get-Date -Format 'yyyyMMdd')
        EstimatedSize = [int][Math]::Ceiling($sum / 1024)
        NoModify = 1
        NoRepair = 1
    }
    Confirm-Result ((Get-ItemPropertyValue -LiteralPath $other -Name 'InstallDir') -eq $Dir) 'Software key install directory'
    $key = Get-Item -LiteralPath $reg
    foreach ($name in $expected.Keys) {
        $kind = if ($expected[$name] -is [int]) { 'DWord' } else { 'String' }
        Confirm-Result ($key.GetValue($name) -eq $expected[$name] -and $key.GetValueKind($name) -eq $kind) "Registry value or type $name (got $($key.GetValue($name)))"
    }
    $key.Close()
    Write-Output "Desktop + Start menu target/workdir/icon/description OK, software key and 11 uninstall values and types OK, $($expected.EstimatedSize) KiB"
}

Confirm-Clean
Confirm-Result (Test-Path -LiteralPath $setup -PathType Leaf) 'Build setup first (scripts\build_installer.ps1)'
Confirm-Result (-not ((Get-Item (Join-Path $root 'dist')).Attributes -band [IO.FileAttributes]::ReparsePoint)) 'Redirected dist'
$initialData = Get-DataStamp
[void][IO.Directory]::CreateDirectory($work)
$dir = $null
try {
    $env:TEMP = $env:TMP = $work
    $env:RUTREE_DATA_DIR = Join-Path $work 'private-data'
    [void][IO.Directory]::CreateDirectory($env:RUTREE_DATA_DIR)
    $marker = Join-Path $env:RUTREE_DATA_DIR 'config.json'
    Set-Content -LiteralPath $marker -Value '{}' -Encoding UTF8
    Write-Output 'A - silent, no shortcuts, demo launch'
    $dir = Join-Path $work 'App A'
    Invoke-Setup $setup ('--silent --dir "' + $dir + '" --no-desktop --no-start-menu --no-run')
    Confirm-Installed $dir
    Confirm-Result ((Test-Path -LiteralPath $reg) -and -not (Test-Path -LiteralPath $desktop) -and -not (Test-Path -LiteralPath $menuDir)) 'Unexpected shell integration'
    $demo = Join-Path $work 'demo'
    $app = Start-Process -FilePath (Join-Path $dir 'RuTree.exe') -WorkingDirectory $dir -ArgumentList ('--demo --data-dir "' + $demo + '"') -PassThru
    try {
        Confirm-Result (-not $app.WaitForExit(3700)) 'Demo stopped early'
        $app.Refresh()
        Confirm-Result ($app.MainWindowHandle -ne 0 -and $app.Responding -and (Test-Path -LiteralPath (Join-Path $demo 'config.json'))) 'Demo window or isolated data missing'
        Write-Output 'Installed client demo responding with a window after 3.7s'
    } finally {
        if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
    }
    Invoke-Setup (Join-Path $dir 'uninstall.exe') '--uninstall --silent'
    Confirm-Removed $dir
    Confirm-Result (Test-Path -LiteralPath $marker) 'Test user data removed without --purge-data'

    Write-Output 'B - full integration with spaces, apostrophe, ampersand and CJK'
    $dir = Join-Path $work "B's App & 测试"
    Invoke-Setup $setup ('--silent --dir "' + $dir + '"')
    Confirm-Installed $dir
    Confirm-Integration $dir
    Invoke-Setup (Join-Path $dir 'uninstall.exe') ('--uninstall --silent --dir "' + $dir + '"')
    Confirm-Removed $dir
    Confirm-Result (Test-Path -LiteralPath $marker) 'Test user data removed without --purge-data'

    Write-Output 'C - reinstall, unknown files, tampered manifest and explicit purge'
    $dir = Join-Path $work 'App C'
    $flags = '--silent --dir "' + $dir + '" --no-desktop --no-start-menu'
    Invoke-Setup $setup $flags
    $extra = Join-Path $dir 'assets\images\user file.txt'
    Set-Content -LiteralPath $extra -Value 'preserve'
    Invoke-Setup $setup $flags
    $manifest = Join-Path $dir 'install.json'
    $saved = [IO.File]::ReadAllBytes($manifest)
    try {
        $json = [IO.File]::ReadAllText($manifest).Replace('"RuTree.exe"', '"../private-data/config.json"')
        [IO.File]::WriteAllText($manifest, $json)
        Invoke-Setup $setup ('--silent --uninstall --dir "' + $dir + '"') 1
        Confirm-Result ((Test-Path -LiteralPath $marker) -and (Test-Path -LiteralPath (Join-Path $dir 'RuTree.exe'))) 'Invalid manifest changed files'
        Write-Output 'Tampered manifest rejected before deletion'
    } finally {
        [IO.File]::WriteAllBytes($manifest, $saved)
    }
    Invoke-Setup (Join-Path $dir 'uninstall.exe') '--silent --purge-data'
    for ($i = 0; $i -lt 100 -and (Test-Path -LiteralPath (Join-Path $dir 'uninstall.exe')); $i++) { Start-Sleep -Milliseconds 80 }
    Confirm-Result ((Get-Content -LiteralPath $extra) -eq 'preserve' -and (Get-ChildItem -LiteralPath $dir -File -Recurse).Count -eq 1) 'Unknown file lost or unexpected residue'
    Confirm-Result (-not (Test-Path -LiteralPath $env:RUTREE_DATA_DIR)) 'Explicit purge failed'
    Confirm-Result ((Get-DataStamp) -eq $initialData) 'Real user data directory changed'
    Confirm-Clean
    Write-Output 'Reinstall OK, only user file remains, purge limited to isolated data, no HKCU or shortcut residue'
} finally {
    $env:TMP = $previousTmp
    $env:TEMP = $previousTemp
    if ($dir -and (Test-Path -LiteralPath (Join-Path $dir 'install.json'))) {
        Invoke-Setup $setup ('--uninstall --silent --dir "' + $dir + '"')
    }
    $env:RUTREE_DATA_DIR = $previousData
    $actual = (Resolve-Path -LiteralPath $work -ErrorAction SilentlyContinue).ProviderPath
    if ($actual -and $actual -eq $work -and (Split-Path -Parent $actual) -eq (Join-Path $root 'dist') -and
        (Split-Path -Leaf $actual) -match '^verify-[a-f0-9]{8}$' -and
        -not (Get-ChildItem -LiteralPath $actual -Recurse -Force -Attributes ReparsePoint -ErrorAction SilentlyContinue)) {
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
