# Audit: what does Notepad++'s own menu contain, and does MacPad++ have it?
#
# This answers "is the translation complete?" with the file that is the
# authority, not with a recollection. It walks the menu resource in
# Notepad_plus.rc, keeping the POPUP nesting so a command is reported with the
# menu it lives in, then matches each item against the commands MacPad++
# implements.
#
# Matching is on the command ID (IDM_*), not the label: labels are translated,
# reworded and abbreviated, and a label match would report a gap for every place
# we worded something better.
param(
    [Parameter(Mandatory = $true)][string]$RcPath,
    [Parameter(Mandatory = $true)][string]$CommandsRs
)

$rc = [System.IO.File]::ReadAllText($RcPath)
$lines = $rc -split "`r?`n"

# The main menu resource. The name comes BEFORE the keyword, so a
# `^\d+\s+MENU$` pattern finds nothing in this file.
$hdr = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^IDR_M30_MENU\s+MENU\s*$') { $hdr = $i; break }
}
if ($hdr -lt 0) { throw "no 'IDR_M30_MENU MENU' in $RcPath" }

$stack = New-Object System.Collections.Generic.List[string]
$items = @()
# Depth of BEGIN blocks. The resource's own BEGIN is depth 1; its END is the
# column-0 END that closes the resource.
$depth = 0
$done = $false
for ($i = $hdr; $i -lt $lines.Count -and -not $done; $i++) {
    $t = $lines[$i].Trim()
    if ($i -gt $hdr -and $lines[$i] -match '^END\s*$') { $done = $true; continue }

    if ($t -match '^POPUP\s+"((?:[^"\\]|\\.)*)"') {
        $stack.Add([regex]::Match($t, '"((?:[^"\\]|\\.)*)"').Groups[1].Value)
        continue
    }
    if ($t -match '^BEGIN\s*$') { continue }
    if ($t -match '^END\s*$') {
        # A nested END closes the innermost POPUP. The resource's own END is
        # caught by the column-0 test above.
        if ($stack.Count -gt 0) { $stack.RemoveAt($stack.Count - 1) }
        continue
    }
    if ($t -match '^MENUITEM\s+SEPARATOR') { continue }
    if ($t -match '^MENUITEM') {
        $label = [regex]::Match($t, '"((?:[^"\\]|\\.)*)"').Groups[1].Value
        # The id is the trailing token; the label and id are separated by a comma
        # and the label may contain commas, so take the last field.
        $id = ''
        $m = [regex]::Match($t, ',\s*([A-Za-z_][A-Za-z0-9_]*)\s*$')
        if ($m.Success) { $id = $m.Groups[1].Value }
        $items += [pscustomobject]@{
            Menu  = (($stack -join ' > ') -replace '^&', '')
            Label = $label
            Id    = $id
            Line  = $i + 1
        }
        continue
    }
}

"upstream MENUITEM entries parsed: $($items.Count)"
$withId = @($items | Where-Object { $_.Id -ne '' })
"  with a command id: $($withId.Count)"
$uniq = @($withId | ForEach-Object { $_.Id } | Sort-Object -Unique)
"  distinct command ids: $($uniq.Count)"

# MacPad++'s command list: the variants of `pub enum Command`.
$cmds = [System.IO.File]::ReadAllText($CommandsRs)
$enumStart = $cmds.IndexOf('pub enum Command')
if ($enumStart -lt 0) { throw "no 'pub enum Command' in $CommandsRs" }
$enumBody = $cmds.Substring($enumStart)
$stop = $enumBody.IndexOf("`n}")
$enumBody = $enumBody.Substring(0, $stop)
$ours = @([regex]::Matches($enumBody, '(?m)^\s{4}([A-Z][A-Za-z0-9_]*)') | ForEach-Object { $_.Groups[1].Value })
"MacPad++ commands: $($ours.Count)"

# The bridge. Upstream's ids are IDM_<MENU>_<NAME> - the menu name is part of the
# id, so IDM_FILE_NEW and our `New` are the same command with different words in
# front. Strip the prefix keyword, then compare on the remaining letters.
$prefixes = @(
    'FILE','EDIT','SEARCH','VIEW','ENCODING','LANG','MACRO','RUN','TOOLS','HELP',
    'WINDOW','WINDOWS','PLUGINS','SCINT','DOCUMENT','BUFFER','MISC','MARK'
)
function Norm($s) {
    $x = ($s -replace '^IDM_', '' -replace '^ITEMID_', '' -replace '^CMD_', '')
    $parts = $x -split '_'
    # Drop leading tokens that name the menu, not the command.
    while ($parts.Count -gt 1 -and ($prefixes -contains $parts[0].ToUpper())) {
        $parts = @($parts | Select-Object -Skip 1)
    }
    return (($parts -join '') -replace '[^a-z0-9]', '').ToLower()
}
$ourNorm = @{}
foreach ($o in $ours) { $ourNorm[(Norm $o)] = $o }

$missing = New-Object System.Collections.Generic.List[object]
$have = 0
foreach ($it in $withId) {
    $n = Norm $it.Id
    if ($ourNorm.ContainsKey($n)) { $have++; continue }
    $missing.Add($it)
}
"matched by id: $have"
"not matched:   $($missing.Count)"
""
"=== unmatched, grouped by top-level menu ==="
$missing | Group-Object { (($_.Menu -split ' > ')[0]) } | Sort-Object Count -Descending | ForEach-Object {
    "  {0,-24} {1}" -f $_.Name, $_.Count
}
""
"=== the full unmatched list ==="
foreach ($m in ($missing | Sort-Object { $_.Menu }, { $_.Label })) {
  "  {0,-30} {1,-46} {2}" -f $m.Menu, ($m.Label -replace '&',''), $m.Id
}
