# Find the grey "mark" pixels on a text row, to check that space dots are drawn.
param(
    [Parameter(Mandatory = $true)][string]$Path,
    [int]$Y = 116,
    [int]$X0 = 55,
    [int]$X1 = 400
)
Add-Type -AssemblyName System.Drawing
$b = [System.Drawing.Bitmap]::new($Path)
# The mark colour is rgb(120,120,132); text is brighter, background near (21,21,24).
$runs = @()
$in = $false
$start = 0
for ($x = $X0; $x -le $X1; $x++) {
    $p = $b.GetPixel($x, $Y)
    $isMark = ($p.R -ge 100 -and $p.R -le 145) -and ($p.G -ge 100 -and $p.G -le 145) -and ($p.B -ge 115 -and $p.B -le 150)
    if ($isMark -and -not $in) { $in = $true; $start = $x }
    if (-not $isMark -and $in) { $in = $false; $runs += "$start..$($x-1)" }
}
if ($in) { $runs += "$start..$X1" }
"mark-colour runs on y=$Y : $($runs -join '  ')"
# Also report the brightest text pixels so the row can be located.
$max = 0
for ($x = $X0; $x -le $X1; $x++) { $p = $b.GetPixel($x, $Y); if ($p.R -gt $max) { $max = $p.R } }
"brightest R on the row: $max"
$b.Dispose()
