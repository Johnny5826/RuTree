$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$shell = New-Object -ComObject WScript.Shell
$target = Join-Path $env:RT_DIR 'RuTree.exe'
$remove = $env:RT_REMOVE -eq '1'
foreach ($kind in 'Desktop', 'Programs') {
    if ($kind -eq 'Desktop' -and $env:RT_DESKTOP -ne '1') { continue }
    if ($kind -eq 'Programs' -and $env:RT_MENU -ne '1') { continue }
    try {
        $folder = [Environment]::GetFolderPath($kind)
        if (-not $folder) { throw 'Windows shell folder unavailable' }
        if ($kind -eq 'Programs') {
            $folder = Join-Path $folder 'RuTree'
            if (-not $remove) { [void][IO.Directory]::CreateDirectory($folder) }
            if (-not [IO.Directory]::Exists($folder)) { continue }
            if (([IO.File]::GetAttributes($folder) -band [IO.FileAttributes]::ReparsePoint)) {
                throw 'Refusing redirected application subfolder'
            }
        }
        $link = Join-Path $folder 'RuTree.lnk'
        $exists = [IO.File]::Exists($link)
        if ($exists -and ([IO.File]::GetAttributes($link) -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Refusing redirected shortcut'
        }
        if ($exists -or -not $remove) {
            $shortcut = $shell.CreateShortcut($link)
            if ($exists -and $shortcut.TargetPath -ne $target) {
                throw 'Existing shortcut belongs to another application or installation'
            }
            if ($remove) {
                [IO.File]::Delete($link)
            } else {
                $shortcut.TargetPath = $target
                $shortcut.WorkingDirectory = $env:RT_DIR
                $shortcut.IconLocation = $target + ',0'
                $shortcut.Description = 'RuTree Git 客户端'
                $shortcut.Save()
            }
            Write-Output $link
        }
        if ($remove -and $kind -eq 'Programs' -and [IO.Directory]::GetFileSystemEntries($folder).Length -eq 0) {
            [IO.Directory]::Delete($folder, $false)
        }
    } catch {
        [Console]::Error.WriteLine($kind + ' - ' + $_.Exception.Message)
    }
}
