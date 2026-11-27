# Sample pixels along the right edge of a screenshot to find an unpainted strip.
param([Parameter(Mandatory = $true)][string]$Path)
Add-Type -AssemblyName System.Drawing
$bmp = [System.Drawing.Bitmap]::new($Path)
$w = $bmp.Width
$h = $bmp.Height
"image: ${w}x${h}"
function Name([System.Drawing.Color]$c) {
    "R{0} G{1} B{2} A{3}" -f $c.R, $c.G, $c.B, $c.A
}
"right edge, x = w-1 .. w-14, at y=60:"
for ($x = $w - 1; $x -ge $w - 14; $x--) {
    $c = $bmp.GetPixel($x, 60)
    "  x=$x  $(Name $c)"
}
"bottom-right corner, y = h-1 .. h-10, at x=w-8:"
for ($y = $h - 1; $y -ge $h - 10; $y--) {
    $c = $bmp.GetPixel($w - 8, $y)
    "  y=$y  $(Name $c)"
}
# Where does the dark UI end on row 60?
$lastDark = -1
for ($x = 0; $x -lt $w; $x++) {
    $c = $bmp.GetPixel($x, 60)
    if ($c.R -lt 90 -and $c.G -lt 90 -and $c.B -lt 110) { $lastDark = $x }
}
"last dark UI pixel on y=60: x=$lastDark  (image width $w, so $($w - 1 - $lastDark) columns are not dark)"
$bmp.Dispose()
