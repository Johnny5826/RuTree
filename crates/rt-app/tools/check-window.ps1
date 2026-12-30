# Captures and input messages are restricted to the process started here.
[CmdletBinding()]
param([string]$Page='history',[string[]]$Steps=@(),[int]$TimeoutSeconds=90,[switch]$ImplicitDir,[string]$Exe='',[string]$Repo='')
$ErrorActionPreference='Stop'
$env:Path = "$env:USERPROFILE\.cargo\bin;C:\tools\w64devkit\w64devkit\bin;E:\Git\bin;" + $env:Path
$env:CARGO_TARGET_DIR = 'F:\WorkSpace\RuTree\target'
$target=Join-Path (Split-Path $PSScriptRoot -Parent) 'target'
if ($Page -notmatch '^[a-z-]+$') {throw 'Invalid page'}
$case=Join-Path $target ("smoke-{0}-{1}" -f $Page,[guid]::NewGuid().ToString('N').Substring(0,8))
$null=New-Item -ItemType Directory -Path $case
$env:TEMP=$case
$env:TMP=$case
$env:HOME=$case
$env:APPDATA=Join-Path $case 'appdata'
$env:GIT_CONFIG_NOSYSTEM='1'
$env:GIT_CONFIG_GLOBAL='NUL'
$env:GIT_TERMINAL_PROMPT='0'
$env:RUST_BACKTRACE='1'
if (-not ('DemoFrame' -as [type])) {
    Add-Type -AssemblyName System.Drawing
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class DemoFrame {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left,top,right,bottom; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd,out Rect b);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd,IntPtr dc,uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd,uint msg,IntPtr w,IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
}
"@
}
function Save-DemoFrame([string]$Name){
    if ($Name -notmatch '^[a-zA-Z0-9_-]+$'){throw 'Invalid frame name'}
    $proc.Refresh()
    if ($proc.HasExited) {throw 'Window stopped'}
    $b=New-Object DemoFrame+Rect
    if (![DemoFrame]::GetClientRect($hwnd,[ref]$b)){throw 'No client area'}
    $bitmap=New-Object Drawing.Bitmap $b.right,$b.bottom
    $g=[Drawing.Graphics]::FromImage($bitmap)
    try{
        $dc=$g.GetHdc()
        try{$ok=[DemoFrame]::PrintWindow($hwnd,$dc,3)}
        finally{$g.ReleaseHdc($dc)}
        $colors=[System.Collections.Generic.HashSet[int]]::new()
        for($y=5;$y -lt $b.bottom;$y+=19){
            for($x=5;$x -lt $b.right;$x+=19){
                $null=$colors.Add($bitmap.GetPixel($x,$y).ToArgb())
            }
        }
        $bitmap.Save((Join-Path $case "$Name.png"),[Drawing.Imaging.ImageFormat]::Png)
        "frame=$Name pixels=$($b.right)x$($b.bottom) scale=$scale sampled-colors=$($colors.Count) print=$ok"
        if (!$ok -or $colors.Count -lt 4){throw 'PrintWindow returned a blank surface'}
    }finally{$g.Dispose();$bitmap.Dispose()}
}
function Send-DemoEvent([uint32]$Code,[int]$Word,[int]$Position){
    if ($proc.HasExited -or ![DemoFrame]::PostMessage($hwnd,$Code,[IntPtr]$Word,[IntPtr]$Position)){throw 'Cannot deliver event'}
}
$oldDpi=[DemoFrame]::SetThreadDpiAwarenessContext([IntPtr](-4))
$info=[Diagnostics.ProcessStartInfo]::new()
$info.FileName=if ($Exe) { (Resolve-Path -LiteralPath $Exe).Path } else { Join-Path $target 'debug\rutree.exe' }
$info.WorkingDirectory=$case
$info.UseShellExecute=$false
$info.RedirectStandardError=$true
$info.RedirectStandardOutput=$true
$info.CreateNoWindow=$true
if ($Repo) {
    $info.Arguments = "--repo `"$Repo`""
    if (!$ImplicitDir){$info.Arguments += " --data-dir `"$case\data`""}
} else {
    $info.Arguments = "--demo --demo-view $Page"
    if (!$ImplicitDir){$info.Arguments += " --data-dir `"$case\data`""}
}
"case=$case"
$proc=[Diagnostics.Process]::Start($info)
$stderr=$proc.StandardError.ReadToEndAsync()
$stdout=$proc.StandardOutput.ReadToEndAsync()
$dir=if ($ImplicitDir){Join-Path $case "rutree-demo-$($proc.Id)"}else{Join-Path $case 'data'}
$config=Join-Path $dir 'config.json'
$deadline=[DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
try{
    do{
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.HasExited){throw "Exited during startup ($($proc.ExitCode))"}
        $hwnd=$proc.MainWindowHandle
        $cfg=$null
        if (Test-Path -LiteralPath $config){
            try{$cfg=Get-Content -LiteralPath $config -Raw -Encoding utf8 | ConvertFrom-Json}catch{}
        }
        if ($hwnd -ne 0 -and $cfg.bookmarks.Count -gt 0){break}
    }while([DateTime]::UtcNow -lt $deadline)
    if (!$hwnd){throw 'Timed out waiting for a window'}
    if ($proc.MainWindowTitle -ne 'RuTree'){throw 'Unexpected window title'}
    $scale=[DemoFrame]::GetDpiForWindow($hwnd)/96.0
    Start-Sleep -Milliseconds 1300
    Save-DemoFrame $Page
    if (!$cfg.bookmarks.Count){throw 'Demo did not finish loading'}
    if (Test-Path -LiteralPath (Join-Path $env:APPDATA 'RuTree\config.json')){throw 'Demo wrote to APPDATA'}
    foreach($step in $Steps){
        $p=$step.Split(':',2)
        switch ($p[0]){
            'wait'{Start-Sleep -Milliseconds ([int]$p[1])}
            'frame'{Save-DemoFrame $p[1]}
            'text'{foreach($ch in $p[1].ToCharArray()){Send-DemoEvent 0x102 ([int]$ch) 1}}
            'key'{
                Send-DemoEvent 0x100 ([int]$p[1]) 1
                Send-DemoEvent 0x101 ([int]$p[1]) 1
            }
            {$_ -in 'click','right','drag'}{
                $coords=$p[1].Split(',') | ForEach-Object {[int]([double]$_ * $scale)}
                $pos=$coords[0] + ($coords[1] -shl 16)
                Send-DemoEvent 0x200 0 $pos
                Start-Sleep -Milliseconds 65
                if ($p[0] -eq 'right'){
                    Send-DemoEvent 0x204 2 $pos
                    Send-DemoEvent 0x205 0 $pos
                }else{
                    Send-DemoEvent 0x201 1 $pos
                    Start-Sleep -Milliseconds 60
                    if ($p[0] -eq 'drag'){
                        $pos=$coords[2] + ($coords[3] -shl 16)
                        Send-DemoEvent 0x200 1 $pos
                        Start-Sleep -Milliseconds 120
                    }
                    Send-DemoEvent 0x202 0 $pos
                }
            }
            default{throw 'Unknown step'}
        }
        Start-Sleep -Milliseconds 270
    }
    $proc.Refresh()
    if (!$proc.Responding -or $proc.HasExited){throw 'Window stopped responding'}
    "title=$($proc.MainWindowTitle) responding=$($proc.Responding) bookmarks=$($cfg.bookmarks.Count) isolated=True"
}finally{
    if (!$proc.HasExited){
        $null=$proc.CloseMainWindow()
        if (!$proc.WaitForExit(6000)){$proc.Kill();$proc.WaitForExit()}
    }
    $err=$stderr.GetAwaiter().GetResult()
    $null=$stdout.GetAwaiter().GetResult()
    $null=[DemoFrame]::SetThreadDpiAwarenessContext($oldDpi)
    "exit=$($proc.ExitCode) panic=$($err -match 'panicked|fatal runtime error') stderr-bytes=$($err.Length)"
    if ($err -match 'panicked|fatal runtime error' -or $proc.ExitCode -ne 0){
        $err -split '[\r\n]+' | Where-Object {$_ -match 'panicked|fatal runtime error|error|Error|failed|rt-app'} | Select-Object -First 6
        throw 'Demo exited abnormally'
    }
}
