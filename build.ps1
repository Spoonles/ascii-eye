# Builds AsciiEye.exe with the C# compiler that ships with Windows.
$ErrorActionPreference = 'Stop'
$src = Join-Path $PSScriptRoot 'src'
$ico = Join-Path $src 'eye.ico'

if (-not (Test-Path $ico)) {
    Add-Type -AssemblyName System.Drawing
    $images = foreach ($s in 16, 24, 32, 48, 256) {
        $b = New-Object Drawing.Bitmap $s, $s
        $g = [Drawing.Graphics]::FromImage($b)
        $g.SmoothingMode = 'AntiAlias'
        $g.ScaleTransform($s / 64, $s / 64)
        $p = New-Object Drawing.Drawing2D.GraphicsPath
        $p.AddBezier(1, 32, 18, 4, 46, 4, 63, 32)
        $p.AddBezier(63, 32, 46, 60, 18, 60, 1, 32)
        $g.FillPath((New-Object Drawing.SolidBrush ([Drawing.Color]::FromArgb(238, 236, 250))), $p)
        $r = New-Object Drawing.Rectangle 16, 16, 32, 32
        $l = New-Object Drawing.Drawing2D.LinearGradientBrush $r, ([Drawing.Color]::FromArgb(0, 200, 255)), ([Drawing.Color]::FromArgb(255, 62, 172)), 45
        $g.FillEllipse($l, $r)
        $g.FillEllipse([Drawing.Brushes]::Black, 25, 25, 14, 14)
        $g.FillEllipse([Drawing.Brushes]::White, 23, 22, 7, 7)
        $g.Dispose()
        $m = New-Object IO.MemoryStream
        $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
        [pscustomobject]@{ Size = $s; Data = $m.ToArray() }
    }
    $o = New-Object IO.MemoryStream
    $w = New-Object IO.BinaryWriter $o
    $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$images.Count)
    $offset = 6 + 16 * $images.Count
    foreach ($i in $images) {
        $w.Write([byte]($i.Size % 256)); $w.Write([byte]($i.Size % 256)); $w.Write([uint16]0)
        $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$i.Data.Length); $w.Write([uint32]$offset)
        $offset += $i.Data.Length
    }
    foreach ($i in $images) { $w.Write([byte[]]$i.Data) }
    [IO.File]::WriteAllBytes($ico, $o.ToArray())
}

$csc = "$([Environment]::GetFolderPath('Windows'))\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$lang = Get-ChildItem "$PSScriptRoot\lang\*.txt" | ForEach-Object { "/resource:$($_.FullName),lang.$($_.BaseName)" }
& $csc /nologo /target:winexe /platform:x64 /optimize+ /unsafe /highentropyva+ /codepage:65001 /warn:4 `
    "/win32icon:$ico" "/win32manifest:$src\app.manifest" "/out:$PSScriptRoot\AsciiEye.exe" $lang "$src\*.cs"
if ($LASTEXITCODE) { throw "csc failed: $LASTEXITCODE" }
Get-Item "$PSScriptRoot\AsciiEye.exe" | Select-Object Name, Length
