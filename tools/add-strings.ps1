# Add missing keys to a MacPad++ dictionary, keeping the file's formatting.
#
#   powershell -File tools\add-strings.ps1 -Lang de -EntriesPath tools\de-new.tsv
#
# Entries are "key<TAB>value" lines. Values must not contain ASCII double
# quotes: the dictionaries use typographic quotes, so no escaping is needed.
param(
    [Parameter(Mandatory = $true)][string]$Lang,
    [Parameter(Mandatory = $true)][string]$EntriesPath
)

$ErrorActionPreference = 'Stop'
$Entries = @(Get-Content $EntriesPath -Encoding UTF8)
$path = Join-Path $PSScriptRoot "..\localization\$Lang.json"
$path = (Resolve-Path $path).Path

$t = [System.IO.File]::ReadAllText($path, [System.Text.Encoding]::UTF8)
$idx = $t.LastIndexOf("`n  }")
if ($idx -lt 0) { throw "cannot find the close of the strings block in $path" }
$head = $t.Substring(0, $idx).TrimEnd()
$tail = $t.Substring($idx).TrimStart("`n")
if (-not $head.EndsWith(',')) { $head = $head + ',' }

$lines = foreach ($e in $Entries) {
    if (-not $e.Trim()) { continue }
    $k, $v = $e -split "`t", 2
    if (-not $v) { throw "entry without a value: $e" }
    if ($v.Contains('"')) { throw "value contains an ASCII quote (use typographic quotes): $k" }
    '    "' + $k + '": "' + $v + '"'
}
$out = $head + "`n" + ($lines -join ",`n") + "`n" + $tail
[System.IO.File]::WriteAllText($path, $out, (New-Object System.Text.UTF8Encoding $false))

# Validate: it must parse, and the new keys must be present.
$parsed = Get-Content $path -Raw | ConvertFrom-Json
$added = 0
foreach ($e in $Entries) {
    if (-not $e.Trim()) { continue }
    $k = ($e -split "`t", 2)[0]
    if ($parsed.strings.PSObject.Properties.Name -contains $k) { $added++ }
}
Write-Output "$path : +$added keys, total $($parsed.strings.PSObject.Properties.Name.Count)"
