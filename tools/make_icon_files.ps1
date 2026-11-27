# Assemble the rendered PNGs into the two icon formats the platforms want.
#
# .icns and .ico are both "a file of files": a header, then one entry per size.
# Modern entries in both formats carry a PNG payload verbatim, so no codec is
# needed - the work is the byte layout, which is written out here rather than
# pulled from a tool that is not on this machine (iconutil is macOS-only).
#
# Everything is written through a MemoryStream. Building the files with
# List[byte].AddRange proved unworkable in Windows PowerShell: Array.Reverse and
# the parenthesised call forms box the arrays to Object[], which AddRange
# refuses, and the failure is a type message at the call site with no hint about
# the layout.
param(
    [Parameter(Mandatory = $true)][string]$SrcDir,
    [Parameter(Mandatory = $true)][string]$IcnsOut,
    [Parameter(Mandatory = $true)][string]$IcoOut
)

function Read-Png([int]$size) {
    $p = Join-Path $SrcDir "$size.png"
    if (-not (Test-Path $p)) { throw "missing $p - run tools/make_icon.ps1 first" }
    return [byte[]]([System.IO.File]::ReadAllBytes($p))
}

function BE32([int]$v) {
    $b = [byte[]]([BitConverter]::GetBytes([uint32]$v))
    [Array]::Reverse($b)
    return [byte[]]$b
}

function LE16([int]$v) { return [byte[]]([BitConverter]::GetBytes([uint16]$v)) }
function LE32([int]$v) { return [byte[]]([BitConverter]::GetBytes([uint32]$v)) }
function Asc([string]$s) { return [byte[]]([System.Text.Encoding]::ASCII.GetBytes($s)) }
function U8([int]$v) { return [byte[]]@([byte]$v) }

function New-Stream { return New-Object System.IO.MemoryStream }
function Put($ms, [byte[]]$bytes) { $ms.Write($bytes, 0, $bytes.Length) }

# ---------------------------------------------------------------- .icns
# Each entry is a four-character type, a big-endian length that INCLUDES the
# 8-byte entry header, then the PNG. The type names the grid slot the image
# fills, so one PNG serves two slots (a 256 px image is both "256@1x" and
# "128@2x") and macOS picks the one that matches the display.
$icnsEntries = @(
    @('icp4', 16),    # 16@1x
    @('icp5', 32),    # 32@1x
    @('ic07', 128),   # 128@1x
    @('ic08', 256),   # 256@1x
    @('ic09', 512),   # 512@1x
    @('ic10', 1024),  # 512@2x
    @('ic11', 512),   # 256@2x
    @('ic12', 256),   # 128@2x
    @('ic13', 128),   # 64@2x
    @('ic14', 32)     # 16@2x
)

# The body is built first: the file header carries the total length.
$body = New-Stream
foreach ($e in $icnsEntries) {
    $png = Read-Png ([int]$e[1])
    Put $body (Asc ([string]$e[0]))
    Put $body (BE32 ($png.Length + 8))
    Put $body $png
}
$ms = New-Stream
Put $ms (Asc 'icns')
Put $ms (BE32 ([int]$body.Length + 8))
Put $ms $body.ToArray()
$bytes = $ms.ToArray()
[System.IO.File]::WriteAllBytes($IcnsOut, $bytes)
"wrote $IcnsOut  $($bytes.Length) bytes  ($($icnsEntries.Count) entries)"

# ------------------------------------------------------------------ .ico
# Header: reserved=0, type=1, count. Then one 16-byte directory entry per image.
# Width and height are one byte each, so 256 is written as 0 - the format's own
# convention, not a bug.
$icoSizes = @(16, 24, 32, 48, 64, 128, 256)
$imgs = @()
foreach ($s in $icoSizes) { $imgs += ,@($s, (Read-Png $s)) }

$dir = New-Stream
Put $dir (LE16 0)          # reserved
Put $dir (LE16 1)          # type: icon
Put $dir (LE16 $imgs.Count)
# The header is 6 bytes and each directory entry is 16 - not 20. Getting this
# wrong is invisible to the writer and fatal to the reader: every image offset
# lands inside the directory, which is exactly what the verifier caught.
$off = 6 + (16 * $imgs.Count)
foreach ($im in $imgs) {
    $s = [int]$im[0]
    $png = [byte[]]$im[1]
    $wh = 0
    if ($s -lt 256) { $wh = $s }
    Put $dir (U8 $wh)      # width  (0 means 256)
    Put $dir (U8 $wh)      # height (0 means 256)
    Put $dir (U8 0)        # palette count: 0 for a 32-bit image
    Put $dir (U8 0)        # reserved
    Put $dir (LE16 1)      # colour planes
    Put $dir (LE16 32)     # bits per pixel
    Put $dir (LE32 $png.Length)
    Put $dir (LE32 $off)
    $off += $png.Length
}
$ico = New-Stream
Put $ico $dir.ToArray()
foreach ($im in $imgs) { Put $ico ([byte[]]$im[1]) }
$bytes = $ico.ToArray()
[System.IO.File]::WriteAllBytes($IcoOut, $bytes)
"wrote $IcoOut  $($bytes.Length) bytes  ($($imgs.Count) images)"
