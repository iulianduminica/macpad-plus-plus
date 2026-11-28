<#
  dump_shortcuts.ps1 — extract Notepad++'s default keyboard shortcuts and check
  each against MacPad++'s keymap.

  The table lives in Parameters.cpp as `{ VK_N, IDM_FILE_NEW, true, false, false,
  nullptr }`: a virtual key, a command id, and the Ctrl / Alt / Shift flags. Those
  are the bindings a new install has, so they are the ones a user who switches
  from Notepad++ reaches for without looking.

  The join is on the command id, resolved through menuCmdID.h the same way
  dump_toolbar.ps1 does, and then through MacPad++'s own id strings.
#>
param(
    [string]$MacpadRoot = "$PSScriptRoot\..",
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
$src = "$MacpadRoot\parity\upstream\Parameters.cpp"
$cmdh = "$MacpadRoot\parity\upstream\menuCmdID.h"
foreach ($p in @($src, $cmdh)) {
    if (-not (Test-Path $p)) { Write-Output "FATAL: missing fixture $p"; exit 1 }
}

# --- resolve the ids, exactly as dump_toolbar.ps1 does ------------------------
$defs = @{}
foreach ($f in @($cmdh, "$MacpadRoot\parity\upstream\resource.h")) {
    if (-not (Test-Path $f)) { continue }
    foreach ($l in [System.IO.File]::ReadAllLines($f, [System.Text.Encoding]::UTF8)) {
        if ($l -match '^\s*#define\s+(ID[MGR]\w*)\s+(.+?)\s*$') { $defs[$Matches[1]] = $Matches[2].Trim() }
    }
}
function Eval([string]$name, [hashtable]$cache, $stack) {
    if ($cache.ContainsKey($name)) { return $cache[$name] }
    if ($stack -contains $name) { throw "cyclic macro: $name" }
    if (-not $defs.ContainsKey($name)) { return 0 }
    $toks = @(($defs[$name] -replace '[()]', ' ') -split '\s+' | Where-Object { $_ })
    $sum = 0
    foreach ($tk in $toks) {
        if ($tk -match '^\d+$') { $sum += [int]$tk; continue }
        if ($tk -eq '+' -or $tk -eq '-' -or $tk -eq '*') { continue }
        $sum += Eval $tk $cache (@($stack) + @($name))
    }
    $cache[$name] = $sum
    return $sum
}
$cache = @{}
foreach ($k in @($defs.Keys)) { [void](Eval $k $cache @()) }
$byValue = @{}
foreach ($k in $cache.Keys) { if ($k -match '^IDM_') { $byValue[$cache[$k]] = $k } }
if ($byValue.Count -lt 300) { Write-Output "FATAL: resolved only $($byValue.Count) ids"; exit 1 }

# --- the shortcut table -------------------------------------------------------
$txt = [System.IO.File]::ReadAllText($src, [System.Text.Encoding]::UTF8)
$rows = @([regex]::Matches($txt, '\{\s*(VK_\w+|KEYCODE_\w+|0x[0-9A-Fa-f]+)\s*,\s*(IDM_\w+)\s*,\s*(true|false)\s*,\s*(true|false)\s*,\s*(true|false)'))
if ($rows.Count -lt 60) { Write-Output "FATAL: only $($rows.Count) shortcut rows parsed"; exit 1 }

# --- MacPad++'s keymap: the default bindings, by command id string ------------
$km = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\keymap.rs")
# cargo fmt breaks a long call across lines, so a per-line pattern sees only the
# first line of each. Collapse every `ins…( … )` call onto one line first; the
# audit reads calls, not formatting.
$km = [regex]::Replace($km, '(?s)\b(ins_keep\()\s*&mut map,\s*(true|false)\s*,\s*(true|false)\s*,\s*(true|false)\s*,\s*([A-Za-z0-9_]+)\s*,\s*(Command::[A-Z][A-Za-z0-9]*)\s*\)', {
    param($m)
    "ins_keep(&mut map, $($m.Groups[2].Value), $($m.Groups[3].Value), $($m.Groups[4].Value), $($m.Groups[5].Value), $($m.Groups[6].Value))"
})
$km = [regex]::Replace($km, '(?s)\b(ins\()\s*(true|false)\s*,\s*(true|false)\s*,\s*(true|false)\s*,\s*([A-Za-z0-9_]+)\s*,\s*(Command::[A-Z][A-Za-z0-9]*)\s*\)', {
    param($m)
    "ins($($m.Groups[2].Value), $($m.Groups[3].Value), $($m.Groups[4].Value), $($m.Groups[5].Value), $($m.Groups[6].Value))"
})
$ours = @{}
foreach ($m in [regex]::Matches($km, '(?m)^\s*([A-Z][A-Za-z0-9]*)\s*=>\s*"([a-z_0-9]+)"\s*,?\s*$')) {
    $ours[$m.Groups[1].Value] = $m.Groups[2].Value
}
# The default chord table: `ins(ctrl, alt, shift, Key, Command)` calls in
# keymap.rs's `default_map`. That is the shape the compiled-in defaults use, so
# the join is against the real table, not against a string format.
$defaults = @{}
# Both inserters bind a default chord: `ins` overwrites, `ins_keep` binds only an
# unclaimed key. The audit has to see both, or a chord added through the
# non-clobbering one is reported as missing. The two shapes are matched
# separately, and each pattern stays inside one call - a single pattern with `s`
# set lets `.*?` run across calls and pair a key with the next line's command.
$insPat = '(?m)ins\(\s*(true|false)\s*,\s*(true|false)\s*,\s*(true|false)\s*,\s*([A-Za-z0-9_]+)\s*,\s*Command::([A-Z][A-Za-z0-9]*)\s*\)'
$keepPat = '(?m)ins_keep\(\s*&mut map,\s*(true|false)\s*,\s*(true|false)\s*,\s*(true|false)\s*,\s*([A-Za-z0-9_]+)\s*,\s*Command::([A-Z][A-Za-z0-9]*)\s*\)'
foreach ($pat in @($insPat, $keepPat)) {
foreach ($m in [regex]::Matches($km, $pat)) {
    $cmd = $m.Groups[5].Value
    if (-not $defaults.ContainsKey($cmd)) {
        $chord = ('{0}{1}{2}{3}' -f `
            $(if ($m.Groups[1].Value -eq 'true') { 'Ctrl+' } else { '' }),
            $(if ($m.Groups[2].Value -eq 'true') { 'Alt+' } else { '' }),
            $(if ($m.Groups[3].Value -eq 'true') { 'Shift+' } else { '' }),
            $m.Groups[4].Value)
        $defaults[$cmd] = $chord
    }
}
}
# The Edit-menu text operations are bound from their own table, where each row
# carries `accel: Some((ctrl, alt, shift, "Key"))`. They are commands like every
# other, so the audit has to read them too - a chord that lives in a table the
# extractor cannot see is a chord the audit reports as missing.
$lc = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\linecommands.rs")
foreach ($m in [regex]::Matches($lc, '(?ms)id:\s*"([a-z_0-9]+)".*?accel:\s*Some\(\(\s*(true|false)\s*,\s*(true|false)\s*,\s*(true|false)\s*,\s*"([A-Za-z0-9_]+)"\s*\)\)')) {
    $id = $m.Groups[1].Value
    if (-not $defaults.ContainsKey($id)) {
        $chord = ('{0}{1}{2}{3}' -f `
            $(if ($m.Groups[2].Value -eq 'true') { 'Ctrl+' } else { '' }),
            $(if ($m.Groups[3].Value -eq 'true') { 'Alt+' } else { '' }),
            $(if ($m.Groups[4].Value -eq 'true') { 'Shift+' } else { '' }),
            $m.Groups[5].Value)
        $defaults[$id] = $chord
    }
}

# The menu audit's map: upstream id -> verdict.
$map = @{}
foreach ($l in (Get-Content "$MacpadRoot\tools\parity_map.tsv" -Encoding UTF8)) {
    if (-not $l -or $l.StartsWith('#')) { continue }
    $c = $l -split "`t"
    if ($c.Count -ge 2) { $map[$c[0]] = $c[1] }
}

$out = @()
$out += "SUMMARY`t$($rows.Count) default shortcuts`t$($byValue.Count) resolved ids`t$($defaults.Count) MacPad++ default chords"
# The upstream command id maps to a MacPad++ command name by the menu audit's
# `our_command` column; that is the join key.
$implOf = @{}
foreach ($l in (Get-Content "$MacpadRoot\tools\parity_map.tsv" -Encoding UTF8)) {
    if (-not $l -or $l.StartsWith('#')) { continue }
    $c = $l -split "`t"
    if ($c.Count -ge 3) { $implOf[$c[0]] = $c[2] }
}
foreach ($m in $rows) {
    $vk = $m.Groups[1].Value
    $idm = $m.Groups[2].Value
    $ctrl = $m.Groups[3].Value -eq 'true'
    $alt = $m.Groups[4].Value -eq 'true'
    $shift = $m.Groups[5].Value -eq 'true'
    $verdict = if ($map.ContainsKey($idm)) { $map[$idm] } else { 'NOT_IN_MENU_AUDIT' }
    # The MacPad++ command this upstream id maps to, and the chord it binds by
    # default. A row with a chord on the upstream side and none on ours is the
    # gap this audit is looking for.
    $impl = if ($implOf.ContainsKey($idm)) { $implOf[$idm] } else { '' }
    $chord = if ($impl -and $defaults.ContainsKey($impl)) { $defaults[$impl] } else { '' }
    $out += "SHORTCUT`t$vk`t$ctrl`t$alt`t$shift`t$idm`t$verdict`t$impl`t$chord"
}
$text = $out -join "`n"
if ($Quiet) {
    # Write to a file rather than returning a string: a caller that pipes this to
    # Set-Content gets one line containing every row, and the audit then counts
    # 3 411 "rows" for a table of 379.
    $dest = Join-Path $env:TEMP "shortcuts.tsv"
    [System.IO.File]::WriteAllText($dest, $text + "`n", (New-Object System.Text.UTF8Encoding $false))
    Write-Output "wrote $dest ($($rows.Count) shortcuts)"
} else {
    Write-Output $text
}
