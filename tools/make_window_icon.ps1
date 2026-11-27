# Emit the window icon as raw RGBA8 for egui::IconData.
#
# eframe's `with_icon` wants RGBA bytes, not a .ico and not a PNG: the window
# manager takes the pixels directly. So the icon tool renders a PNG (which is
# what the .ico and .icns want) and this converts one size to the raw form
# (which is what the window wants).
#
# GDI hands back BGRA with premultiplied alpha. Feeding that to winit as if it
# were RGBA gives an icon with the red and blue channels swapped and dark fringes
# where the corners fade, so the swap and the un-premultiply are both required.
param(
    [Parameter(Mandatory = $true)][string]$SrcPng,
    [Parameter(Mandatory = $true)][string]$OutBin
)

Add-Type -AssemblyName System.Drawing

$bmp = New-Object System.Drawing.Bitmap $SrcPng
$rect = New-Object System.Drawing.Rectangle 0, 0, $bmp.Width, $bmp.Height
$data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$stride = [int]$data.Stride
$buf = [byte[]](New-Object byte[] ($stride * $bmp.Height))
[System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $buf, 0, $buf.Length)
$bmp.UnlockBits($data)

$w = [int]$bmp.Width
$h = [int]$bmp.Height
$rgba = New-Object byte[] ($w * $h * 4)
for ($y = 0; $y -lt $h; $y++) {
    for ($x = 0; $x -lt $w; $x++) {
        $s = $y * $stride + $x * 4
        $b = [int]$buf[$s]
        $g = [int]$buf[$s + 1]
        $r = [int]$buf[$s + 2]
        $a = [int]$buf[$s + 3]
        # Un-premultiply: GDI stored the channels already multiplied by alpha.
        if ($a -gt 0 -and $a -lt 255) {
            $r = [Math]::Min(255, [int]($r * 255 / $a))
            $g = [Math]::Min(255, [int]($g * 255 / $a))
            $b = [Math]::Min(255, [int]($b * 255 / $a))
        }
        $d = ($y * $w + $x) * 4
        $rgba[$d] = [byte]$r
        $rgba[$d + 1] = [byte]$g
        $rgba[$d + 2] = [byte]$b
        $rgba[$d + 3] = [byte]$a
    }
}
$bmp.Dispose()

New-Item -ItemType Directory -Path (Split-Path -Parent $OutBin) -Force | Out-Null
[System.IO.File]::WriteAllBytes($OutBin, $rgba)
"wrote $OutBin  $($rgba.Length) bytes  (${w}x${h} RGBA8)"
