# Crop a rectangle out of a PNG and scale it up, for judging pixel alignment.
param(
    [Parameter(Mandatory = $true)][string]$Path,
    [Parameter(Mandatory = $true)][string]$Out,
    [int]$X = 0,
    [int]$Y = 0,
    [int]$W = 300,
    [int]$H = 40,
    [double]$Scale = 3.0
)
Add-Type -AssemblyName System.Drawing
$src = [System.Drawing.Bitmap]::new($Path)
$crop = $src.Clone([System.Drawing.Rectangle]::new($X, $Y, $W, $H), $src.PixelFormat)
$bw = [int]($W * $Scale)
$bh = [int]($H * $Scale)
$dst = [System.Drawing.Bitmap]::new($bw, $bh)
$g = [System.Drawing.Graphics]::FromImage($dst)
# Nearest neighbour: a scaled-up screenshot must show the real pixels, not a
# blurred interpolation that hides the very misalignment being inspected.
$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
$g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
$g.DrawImage($crop, 0, 0, $bw, $bh)
$g.Dispose()
$dst.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$dst.Dispose()
$src.Dispose()
"wrote $Out ($bw x $bh from ${W}x${H} at $X,$Y)"
