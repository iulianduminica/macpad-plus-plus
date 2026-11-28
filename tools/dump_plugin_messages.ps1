<#
  dump_plugin_messages.ps1 - audit Notepad++'s plugin message surface.

  A plugin is a third-party DLL that calls the editor through window messages:
  `NPPM_*` sent to the Notepad++ main window, plus `NPPMSG_*` sent back to a
  plugin's own window. The set is the ABI. A message the host does not answer is
  a plugin feature that silently does nothing, and the plugin has no way to say
  so - which is why this surface is worth enumerating rather than sampling.

  The list is Notepad++'s own: every `#define NPPM_` in the vendored `resource.h`,
  with its numeric value. The join is against MacPad++'s host, which is checked
  for the message name in the code that dispatches it.
#>
param(
    [string]$MacpadRoot = "$PSScriptRoot\..",
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
$hdr = "$MacpadRoot\parity\upstream\Notepad_plus_msgs.h"
foreach ($p in @($hdr)) {
    if (-not (Test-Path $p)) { Write-Output "FATAL: missing fixture $p"; exit 1 }
}

# --- the message ids ----------------------------------------------------------
# Values are nested macros again (WM_USER + 0, + 1, ...), so evaluate them the way
# dump_toolbar.ps1 does.
$defs = @{}
foreach ($l in [System.IO.File]::ReadAllLines($hdr, [System.Text.Encoding]::UTF8)) {
    if ($l -match '^\s*#define\s+(\w+)\s+(.+?)\s*$') { $defs[$Matches[1]] = $Matches[2].Trim() }
}
function Eval([string]$name, [hashtable]$cache, $stack) {
    if ($cache.ContainsKey($name)) { return $cache[$name] }
    if ($stack -contains $name) { throw "cyclic macro: $name" }
    if (-not $defs.ContainsKey($name)) { return 0 }
    $toks = @(($defs[$name] -replace '[()]', ' ') -split '\s+' | Where-Object { $_ })
    $sum = 0
    $pending = $null
    foreach ($tk in $toks) {
        if ($tk -match '^\d+$') { $v = [int]$tk }
        elseif ($tk -eq 'WM_USER') { $v = 0x0400 }
        elseif ($tk -eq 'WM_APP') { $v = 0x8000 }
        elseif ($tk -eq 'NPPMSG') { $v = Eval 'NPPMSG' $cache (@($stack) + @($name)) }
        elseif ($tk -eq 'RUNCOMMAND_USER') { $v = Eval 'RUNCOMMAND_USER' $cache (@($stack) + @($name)) }
        elseif ($tk -eq 'NOTEPADPLUS_USER_INTERNAL') { $v = Eval 'NOTEPADPLUS_USER_INTERNAL' $cache (@($stack) + @($name)) }
        elseif ($tk -in @('+', '-', '*')) { $pending = $tk; continue }
        else { $v = Eval $tk $cache (@($stack) + @($name)) }
        if ($pending -eq '+') { $sum += $v } elseif ($pending -eq '-') { $sum -= $v } elseif ($pending -eq '*') { $sum *= $v } else { $sum += $v }
        $pending = $null
    }
    $cache[$name] = $sum
    return $sum
}
$cache = @{}
$msgs = @()
foreach ($k in $defs.Keys) {
    if ($k -like 'NPPM_*') { $msgs += [pscustomobject]@{ Name = $k; Value = (Eval $k $cache @()) } }
}
if ($msgs.Count -lt 80) { Write-Output "FATAL: only $($msgs.Count) messages parsed"; exit 1 }
$msgs = @($msgs | Sort-Object Value, Name)

# --- MacPad++'s host ----------------------------------------------------------
# The join is against the HANDLED list in messages.rs, not a name search across
# every Rust file. The search counted a `pub const NPPM_X` declaration as handling
# NPPM_X, and four docking-module messages - DMMSHOW, DMMHIDE, DMMUPDATEDISPINFO,
# DMMREGASDCKDLG - are declared and never answered, so it reported 112 handled
# where the host answers 108. A declared message is one a plugin can send and
# get nothing back from, which is the failure this audit exists to catch:
# declaring it must not count as closing it. HANDLED is the list the crate's
# own sweep test walks, asserting every entry returns an Answer, so joining
# to it inherits that guarantee.
$srcFiles = @(Get-ChildItem "$MacpadRoot\crates","$MacpadRoot\app" -Recurse -Filter '*.rs' -ErrorAction SilentlyContinue)
$all = ($srcFiles | ForEach-Object { [System.IO.File]::ReadAllText($_.FullName, [System.Text.Encoding]::UTF8) }) -join "`n"

$ml = [System.IO.File]::ReadAllLines("$MacpadRoot\crates\plugins\src\messages.rs", [System.Text.Encoding]::UTF8)
$hstart = -1
for ($i = 0; $i -lt $ml.Count; $i++) { if ($ml[$i].Trim().StartsWith('pub const HANDLED')) { $hstart = $i; break } }
if ($hstart -lt 0) { Write-Output 'FATAL: no HANDLED list in messages.rs'; exit 1 }
$hstop = -1
for ($i = $hstart + 1; $i -lt $ml.Count; $i++) { if ($ml[$i].Trim() -eq '];') { $hstop = $i; break } }
if ($hstop -lt 0) { Write-Output 'FATAL: the HANDLED list never closes'; exit 1 }
$handledNames = @{}
for ($i = $hstart + 1; $i -lt $hstop; $i++) {
    $t = $ml[$i].Trim().TrimEnd(',')
    if ($t -match '^NPPM_[A-Z0-9_]+$') { $handledNames[$t] = $true }
}
if ($handledNames.Count -lt 50) { Write-Output "FATAL: HANDLED has only $($handledNames.Count) entries"; exit 1 }

$out = @()
$handled = 0
foreach ($m in $msgs) {
    $hit = $handledNames.ContainsKey($m.Name)
    if ($hit) { $handled++ }
    $out += "MESSAGE`t$($m.Name)`t0x{0:X}`t$(if ($hit) { 'impl' } else { 'gap' })" -f $m.Value
}
# A name in HANDLED that the header does not define is an invented constant,
# which is the failure this audit caught three times earlier in the project.
$invented = @()
foreach ($k in $handledNames.Keys) {
    $found = $false
    foreach ($m in $msgs) { if ($m.Name -eq $k) { $found = $true; break } }
    if (-not $found) { $invented += $k }
}
$out = @("SUMMARY`t$($msgs.Count) plugin messages`t$handled handled`t$($msgs.Count - $handled) not handled`t$($handledNames.Count) in HANDLED`t$($invented.Count) invented") + $out
$text = $out -join "`n"
if ($Quiet) {
    $dest = Join-Path $env:TEMP "plugin_messages.tsv"
    [System.IO.File]::WriteAllText($dest, $text + "`n", (New-Object System.Text.UTF8Encoding $false))
    Write-Output "wrote $dest ($($msgs.Count) messages, $handled handled)"
} else {
    Write-Output $text
}
