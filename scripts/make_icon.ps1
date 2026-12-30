# Generates RuTree's original brand assets (512 px PNG + multi-frame ICO) with
# System.Drawing only: a blue rounded square with a white branching commit tree.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
$images = Join-Path $root 'assets\images'
$null = New-Item -ItemType Directory -Force -Path $images

function New-RoundedPath([single]$x, [single]$y, [single]$w, [single]$h, [single]$r) {
    $p = [Drawing.Drawing2D.GraphicsPath]::new()
    $d = $r * 2
    $p.AddArc($x, $y, $d, $d, 180, 90)
    $p.AddArc($x + $w - $d, $y, $d, $d, 270, 90)
    $p.AddArc($x + $w - $d, $y + $h - $d, $d, $d, 0, 90)
    $p.AddArc($x, $y + $h - $d, $d, $d, 90, 90)
    $p.CloseFigure()
    return $p
}

function Draw-Logo([int]$size) {
    $bmp = [Drawing.Bitmap]::new($size, $size, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([Drawing.Color]::Transparent)
    $k = $size / 512.0
    $path = New-RoundedPath (14 * $k) (14 * $k) (484 * $k) (484 * $k) (104 * $k)
    $blue = [Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(255, 31, 122, 224))
    $g.FillPath($blue, $path)

    $s = (400.0 * $k) / 24.0
    $ox = 56.0 * $k
    $oy = 52.0 * $k
    $pt = { param($gx, $gy) [Drawing.PointF]::new([single]($ox + $gx * $s), [single]($oy + $gy * $s)) }
    $white = [Drawing.Pen]::new([Drawing.Color]::White, [single](2.05 * $s))
    $white.StartCap = [Drawing.Drawing2D.LineCap]::Round
    $white.EndCap = [Drawing.Drawing2D.LineCap]::Round
    $white.LineJoin = [Drawing.Drawing2D.LineJoin]::Round
    # trunk and base
    $g.DrawLine($white, (& $pt 12 20), (& $pt 12 5))
    $g.DrawLine($white, (& $pt 8 21.4), (& $pt 16 21.4))
    # left and right branches (quadratic curves approximated by 3 points via DrawBeziers)
    foreach ($curve in @(
            @(@(12, 16.4), @(12, 16.4), @(5, 16), @(5, 9.6)),
            @(@(12, 13.2), @(12, 13.2), @(19, 13), @(19, 6.8)))) {
        $pts = [Drawing.PointF[]]@((& $pt $curve[0][0] $curve[0][1]), (& $pt $curve[1][0] $curve[1][1]),
            (& $pt $curve[2][0] $curve[2][1]), (& $pt $curve[3][0] $curve[3][1]))
        $g.DrawBeziers($white, $pts)
    }
    # nodes
    $brush = [Drawing.SolidBrush]::new([Drawing.Color]::White)
    foreach ($c in @(@(12, 4.2), @(5, 9.2), @(19, 6.2))) {
        $p = & $pt $c[0] $c[1]
        $r = 2.35 * $s
        $g.FillEllipse($brush, [single]($p.X - $r), [single]($p.Y - $r), [single]($r * 2), [single]($r * 2))
    }
    $white.Dispose(); $brush.Dispose(); $blue.Dispose(); $path.Dispose(); $g.Dispose()
    return $bmp
}

$logo = Draw-Logo 512
try {
    $logo.Save((Join-Path $images 'logo.png'), [Drawing.Imaging.ImageFormat]::Png)
    $frames = [ordered]@{}
    foreach ($size in 16, 20, 24, 32, 40, 48, 64, 128, 256) {
        $frame = Draw-Logo $size
        $stream = [IO.MemoryStream]::new()
        try {
            $frame.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
            $frames.Add($size, $stream.ToArray())
        } finally {
            $stream.Dispose(); $frame.Dispose()
        }
    }
    $ico = Join-Path $images 'logo.ico'
    $writer = [IO.BinaryWriter]::new([IO.File]::Create($ico))
    try {
        $writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$frames.Count)
        $offset = 6 + 16 * $frames.Count
        foreach ($f in $frames.GetEnumerator()) {
            $side = [byte]($f.Key % 256)
            $writer.Write($side); $writer.Write($side); $writer.Write([uint16]0)
            $writer.Write([uint16]1); $writer.Write([uint16]32)
            $writer.Write([uint32]$f.Value.Length); $writer.Write([uint32]$offset)
            $offset += $f.Value.Length
        }
        foreach ($bytes in $frames.Values) { $writer.Write([byte[]]$bytes) }
    } finally { $writer.Dispose() }
} finally { $logo.Dispose() }
Get-ChildItem $images | ForEach-Object { "$($_.Name) $($_.Length)" }
