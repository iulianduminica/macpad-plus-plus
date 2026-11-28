<#
  verify_prose.ps1 - check the prose in dialog_map.tsv, not just the names.

  verify_dialogs.ps1 proves that a row's `our_impl` names a real function. It
  cannot prove the note is true. That gap is not hypothetical: a row in the first
  revision of the dialog map claimed "Toolbar visibility and icon size" for a
  dialog, naming a function that existed, and MacPad++ had no toolbar at all. The
  verifier accepted it, because the name check passed.

  The note is the part a reader trusts and the machine does not read. So this tool
  reads it. Each row's note is joined to the fixture: the controls the dialog
  actually has, taken from the vendored .rc, and the row passes when the note's
  substantive words name things that are in that control list, or in MacPad++'s
  own inventory.

  It is a heuristic and it is allowed to be noisy - a false alarm costs a look.
  What it must never be is silent: a note that names nothing in the fixture is
  reported, and the run fails if any row is unparseable.
#>
param(
    [string]$MacpadRoot = "$PSScriptRoot\..",
    [string]$InventoryPath = "$PSScriptRoot\dialog_inventory.tsv",
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
$mapPath = "$PSScriptRoot\dialog_map.tsv"
foreach ($p in @($mapPath, $InventoryPath)) {
    if (-not (Test-Path $p)) { Write-Output "FATAL: missing $p"; exit 1 }
}

# --- the fixture's controls, per dialog ---------------------------------------
# Re-extract with the same parser the dialog audit uses, so the two tools cannot
# disagree about what a dialog contains.
$inv = @{}
foreach ($l in (Get-Content $InventoryPath -Encoding UTF8)) {
    if (-not $l -or $l.StartsWith('#')) { continue }
    $c = $l -split "`t"
    if ($c.Count -lt 2) { continue }
    if (-not $inv.ContainsKey($c[0])) { $inv[$c[0]] = New-Object System.Collections.Generic.List[string] }
    $inv[$c[0]].Add($c[1])
}
if ($inv.Count -lt 40) { Write-Output "FATAL: inventory covers only $($inv.Count) dialogs"; exit 1 }

# --- MacPad++'s inventory: functions, i18n keys, settings fields --------------
$src = @(Get-ChildItem "$MacpadRoot\app\src","$MacpadRoot\crates" -Recurse -Filter '*.rs' -ErrorAction SilentlyContinue)
$all = ($src | ForEach-Object { [System.IO.File]::ReadAllText($_.FullName, [System.Text.Encoding]::UTF8) }) -join "`n"

# Words that carry no claim and must not be counted as evidence.
$stop = @('the','and','of','a','an','is','are','to','in','on','for','with','its','it',
          'not','no','has','have','page','pages','setting','settings','control','controls',
          'implemented','missing','partial','gap','dialog','upstream','notepad','macpad',
          'this','that','these','those','as','at','by','from','but','all','one','two',
          'three','four','each','their','there','which','what','when','while','only')

function Words([string]$s) {
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($w in ($s -split '[^A-Za-z0-9_]+')) {
        $t = $w.ToLowerInvariant()
        if ($t.Length -lt 4) { continue }
        if ($stop -contains $t) { continue }
        $out.Add($t)
    }
    return $out
}

$rows = @(Get-Content $mapPath -Encoding UTF8)
$out = @()
$checked = 0
$weak = New-Object System.Collections.Generic.List[string]
$broken = New-Object System.Collections.Generic.List[string]

foreach ($l in $rows) {
    if (-not $l -or $l.StartsWith('#')) { continue }
    $c = $l -split "`t"
    if ($c.Count -lt 2) { $broken += "unparseable row: $l"; continue }
    $id = $c[0].Trim()
    $verdict = $c[1].Trim()
    $note = if ($c.Count -ge 4) { $c[3] } else { '' }
    # Only rows that claim something need a note that means something.
    if ($verdict -notin @('impl', 'impl_ui', 'partial')) { continue }
    $checked++
    if (-not $note.Trim()) { $broken += "$id : $verdict with an empty note"; continue }

    $words = Words $note
    if ($words.Count -lt 2) { $broken += "$id : the note has no substantive words: $note"; continue }

    # Evidence: the dialog's own control labels, plus the app's source.
    $ctrls = @()
    if ($inv.ContainsKey($id)) { $ctrls = @($inv[$id]) }
    $hay = (($ctrls -join ' ') + "`n" + $all).ToLowerInvariant()

    # `$grounded`, not `$hit`: the outer loop uses `$hit` for the row index, and
    # reusing it here made every row report as the injected row.
    $grounded = 0
    $misses = New-Object System.Collections.Generic.List[string]
    foreach ($w in $words) {
        if ($hay.Contains($w)) { $grounded++ } else { $misses.Add($w) }
    }
    $ratio = [double]$grounded / $words.Count
    $pct = ('{0:P0}' -f $ratio)
    $out += "PROSE`t$id`t$verdict`t$pct`t$($words.Count) words`t$grounded grounded`tmisses: $($misses -join ',')"
    # A note where most words name nothing in the fixture or the code is the
    # toolbar case: invented prose over a real function name.
    if ($ratio -lt 0.5) {
        $weak += "$id : only $grounded of $($words.Count) note words are grounded (ratio $pct); ungrounded: $($misses -join ', ')"
    }
}

$text = (@("SUMMARY`t$checked rows with claims`t$($weak.Count) weak`t$($broken.Count) broken") + $out) -join "`n"
if ($Quiet) {
    $dest = Join-Path $env:TEMP "prose_audit.tsv"
    [System.IO.File]::WriteAllText($dest, $text + "`n", (New-Object System.Text.UTF8Encoding $false))
    Write-Output "wrote $dest"
} else {
    Write-Output $text
}
Write-Output "checked: $checked  weak: $($weak.Count)  broken: $($broken.Count)"
foreach ($w in $weak) { Write-Output "  WEAK  $w" }
foreach ($b in $broken) { Write-Output "  BROKEN $b" }
if ($broken.Count -gt 0) { exit 1 }
# A weak row is a claim the fixture and the code do not support. That is the
# toolbar case: a real function name next to prose describing a feature that did
# not exist. The run fails so it cannot be merged on a verbal assurance.
if ($weak.Count -gt 0) { exit 1 }
exit 0
