<#
  dump_toolbar.ps1 — extract Notepad++'s toolbar buttons and check each against
  MacPad++'s command inventory.

  The toolbar is a real surface. A command with no menu item and no toolbar button
  is unreachable; a toolbar button whose command MacPad++ does not implement is a
  gap no menu audit shows. The buttons carry the same numeric command ids as the
  menu items, so the check joins the button list against menuCmdID.h.

  menuCmdID.h defines ids as nested expressions - IDM_FILE_NEW is (IDM_FILE + 1),
  IDM_FILE is (IDM + 1000), IDM is 40000 - so the numbers are evaluated from the
  header itself rather than assumed. Getting one base wrong would shift every id
  in a whole menu, and the join would then report the whole toolbar as missing.
#>
param(
    [string]$MacpadRoot = "$PSScriptRoot\..",
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
$xml = "$MacpadRoot\parity\upstream\toolbarButtonsConf_example.xml"
$cmdh = "$MacpadRoot\parity\upstream\menuCmdID.h"
foreach ($p in @($xml, $cmdh)) {
    if (-not (Test-Path $p)) { Write-Output "FATAL: missing fixture $p"; exit 1 }
}

# --- evaluate the header's macros --------------------------------------------
$defs = @{}
foreach ($f in @($cmdh, "$MacpadRoot\parity\upstream\resource.h")) {
    if (-not (Test-Path $f)) { continue }
    foreach ($l in [System.IO.File]::ReadAllLines($f, [System.Text.Encoding]::UTF8)) {
        if ($l -match '^\s*#define\s+(ID[MGR]\w*)\s+(.+?)\s*$') {
            $defs[$Matches[1]] = $Matches[2].Trim()
        }
    }
}
if ($defs.Count -lt 300) { Write-Output "FATAL: the headers yielded only $($defs.Count) defines"; exit 1 }

function Eval([string]$name, [hashtable]$cache, $stack) {
    if ($cache.ContainsKey($name)) { return $cache[$name] }
    if ($stack -contains $name) { throw "cyclic macro: $name" }
    if (-not $defs.ContainsKey($name)) { return 0 }
    $expr = $defs[$name] -replace '[()]', ' '
    $toks = @($expr -split '\s+' | Where-Object { $_ })
    $sum = 0
    foreach ($tk in $toks) {
        if ($tk -match '^[\d]+$') { $sum += [int]$tk; continue }
        if ($tk -eq '+' -or $tk -eq '-' -or $tk -eq '*') { continue }
        $sum += Eval $tk $cache (@($stack) + @($name))
    }
    $cache[$name] = $sum
    return $sum
}

$cache = @{}
foreach ($k in @($defs.Keys)) { [void](Eval $k $cache @()) }
$byValue = @{}
foreach ($k in $cache.Keys) {
    if ($k -match '^IDM_') { $byValue[$cache[$k]] = $k }
}
if ($byValue.Count -lt 300) { Write-Output "FATAL: resolved only $($byValue.Count) ids"; exit 1 }

# --- the toolbar --------------------------------------------------------------
$doc = [xml](Get-Content $xml -Raw -Encoding UTF8)
$buttons = @($doc.SelectNodes('//Button'))
if ($buttons.Count -lt 20) { Write-Output "FATAL: only $($buttons.Count) toolbar buttons parsed"; exit 1 }

$out = @()
$out += "SUMMARY`t$($buttons.Count) buttons`t$($byValue.Count) resolved ids"
foreach ($b in $buttons) {
    $n = [int]$b.index
    $id = [int]$b.id
    $name = $b.name
    if ($id -eq 0) { $out += "BUTTON`t$n`t0`tSEPARATOR`t$name"; continue }
    $cmd = if ($byValue.ContainsKey($id)) { $byValue[$id] } else { "UNKNOWN_$id" }
    $out += "BUTTON`t$n`t$id`t$cmd`t$name"
}
$text = $out -join "`n"
if (-not $Quiet) { Write-Output $text }
return $text
