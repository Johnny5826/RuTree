$ErrorActionPreference = 'Stop'
$parent = Get-Process -Id ([int]$env:RT_PID) -ErrorAction SilentlyContinue
if ($parent) { $parent.WaitForExit() }
$dir = $env:RT_DIR
$file = [IO.Path]::Combine($dir, 'uninstall.exe')
for ($i = 0; $i -lt 30; $i++) {
    try {
        $entry = [IO.DirectoryInfo]::new($dir)
        while ($entry) {
            if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { exit 1 }
            $entry = $entry.Parent
        }
        if ([IO.File]::Exists([IO.Path]::Combine($dir, 'install.json'))) { exit 0 }
        [IO.File]::Delete($file)
        break
    } catch { Start-Sleep -Milliseconds 80 }
}
if ([IO.Directory]::Exists($dir) -and [IO.Directory]::GetFileSystemEntries($dir).Length -eq 0) {
    [IO.Directory]::Delete($dir, $false)
}
