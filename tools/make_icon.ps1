# Render the MacPad++ app mark at every size an icon file needs.
#
# The mark is drawn at each target size rather than scaled down from one master,
# because a 16 px icon is a different drawing: at that size a folded page corner
# and thin text strokes turn to mud, so the glyph simplifies as the size shrinks.
param(
    [Parameter(Mandatory = $true)][string]$OutDir,
    # Which sizes to write, as a comma list. A string, not an int array: this
    # script is invoked with `powershell -File`, and -File passes every argument
    # as a single string, so an array parameter never binds.
    [string]$Sizes = '16,32,64,128,256,512,1024'
)
$sizeList = @($Sizes.Split(',') | ForEach-Object { [int]$_.Trim() })

Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory -Path $OutDir -Force | Out-Null

# The PointF constructor takes (x, y). `::new` is used because New-Object's
# -ArgumentList binding in Windows PowerShell hands the pair over as one
# argument and finds no matching overload.
function Pt($x, $y) {
    [System.Drawing.PointF]::new([single]$x, [single]$y)
}

function New-RoundedPath($x, $y, $w, $h, $r) {
    $p = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $p.AddArc([single]$x, [single]$y, [single]$d, [single]$d, 180, 90)
    $p.AddArc([single]($x + $w - $d), [single]$y, [single]$d, [single]$d, 270, 90)
    $p.AddArc([single]($x + $w - $d), [single]($y + $h - $d), [single]$d, [single]$d, 0, 90)
    $p.AddArc([single]$x, [single]($y + $h - $d), [single]$d, [single]$d, 90, 90)
    $p.CloseFigure()
    return $p
}

function Draw-Mark([int]$size, [string]$path) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.Clear([System.Drawing.Color]::Transparent)

    # --- tile: rounded square, deep slate to indigo, matching the app's dark theme
    $pad = [single]($size * 0.055)
    $tile = New-RoundedPath $pad $pad ($size - 2 * $pad) ($size - 2 * $pad) ($size * 0.225)
    $rect = [System.Drawing.RectangleF]::new($pad, $pad, [single]($size - 2 * $pad), [single]($size - 2 * $pad))
    $br = [System.Drawing.Drawing2D.LinearGradientBrush]::new(
        $rect,
        [System.Drawing.Color]::FromArgb(255, 30, 36, 56),
        [System.Drawing.Color]::FromArgb(255, 58, 74, 138),
        [System.Drawing.Drawing2D.LinearGradientMode]::DiagonalTLBR)
    $g.FillPath($br, $tile)
    # A hairline on the tile: it reads as a solid object, not a flat swatch.
    $edge = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(70, 255, 255, 255), [Math]::Max(1.0, $size / 1024.0 * 3))
    $g.DrawPath($edge, $tile)
    $br.Dispose(); $edge.Dispose(); $tile.Dispose()

    # --- page: a white sheet, offset up-left, with a folded top-right corner
    $px = $size * 0.235
    $py = $size * 0.185
    $pw = $size * 0.40
    $ph = $size * 0.56
    $fold = [Math]::Min($pw, $ph) * 0.30

    $page = New-Object System.Drawing.Drawing2D.GraphicsPath
    $pagePts = New-Object System.Drawing.PointF[] 5
    $pagePts[0] = Pt ($px + $pw - $fold) $py
    $pagePts[1] = Pt ($px + $pw) ($py + $fold)
    $pagePts[2] = Pt ($px + $pw) ($py + $ph)
    $pagePts[3] = Pt $px ($py + $ph)
    $pagePts[4] = Pt $px $py
    $page.AddPolygon($pagePts)

    # Soft drop so the sheet separates from the tile.
    $shadow = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(70, 0, 0, 0))
    $g.TranslateTransform([single]($size * 0.014), [single]($size * 0.014))
    $g.FillPath($shadow, $page)
    $g.ResetTransform()
    $white = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 246, 248, 252))
    $g.FillPath($white, $page)
    $white.Dispose()

    # The fold: a darker triangle at the corner, the classic page cue. Only drawn
    # where it is big enough to read.
    if ($size -ge 64) {
        $tri = New-Object System.Drawing.Drawing2D.GraphicsPath
        $triPts = New-Object System.Drawing.PointF[] 3
        $triPts[0] = Pt ($px + $pw - $fold) $py
        $triPts[1] = Pt ($px + $pw - $fold) ($py + $fold)
        $triPts[2] = Pt ($px + $pw) ($py + $fold)
        $tri.AddPolygon($triPts)
        $foldBrush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(255, 198, 208, 226))
        $g.FillPath($foldBrush, $tri)
        $foldBrush.Dispose(); $tri.Dispose()
    }

    # --- text lines on the sheet: the "pad" in MacPad.
    # At small sizes the lines merge into a grey block, so they thin out.
    $linePen = New-Object System.Drawing.Pen([System.Drawing.Color]::FromArgb(255, 120, 134, 164), [Math]::Max(1.0, $size / 1024.0 * 16))
    $linePen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $linePen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $lx = $px + $pw * 0.14
    $lw = $pw * 0.62
    $top = $py + $ph * 0.22
    $gap = $ph * 0.20
    $rows = 2
    if ($size -ge 128) { $rows = 4 } elseif ($size -ge 48) { $rows = 3 }
    for ($i = 0; $i -lt $rows; $i++) {
        $y = $top + $i * $gap
        # The last line is short: a partial line reads as text, an even block does not.
        $w = $lw
        if ($i -eq $rows - 1) { $w = $lw * 0.55 }
        $g.DrawLine($linePen, [single]$lx, [single]$y, [single]($lx + $w), [single]$y)
    }
    $linePen.Dispose()

    # --- the "++": the mark's namesake, in a bright accent, bottom-right.
    # Drawn as strokes, not glyphs: a font's plus is sized for text, and at 16 px
    # the glyph hinting fights the tile grid.
    $cx = $size * 0.735
    $cy = $size * 0.735
    $arm = $size * 0.115
    $thick = [Math]::Max(1.5, $size / 1024.0 * 30)
    $gapx = $size * 0.115
    $half = $gapx / 2.0
    $accent = [System.Drawing.Color]::FromArgb(255, 96, 200, 255)
    $pen = New-Object System.Drawing.Pen($accent, [single]$thick)
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
    $offsets = @(($half * -1.0), $half)
    foreach ($dx in $offsets) {
        $c = $cx + $dx
        $g.DrawLine($pen, [single]($c - $arm), [single]$cy, [single]($c + $arm), [single]$cy)
        $g.DrawLine($pen, [single]$c, [single]($cy - $arm), [single]$c, [single]($cy + $arm))
    }
    $pen.Dispose()

    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

foreach ($s in $sizeList) {
    $p = Join-Path $OutDir ("{0}.png" -f $s)
    Draw-Mark $s $p
    "  wrote {0}x{0}  {1} bytes" -f $s, (Get-Item $p).Length
}
