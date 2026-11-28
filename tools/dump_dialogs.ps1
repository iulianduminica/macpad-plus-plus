<#
  dump_dialogs.ps1 — extract every dialog and every control from Notepad++'s
  resource scripts, as TSV.

  Why this exists: the menu audit covers MENUITEM ids, and 486 of those are
  classified. A dialog control is not a menu item. Notepad++'s Preferences alone
  is 18 pages of checkboxes, radio buttons, sliders and combo boxes, and none of
  them appear in a single menu row - so an audit that stops at the menu says
  nothing about them.

  The vendored `parity/Notepad_plus.rc` contains 8 dialogs. Notepad++ keeps the
  rest in per-control .rc files, which are vendored under `parity/upstream/`.
  This tool reads all of them. It fails loudly if the fixture is missing,
  because a silently-empty inventory is the failure mode this project has been
  bitten by repeatedly.
#>
param(
    [string]$MacpadRoot = "$PSScriptRoot\..",
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'

$main = "$MacpadRoot\parity\Notepad_plus.rc"
$upstream = "$MacpadRoot\parity\upstream"
foreach ($p in @($main, $upstream)) {
    if (-not (Test-Path $p)) {
        Write-Output "FATAL: missing audit fixture: $p"
        exit 1
    }
}
$rcFiles = @((Get-Item $main).FullName)
$rcFiles += @(Get-ChildItem $upstream -Filter '*.rc' | ForEach-Object { $_.FullName })
if ($rcFiles.Count -lt 20) {
    Write-Output "FATAL: only $($rcFiles.Count) resource scripts found; expected the full set"
    exit 1
}

function Parse-Dialogs([string[]]$lines, [string]$origin) {
    $blocks = @()
    $i = 0
    while ($i -lt $lines.Count) {
        if ($lines[$i] -match '^\s*([A-Za-z_][\w]*)\s+DIALOG(EX)?\s+(-?\d+)\s*,\s*(-?\d+)\s*,\s*(-?\d+)\s*,\s*(-?\d+)') {
            $name = $Matches[1]
            $w = [int]$Matches[5]; $h = [int]$Matches[6]
            $depth = 0
            $j = $i
            $body = @()
            while ($j -lt $lines.Count) {
                $t = $lines[$j].Trim()
                if ($t -eq 'BEGIN') { $depth++ }
                elseif ($t -eq 'END') { $depth--; if ($depth -eq 0) { break } }
                elseif ($depth -gt 0) { $body += $t }
                $j++
            }
            $blocks += [pscustomobject]@{ Name = $name; W = $w; H = $h; Body = $body; Origin = $origin }
            $i = $j
        }
        $i++
    }
    return $blocks
}

$blocks = @()
foreach ($f in $rcFiles) {
    $lines = [System.IO.File]::ReadAllLines($f, [System.Text.Encoding]::UTF8)
    $blocks += @(Parse-Dialogs $lines (Split-Path $f -Leaf))
}
if ($blocks.Count -lt 30) {
    Write-Output "FATAL: only $($blocks.Count) dialogs parsed; the fixture is probably truncated"
    exit 1
}

$rows = @()
foreach ($b in $blocks) {
    $caption = ''
    foreach ($l in $b.Body) {
        if ($l -match '^CAPTION\s+"((?:[^"\\]|\\.)*)"') { $caption = $Matches[1]; break }
    }
    foreach ($l in $b.Body) {
        if ($l.StartsWith('//')) { continue }
        # Control lines are `KIND "text",id,x,y,w,h[,style]` or `KIND id,x,y,w,h[,style]`
        # (EDITTEXT, LISTBOX, ICON and GROUPBOX-with-no-text omit the text).
        $m = [regex]::Match($l, '^([A-Z][A-Z0-9_]*)\s+(.*)$')
        if (-not $m.Success) { continue }
        $kind = $m.Groups[1].Value
        if ($kind -in @('STYLE', 'EXSTYLE', 'FONT', 'CAPTION', 'MENU', 'END', 'BEGIN')) { continue }
        $rest = $m.Groups[2].Value
        $label = ''
        $id = ''
        if ($rest -match '^"((?:[^"\\]|\\.)*)"\s*,\s*([A-Za-z_][\w]*)') {
            $label = $Matches[1]; $id = $Matches[2]
        }
        elseif ($rest -match '^([A-Za-z_][\w]*)\s*,') {
            $id = $Matches[1]
        }
        if (-not $id) { continue }
        if ($id -eq 'IDC_STATIC' -and -not $label) { continue }
        $rows += [pscustomobject]@{ Dialog = $b.Name; Caption = $caption; Kind = $kind; Id = $id; Label = $label; Origin = $b.Origin }
    }
}

$out = @()
$out += "SUMMARY`t$($blocks.Count) dialogs`t$($rows.Count) controls`t$($rcFiles.Count) resource scripts"
foreach ($r in $rows) {
    $lab = $r.Label -replace "`t", ' '
    $cap = $r.Caption -replace "`t", ' '
    $out += "CONTROL`t$($r.Dialog)`t$($r.Kind)`t$($r.Id)`t$($lab)`t$($cap)`t$($r.Origin)"
}
$text = $out -join "`n"
if (-not $Quiet) { Write-Output $text }
return $text
