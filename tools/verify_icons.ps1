# Parse .icns and .ico back from bytes and report what is really in them.
#
# This is a reader written to the published format, not to the writer that made
# these files. A writer and a reader written together agree with each other even
# when both are wrong - the same trap that made a PE import reader pass every
# test against a fixture built to its own wrong offsets. So the checks here are
# the ones an external tool would make: magic, lengths that add up, offsets that
# land inside the file, and payloads that start with the PNG signature.
param(
    [Parameter(Mandatory = $true)][string]$IcnsPath,
    [Parameter(Mandatory = $true)][string]$IcoPath
)

$pngSig = [byte[]](0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A)
function Is-Png([byte[]]$b, [int]$off) {
    if ($off + 8 -gt $b.Length) { return $false }
    for ($i = 0; $i -lt 8; $i++) { if ($b[$off + $i] -ne $pngSig[$i]) { return $false } }
    return $true
}

# PNG's IHDR carries the size at a fixed offset from the start of the payload:
# 8-byte signature, 4-byte chunk length, 4-byte "IHDR", then width and height,
# each big-endian. So width is bytes 16..19 and height is 20..23.
function Png-Size([byte[]]$b, [int]$off) {
    $w = [int][BitConverter]::ToUInt32(@($b[$off + 19], $b[$off + 18], $b[$off + 17], $b[$off + 16]), 0)
    $h = [int][BitConverter]::ToUInt32(@($b[$off + 23], $b[$off + 22], $b[$off + 21], $b[$off + 20]), 0)
    return @($w, $h)
}

$fails = @()

# ------------------------------------------------------------------ .icns
$b = [System.IO.File]::ReadAllBytes($IcnsPath)
"name: $IcnsPath  $($b.Length) bytes"
if ([System.Text.Encoding]::ASCII.GetString($b[0..3]) -ne 'icns') {
    $fails += "icns: magic is not 'icns'"
}
$declared = [BitConverter]::ToUInt32(@($b[7], $b[6], $b[5], $b[4]), 0)
if ([int]$declared -ne $b.Length) {
    $fails += "icns: header declares $declared bytes, file is $($b.Length)"
}
$pos = 8
$seen = @()
while ($pos + 8 -le $b.Length) {
    $type = [System.Text.Encoding]::ASCII.GetString($b[$pos..($pos + 3)])
    $len = [int][BitConverter]::ToUInt32(@($b[$pos + 7], $b[$pos + 6], $b[$pos + 5], $b[$pos + 4]), 0)
    if ($len -lt 8 -or ($pos + $len) -gt $b.Length) {
        $fails += "icns: entry $type at $pos claims $len bytes, past the end"
        break
    }
    $payloadOff = $pos + 8
    $payloadLen = $len - 8
    $isPng = Is-Png $b $payloadOff
    $sz = if ($isPng) { Png-Size $b $payloadOff } else { @(0, 0) }
    if ($isPng -and $sz[0] -ne $sz[1]) { $fails += "icns: $type payload is not square" }
    $seen += [pscustomobject]@{ Type = $type; Off = $pos; Len = $payloadLen; Px = $sz[0] }
    $pos += $len
}
foreach ($e in $seen) { "  {0}  off {1,6}  {2,7} bytes  {3}x{3}" -f $e.Type, $e.Off, $e.Len, $e.Px }
if ($seen.Count -eq 0) { $fails += "icns: no entries parsed" }
$nonPng = @($seen | Where-Object { $_.Px -eq 0 })
if ($nonPng.Count -gt 0) { $fails += "icns: $($nonPng.Count) entries are not PNG payloads" }

# ------------------------------------------------------------------- .ico
$b = [System.IO.File]::ReadAllBytes($IcoPath)
"name: $IcoPath  $($b.Length) bytes"
if ([BitConverter]::ToUInt16($b, 0) -ne 0 -or [BitConverter]::ToUInt16($b, 2) -ne 1) {
    $fails += "ico: header is not reserved=0 type=1"
}
$count = [int][BitConverter]::ToUInt16($b, 4)
"  count: $count"
for ($i = 0; $i -lt $count; $i++) {
    $e = 6 + ($i * 16)
    $w = [int]$b[$e]; $h = [int]$b[$e + 1]
    $planes = [int][BitConverter]::ToUInt16($b, $e + 4)
    $bpp = [int][BitConverter]::ToUInt16($b, $e + 6)
    $bytesIn = [int][BitConverter]::ToUInt32($b, $e + 8)
    $imgOff = [int][BitConverter]::ToUInt32($b, $e + 12)
    $wReal = if ($w -eq 0) { 256 } else { $w }
    $hReal = if ($h -eq 0) { 256 } else { $h }
    $isPng = Is-Png $b $imgOff
    $sz = if ($isPng) { Png-Size $b $imgOff } else { @(0, 0) }
    "  [{0}] {1}x{1}  bpp $bpp  {2} bytes at $imgOff  png={3}  payload {4}x{4}" -f $i, $wReal, $bytesIn, $isPng, $sz[0]
    if ($imgOff + $bytesIn -gt $b.Length) { $fails += "ico: entry $i points past the end" }
    if (-not $isPng) { $fails += "ico: entry $i payload is not a PNG" }
    if ($sz[0] -ne $wReal -or $sz[1] -ne $hReal) {
        $fails += "ico: entry $i directory says ${wReal}x${hReal}, the PNG is $($sz[0])x$($sz[1])"
    }
    if ($planes -ne 1 -or $bpp -ne 32) { $fails += "ico: entry $i is not 1 plane / 32 bpp" }
}

if ($fails.Count -gt 0) {
    "FAILURES:"
    $fails | ForEach-Object { "  $_" }
    exit 1
}
"OK: both files parse as their formats specify."
