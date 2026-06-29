# Генерация логотипа Pi: скруглённый квадрат с сине-голубым градиентом + белая π.
# Выход: src-tauri/icons/icon.png (256) и src-tauri/icons/icon.ico (много-размерный).
[void][System.Reflection.Assembly]::LoadWithPartialName("System.Drawing")
[void][System.Reflection.Assembly]::LoadWithPartialName("System.Drawing.Drawing2D")

$ErrorActionPreference = 'Stop'
$ROOT = Split-Path -Parent $PSScriptRoot   # repo root
$Dir = Join-Path $ROOT 'src-tauri\icons'
New-Item -ItemType Directory -Force -Path $Dir | Out-Null

function New-Logo([int]$size) {
  $bmp = New-Object System.Drawing.Bitmap $size, $size
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.SmoothingMode    = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
  $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
  $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $g.Clear([System.Drawing.Color]::Transparent)

  # Скруглённый квадрат во весь холст.
  $radius = [int]($size * 0.22)
  $rect = New-Object System.Drawing.Rectangle 0, 0, $size, $size
  $path  = New-Object System.Drawing.Drawing2D.GraphicsPath
  $path.AddArc($rect.X, $rect.Y, $radius*2, $radius*2, 180, 90)
  $path.AddArc($rect.Right - $radius*2, $rect.Y, $radius*2, $radius*2, 270, 90)
  $path.AddArc($rect.Right - $radius*2, $rect.Bottom - $radius*2, $radius*2, $radius*2, 0, 90)
  $path.AddArc($rect.X, $rect.Bottom - $radius*2, $radius*2, $radius*2, 90, 90)
  $path.CloseFigure()

  # Градиентная заливка (сине-голубой, не «фиолетовый AI»).
  $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, `
    ([System.Drawing.ColorTranslator]::FromHtml('#3b82f6')), `
    ([System.Drawing.ColorTranslator]::FromHtml('#1e3a8a')), `
    90.0
  $g.FillPath($brush, $path)

  # Лёгкая внутренняя обводка для «глубины».
  $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(40,255,255,255)), ([int]($size*0.012))
  $g.DrawPath($pen, $path)

  # Белая π со сглаживанием, по центру.
  $g.SetClip($path)
  $emSize = [int]($size * 0.62)
  $font = New-Object System.Drawing.Font 'Segoe UI', $emSize, ([System.Drawing.FontStyle]::Bold), ([System.Drawing.GraphicsUnit]::Pixel)
  $sf = New-Object System.Drawing.StringFormat
  $sf.Alignment = [System.Drawing.StringAlignment]::Center
  $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
  $shadow = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(70,0,0,0))
  $white  = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
  $cx = $size/2; $cy = $size/2 + [int]($size*0.02)
  $g.DrawString([char]0x03C0, $font, $shadow, ($cx+[int]($size*0.01)), ($cy+[int]($size*0.01)), $sf)
  $g.DrawString([char]0x03C0, $font, $white, $cx, $cy, $sf)

  $g.ResetClip()
  $font.Dispose(); $brush.Dispose(); $pen.Dispose(); $path.Dispose(); $g.Dispose()
  return $bmp
}

# 256 PNG — мастер-логотип.
$master = New-Logo 256
$pngPath = Join-Path $Dir 'icon.png'
$master.Save($pngPath, [System.Drawing.Imaging.ImageFormat]::Png) | Out-Null
Write-Host "wrote $pngPath"

# Много-размерный ICO (PNG-compressed записи; поддерживается Vista+).
$sizes = @(256,48,32,16)
$pngs = New-Object System.Collections.Generic.List[byte[]]
foreach ($s in $sizes) {
  $b = if ($s -eq 256) { $master } else {
    $tmp = New-Object System.Drawing.Bitmap $s, $s
    $tg = [System.Drawing.Graphics]::FromImage($tmp)
    $tg.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $tg.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $tg.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $tg.DrawImage($master, 0, 0, $s, $s)
    $tg.Dispose(); $tmp
  }
  $ms = New-Object System.IO.MemoryStream
  $b.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png) | Out-Null
  $pngs.Add($ms.ToArray())
  $ms.Dispose()
  if ($s -ne 256) { $b.Dispose() }
}
$master.Dispose()

# Сборка ICO.
$ico = Join-Path $Dir 'icon.ico'
$out = New-Object System.IO.FileStream $ico, ([System.IO.FileMode]::Create)
$bw  = New-Object System.IO.BinaryWriter $out
# ICONDIR
$bw.Write([uint16]0)            # reserved
$bw.Write([uint16]1)            # type = icon
$bw.Write([uint16]$sizes.Count) # count
# ICONDIRENTRY
$offset = 6 + 16*$sizes.Count
for ($i=0; $i -lt $sizes.Count; $i++) {
  $s = $sizes[$i]
  $bw.Write([byte]$(if ($s -eq 256) {0} else {$s}))  # width (0 => 256)
  $bw.Write([byte]$(if ($s -eq 256) {0} else {$s}))  # height
  $bw.Write([byte]0)             # colors
  $bw.Write([byte]0)             # reserved
  $bw.Write([uint16]1)           # planes
  $bw.Write([uint16]32)          # bpp
  $bw.Write([uint32]$pngs[$i].Length)
  $bw.Write([uint32]$offset)
  $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $bw.Write($p) }
$bw.Flush(); $bw.Close(); $out.Close()
Write-Host "wrote $ico ($((Get-Item $ico).Length) bytes)"