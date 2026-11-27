# Build a locale JSON from the English table plus a translation dictionary.
#
# The rule that makes this safe: a key with no translation is an ERROR, not a
# silent fall back to English. A locale file that is 90% translated looks
# finished in the file list and is not, and the only way to tell is to count.
param(
    [Parameter(Mandatory = $true)][string]$Lang,
    [Parameter(Mandatory = $true)][string]$DictPath,
    [Parameter(Mandatory = $true)][string]$OutPath
)

$root = Split-Path -Parent $PSScriptRoot
$enPath = Join-Path $root "tools\en_keys.tsv"
if (-not [System.IO.File]::Exists($enPath)) {
    # The English table is the list of keys. Without it there is nothing to
    # check the translation against, and the missing-key test below passes
    # trivially - so the script used to write an empty locale file and report
    # success. Refuse instead.
    Write-Host "ERROR: $enPath is missing; refusing to write a locale with no key list to check against."
    Write-Host "Regenerate it from app/src/i18n.rs before running this."
    exit 1
}
$en = @{}
$order = @()
foreach ($line in [System.IO.File]::ReadAllLines($enPath)) {
    if (-not $line.Trim()) { continue }
    $i = $line.IndexOf("`t")
    if ($i -lt 0) { continue }
    $k = $line.Substring(0, $i)
    $v = $line.Substring($i + 1)
    if (-not $en.ContainsKey($k)) { $en[$k] = $v; $order += $k }
}

# A key list this short is a truncated extraction, not the real table. The
# completeness check below can only find gaps relative to what it was given, so
# a short list turns "every key is translated" into a statement about a handful
# of keys - which is exactly how a locale that was 90% translated once passed.
if ($order.Count -lt 100) {
    Write-Host "ERROR: $enPath has only $($order.Count) keys; refusing to write a locale from it."
    exit 1
}

$dict = @{}
if (-not [System.IO.File]::Exists($DictPath)) {
    Write-Host "ERROR: dictionary $DictPath is missing."
    exit 1
}
foreach ($line in [System.IO.File]::ReadAllLines($DictPath)) {
    if (-not $line.Trim() -or $line.StartsWith('#')) { continue }
    $i = $line.IndexOf("`t")
    if ($i -lt 0) { continue }
    $dict[$line.Substring(0, $i)] = $line.Substring($i + 1)
}
if ($dict.Count -lt 100) {
    Write-Host "ERROR: dictionary $DictPath has only $($dict.Count) entries; refusing to write a locale from it."
    exit 1
}

# Keys in the dictionary that are not in English: a typo in a key name is a
# translation that is never shown, which is invisible unless it is reported.
$orphans = $dict.Keys | Where-Object { -not $en.ContainsKey($_) } | Sort-Object
if ($orphans) {
    Write-Host "WARNING: $($orphans.Count) dictionary key(s) are not in the English table:"
    $orphans | Select-Object -First 20 | ForEach-Object { Write-Host "  $_" }
}

$missing = $order | Where-Object { -not $dict.ContainsKey($_) }
if ($missing) {
    # Write the full list to a file: console output gets truncated by callers, and
    # a partial gap list means another round to learn what is left.
    $gapFile = Join-Path $env:TEMP "locale_missing_$Lang.txt"
    [System.IO.File]::WriteAllLines($gapFile, [string[]]$missing, (New-Object System.Text.UTF8Encoding $false))
    Write-Host "ERROR: $($missing.Count) of $($order.Count) keys have no translation for '$Lang' (full list: $gapFile)"
    $missing | Select-Object -First 15 | ForEach-Object { Write-Host "  $_" }
    exit 1
}

$sb = New-Object System.Text.StringBuilder
[void]$sb.AppendLine('{')
[void]$sb.AppendLine("  `"lang`": `"$Lang`",")
[void]$sb.AppendLine('  "strings": {')
for ($n = 0; $n -lt $order.Count; $n++) {
    $k = $order[$n]
    $v = $dict[$k]
    $comma = if ($n -lt $order.Count - 1) { ',' } else { '' }
    [void]$sb.AppendLine("    `"$k`": `"$v`"$comma")
}
[void]$sb.AppendLine('  }')
[void]$sb.AppendLine('}')
[System.IO.File]::WriteAllText($OutPath, $sb.ToString(), (New-Object System.Text.UTF8Encoding $false))
Write-Host "wrote $OutPath with $($order.Count) strings"
