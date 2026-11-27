# Match the dumped upstream inventory against everything MacPad++ implements, and
# emit the residue for a human to classify.
#
# The automatic match is a filter, never a verdict. Upstream ids and MacPad++
# names are different words for the same thing (IDM_EDIT_DUP_LINE is
# DuplicateLine), so a string match over-reports gaps; the answer comes from
# classifying the residue by hand. What this script buys is that the residue is
# small enough to read.
param(
    [Parameter(Mandatory = $true)][string]$UpstreamTsv,
    [Parameter(Mandatory = $true)][string]$MacpadRoot,
    [Parameter(Mandatory = $true)][string]$OutPath
)

# --- the MacPad++ inventory ------------------------------------------------
# Two command surfaces: the Command enum, and the line-operations table whose
# entries are addressed by string id. An audit that reads only the enum reports
# 40 real features as missing.
$cmdRs = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\commands.rs")
$variants = @([regex]::Matches($cmdRs, '(?m)^\s{4}([A-Z][A-Za-z0-9_]*)') | ForEach-Object { $_.Groups[1].Value })
$variants = @($variants | Sort-Object -Unique)

$lineRs = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\linecommands.rs")
$lineIds = @([regex]::Matches($lineRs, '(?m)^\s*id:\s*"([a-z_0-9]+)"') | ForEach-Object { $_.Groups[1].Value })
$lineIds = @($lineIds | Sort-Object -Unique)

# Every word that appears in any MacPad++ command name, lowercased. Matching on
# the token set catches the cases where the words are the same and the order is
# not: IDM_EDIT_TRIMTRAILING -> trim_trailing, Command::TrimTrailingSpace.
$tokens = @{}
foreach ($v in $variants) {
    foreach ($w in [regex]::Matches($v, '[A-Z][a-z0-9]*')) { $tokens[$w.Value.ToLower()] = $v }
}
foreach ($i in $lineIds) {
    foreach ($w in ($i -split '_')) { if ($w) { $tokens[$w] = $i } }
}

# Menu prefixes that carry no meaning: IDM_FILE_NEW and IDM_EDIT_LINE_UP name the
# menu they live in, not the command.
$PREFIXES = @('IDM', 'ITEMID', 'CMD', 'ID', 'FILE', 'EDIT', 'SEARCH', 'VIEW', 'ENCODING',
    'LANG', 'MACRO', 'RUN', 'TOOLS', 'HELP', 'WINDOW', 'WINDOWS', 'PLUGINS', 'SCINT',
    'DOCUMENT', 'BUFFER', 'MISC', 'MARK', 'FOLD', 'SPLIT', 'GOTO', 'SORT', 'SELECT',
    'TEXT', 'LINE', 'COLUMN', 'MOVE', 'COPY', 'INSERT', 'TOGGLE', 'SHOW', 'HIDE', 'DO')

function Normalize([string]$id) {
    $parts = @(($id -split '_') | Where-Object { $_ })
    # Advance an index rather than re-slicing. `$parts[1..($parts.Count - 1)]`
    # looks right and is not: when Count is 1 the range is `1..0`, and
    # PowerShell counts DOWNWARD, so the slice returns two elements and the loop
    # never terminates.
    $k = 0
    while ($k -lt $parts.Count -and $PREFIXES -contains ([string]$parts[$k]).ToUpper()) { $k++ }
    if ($k -ge $parts.Count) { return @() }
    return @($parts[$k..($parts.Count - 1)])
}

$rows = Import-Csv -Path $UpstreamTsv -Delimiter "`t" -Header @('kind', 'menu', 'id', 'label')
$rows = @($rows | Select-Object -Skip 1)

$matched = 0
$out = New-Object System.Text.StringBuilder
[void]$out.AppendLine("kind`tmenu`tid`tlabel`thits")
foreach ($r in $rows) {
    if (-not $r.id) { continue }
    $parts = Normalize $r.id
    $hits = New-Object System.Collections.Generic.HashSet[string]
    # An exact snake_case form of the whole remainder is the strongest signal.
    $snake = ($parts | ForEach-Object { $_.ToLower() }) -join '_'
    if ($lineIds -contains $snake) { [void]$hits.Add($snake) }
    # CamelCase of the remainder, compared to the enum.
    $camel = ($parts | ForEach-Object { $_.Substring(0, 1) + $_.Substring(1).ToLower() }) -join ''
    if ($variants -contains $camel) { [void]$hits.Add($camel) }
    # Any token match: weak, and the reason this is a filter not a verdict.
    foreach ($p in $parts) {
        $w = $p.ToLower()
        if ($w.Length -gt 3 -and $tokens.ContainsKey($w)) { [void]$hits.Add($tokens[$w]) }
    }
    if ($hits.Count -gt 0) { $matched++ }
    [void]$out.AppendLine("$($r.kind)`t$($r.menu)`t$($r.id)`t$($r.label)`t$(@($hits) -join ',')")
}
[System.IO.File]::WriteAllText($OutPath, $out.ToString(), (New-Object System.Text.UTF8Encoding $false))

$menuRows = @($rows | Where-Object { $_.kind -eq 'MENU' -and $_.id })
$noHit = @()
foreach ($r in $menuRows) {
    $parts = Normalize $r.id
    $snake = ($parts | ForEach-Object { $_.ToLower() }) -join '_'
    $camel = ($parts | ForEach-Object { $_.Substring(0, 1) + $_.Substring(1).ToLower() }) -join ''
    $hit = ($lineIds -contains $snake) -or ($variants -contains $camel)
    if (-not $hit) {
        foreach ($p in $parts) { $w = $p.ToLower(); if ($w.Length -gt 3 -and $tokens.ContainsKey($w)) { $hit = $true; break } }
    }
    if (-not $hit) { $noHit += $r }
}
"MacPad++ commands: enum=$($variants.Count) lineops=$($lineIds.Count) tokens=$($tokens.Count)"
"upstream menu items: $($menuRows.Count)   with a token hit: $($menuRows.Count - $noHit.Count)   residue: $($noHit.Count)"
"upstream dialog controls: $(@($rows | Where-Object { $_.kind -like 'DLG:*' -and $_.id }).Count)"
"wrote $OutPath"
