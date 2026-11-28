<#
  verify_dialogs.ps1 — check the dialog parity map.

  The rule that makes the menu audit trustworthy applies here too: a row that
  claims parity must name something that exists in MacPad++'s source. A verifier
  that accepts prose is a list of claims, not a check.

  Three checks:
    1. every upstream dialog is classified exactly once (against the extracted
       inventory, not against a hand-typed count);
    2. every impl / impl_ui / partial row names a function that exists in the app
       source, so a row cannot point at a window that was never written;
    3. a reverse check: a row classified `gap` whose words match something in
       MacPad++'s own inventory is reported, because that is how a false gap is
       found. The reverse check is a heuristic and is allowed to be noisy; what
       it must not be is silent.
#>
param(
    [string]$MapPath = "$PSScriptRoot\dialog_map.tsv",
    [string]$DialogTsv = "",
    [string]$MacpadRoot = "$PSScriptRoot\.."
)
$ErrorActionPreference = 'Stop'

$ps = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
if (-not $DialogTsv) {
    $DialogTsv = Join-Path $env:TEMP "dialogs.tsv"
    & $ps -NoProfile -ExecutionPolicy Bypass -File "$PSScriptRoot\dump_dialogs.ps1" -MacpadRoot $MacpadRoot -Quiet |
        Set-Content $DialogTsv -Encoding UTF8
}
if (-not (Test-Path $DialogTsv)) { Write-Output "FATAL: no dialog inventory at $DialogTsv"; exit 1 }

# --- the inventory, from the fixture -----------------------------------------
$upstream = New-Object System.Collections.Generic.HashSet[string]
$controls = @{}
$fail = 0
foreach ($l in (Get-Content $DialogTsv -Encoding UTF8)) {
    if (-not $l.StartsWith("CONTROL`t")) { continue }
    $c = $l -split "`t"
    if ($c.Count -lt 7) { continue }
    [void]$upstream.Add($c[1])
    if (-not $controls.ContainsKey($c[1])) { $controls[$c[1]] = 0 }
    $controls[$c[1]]++
}
if ($upstream.Count -lt 40) {
    Write-Output "FATAL: the inventory has only $($upstream.Count) dialogs; the fixture is broken"
    exit 1
}

# --- MacPad++'s function inventory -------------------------------------------
$appSrc = @()
Get-ChildItem "$MacpadRoot\app\src" -Filter '*.rs' | ForEach-Object { $appSrc += [System.IO.File]::ReadAllText($_.FullName) }
Get-ChildItem "$MacpadRoot\crates" -Recurse -Filter '*.rs' | ForEach-Object { $appSrc += [System.IO.File]::ReadAllText($_.FullName) }
$allSrc = $appSrc -join "`n"
$fns = @([regex]::Matches($allSrc, '(?m)^\s*(?:pub )?fn ([a-z_0-9]+)') | ForEach-Object { $_.Groups[1].Value })
$fnSet = @{}
foreach ($f in $fns) { $fnSet[$f] = $true }
# Windows are also opened by i18n keys; a row may name a title key.
$keySet = @{}
foreach ($m in [regex]::Matches($allSrc, '"([a-z_]+\.[a-z_0-9]+)"')) { $keySet[$m.Groups[1].Value] = $true }

# --- the map ------------------------------------------------------------------
$rows = @()
foreach ($l in (Get-Content $MapPath -Encoding UTF8)) {
    if (-not $l -or $l.StartsWith('#')) { continue }
    $c = $l -split "`t"
    if ($c.Count -lt 3) { Write-Output "MALFORMED ROW: $l"; $fail++; continue }
    $rows += [pscustomobject]@{ Id = $c[0]; Verdict = $c[1]; Impl = $c[2]; Note = $(if ($c.Count -gt 3) { $c[3] } else { '' }) }
}
$seen = @{}
$counts = @{}
foreach ($r in $rows) {
    if ($seen.ContainsKey($r.Id)) { Write-Output "DUPLICATE ROW: $($r.Id)"; $fail++ }
    $seen[$r.Id] = $true
    if (-not $counts.ContainsKey($r.Verdict)) { $counts[$r.Verdict] = 0 }
    $counts[$r.Verdict]++
    if ('impl', 'impl_ui', 'partial', 'gap', 'na' -notcontains $r.Verdict) {
        Write-Output "UNKNOWN VERDICT '$($r.Verdict)' on $($r.Id)"; $fail++
    }
    # A claimed implementation must name something real.
    if ('impl', 'impl_ui', 'partial' -contains $r.Verdict) {
        if (-not $r.Impl) {
            Write-Output "$($r.Id): verdict '$($r.Verdict)' names no implementation"; $fail++
        }
        elseif (-not $fnSet.ContainsKey($r.Impl) -and -not $keySet.ContainsKey($r.Impl)) {
            Write-Output "$($r.Id): claims parity via '$($r.Impl)', which is neither a function nor an i18n key in MacPad++"; $fail++
        }
    }
    if ('gap', 'na' -contains $r.Verdict) {
        if (-not $r.Note) { Write-Output "$($r.Id): a gap with no reason recorded"; $fail++ }
    }
}
foreach ($u in $upstream) {
    if (-not $seen.ContainsKey($u)) { Write-Output "UNCLASSIFIED DIALOG: $u"; $fail++ }
}
foreach ($r in $rows) {
    if (-not $upstream.Contains($r.Id)) { Write-Output "MAP ROW NOT IN THE FIXTURE: $($r.Id)"; $fail++ }
}

# --- reverse check: gaps that look implemented --------------------------------
$ourWords = New-Object System.Collections.Generic.HashSet[string]
foreach ($k in $keySet.Keys) { foreach ($w in ($k -split '[._]')) { if ($w.Length -gt 3) { [void]$ourWords.Add($w.ToLower()) } } }
foreach ($f in $fnSet.Keys) { foreach ($w in ($f -split '_')) { if ($w.Length -gt 3) { [void]$ourWords.Add($w.ToLower()) } } }
$noise = @('idd', 'dlg', 'preference', 'preference_sub', 'sub', 'dialog', 'notepad', 'macpad', 'settings', 'window', 'impl', 'partial')
$reverse = @()
foreach ($r in $rows) {
    if ($r.Verdict -ne 'gap') { continue }
    $words = @(($r.Id -replace '^IDD_', '') -split '_' | ForEach-Object { $_.ToLower() } | Where-Object { $_.Length -gt 3 -and $noise -notcontains $_ })
    if ($words.Count -eq 0) { continue }
    $hits = @($words | Where-Object { $ourWords.Contains($_) })
    if ($hits.Count -gt 0) {
        $reverse += "$($r.Id): classified gap, its words match MacPad++ inventory: $($hits -join ', ')"
    }
}

"upstream dialogs: $($upstream.Count)   map rows: $($rows.Count)"
foreach ($k in ($counts.Keys | Sort-Object)) { "  {0,-8} {1}" -f $k, $counts[$k] }
$totCtrl = 0
foreach ($v in $controls.Values) { $totCtrl += $v }
"controls in the fixture: $totCtrl"
if ($reverse) { ""; "REVERSE CHECK (heuristic, review each):"; $reverse | ForEach-Object { "  $_" } }
if ($fail -eq 0) {
    "OK: every dialog is classified exactly once, and every claimed implementation names real code."
} else {
    "FAILURES: $fail"
    exit 1
}
