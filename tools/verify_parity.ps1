# Verify the parity classification.
#
# The map is written by hand, which is exactly the kind of thing that needs a
# machine checking it: an `impl` row naming a command that does not exist is a
# claim of parity that is not true, and it is the same failure as a test that
# passes because its fixture is missing. So every `impl` row is resolved against
# the real inventory, and every upstream menu id must be classified exactly once.
param(
    [Parameter(Mandatory = $true)][string]$MapPath,
    [Parameter(Mandatory = $true)][string]$UpstreamTsv,
    [Parameter(Mandatory = $true)][string]$MacpadRoot
)

$cmdRs = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\commands.rs")
$variants = @([regex]::Matches($cmdRs, '(?m)^\s{4}([A-Z][A-Za-z0-9_]*)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
$lineRs = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\linecommands.rs")
$lineIds = @([regex]::Matches($lineRs, '(?m)^\s*id:\s*"([a-z_0-9]+)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
$known = @{}
foreach ($v in $variants) { $known[$v] = $true }
foreach ($i in $lineIds) { $known[$i] = $true }

# `impl_ui` means the feature is in the app but is not a Command: it is handled
# where the widget is drawn. Those rows name the function that does the work, and
# that function is checked to exist. The distinction is not pedantry - a feature
# outside the Command enum cannot be recorded in a macro, cannot be bound in the
# Shortcut Mapper, and cannot be sent by a plugin.
$appRs = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\app.rs")
$fnames = @([regex]::Matches($appRs, '(?m)^\s*(?:pub )?fn ([a-z_0-9]+)') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
$fns = @{}
foreach ($f in $fnames) { $fns[$f] = $true }

$rows = Import-Csv -Path $MapPath -Delimiter "`t" -Header @('id', 'verdict', 'command', 'note')
$rows = @($rows | Where-Object { $_.id -and -not $_.id.StartsWith('#') })

$fail = New-Object System.Collections.Generic.List[string]
$counts = @{}
$byId = @{}
foreach ($r in $rows) {
    if ($byId.ContainsKey($r.id)) { $fail.Add("DUPLICATE classification for $($r.id)") }
    $byId[$r.id] = $true
    if (-not $counts.ContainsKey($r.verdict)) { $counts[$r.verdict] = 0 }
    $counts[$r.verdict]++
    switch ($r.verdict) {
        'impl' {
            if (-not $r.command) { $fail.Add("$($r.id): verdict impl with no command named") }
            elseif (-not $known.ContainsKey($r.command)) {
                $fail.Add("$($r.id): claims parity via '$($r.command)', which is not a MacPad++ command")
            }
        }
        'impl_ui' {
            if (-not $r.command) { $fail.Add("$($r.id): verdict impl_ui with no function named") }
            elseif (-not $fns.ContainsKey($r.command)) {
                $fail.Add("$($r.id): claims parity via '$($r.command)', which is not a function in app.rs")
            }
        }
        'gap' {
            if ($r.command) { $fail.Add("$($r.id): verdict gap but names a command") }
        }
        'na' { }
        default { $fail.Add("$($r.id): unknown verdict '$($r.verdict)'") }
    }
}

# A gap is a claim that a feature does not exist, and the checks above are
# one-sided: they catch an `impl` that names a command that is not there, and
# say nothing about a `gap` where the command is. Six multi-select entries were
# classified as gaps and turned out to be `MultiSelectAll(case, word)` - the
# classification looked for a name like MultiSelectAllMatchCase and found
# nothing, which is a failure of the classifier, not of the editor.
#
# So every gap row is searched against the inventory by token overlap, and any
# hit is reported as a suspicious gap for a human to re-read. It is a heuristic
# and it is allowed to be noisy; what it must not be is silent.
$suspect = New-Object System.Collections.Generic.List[string]
foreach ($r in $rows) {
    if ($r.verdict -ne 'gap') { continue }
    $parts = @(($r.id -split '_') | Where-Object { $_ })
    # Drop the leading IDM_/ITEMID_ and the menu name: the id says which menu the
    # item lives in, not what the command is, and leaving "EDIT" in front stops
    # the prefix test from ever matching.
    $menu = @('IDM', 'ITEMID', 'CMD', 'ID', 'FILE', 'EDIT', 'SEARCH', 'VIEW', 'ENCODING',
        'LANG', 'MACRO', 'RUN', 'TOOLS', 'HELP', 'WINDOW', 'WINDOWS', 'PLUGINS', 'SCINT',
        'DOCUMENT', 'BUFFER', 'MISC', 'MARK', 'FOLD', 'SPLIT', 'GOTO', 'SORT', 'SELECT',
        'TEXT', 'LINE', 'COLUMN', 'MOVE', 'COPY', 'INSERT', 'TOGGLE', 'SHOW', 'FORMAT',
        'TOOL', 'SETTING', 'SETTINGS', 'EXECUTE', 'ABOUT', 'SYSTRAYPOPUP', 'POPUP')
    $k = 0
    while ($k -lt $parts.Count -and $menu -contains $parts[$k].ToUpper()) { $k++ }
    if ($k -ge $parts.Count) { continue }
    $parts = @($parts[$k..($parts.Count - 1)])
    # The ids concatenate words with no separator (MULTISELECTALLMATCHCASE), so
    # splitting on `_` yields one long token. Compare case-folded, and look for a
    # command that is a prefix of the id's remainder: MultiSelectAll is a prefix
    # of multiselectallmatchcase, and that is the signal.
    $rest = ($parts -join '').ToLower()
    if ($rest.Length -lt 6) { continue }
    foreach ($v in $variants) {
        $vl = $v.ToLower()
        if ($vl.Length -ge 6 -and $rest.StartsWith($vl)) {
            $suspect.Add("$($r.id): gap, but '$v' is a prefix of the id")
            break
        }
    }
    foreach ($li in $lineIds) {
        $flat = ($li -split '_') -join ''
        if ($flat.Length -ge 6 -and $rest.StartsWith($flat)) {
            $suspect.Add("$($r.id): gap, but line op '$li' is a prefix of the id")
            break
        }
    }
}

# Coverage: every id in the upstream menu dump must be classified.
$up = Import-Csv -Path $UpstreamTsv -Delimiter "`t" -Header @('kind', 'menu', 'id', 'label')
$need = @($up | Select-Object -Skip 1 | Where-Object { $_.kind -eq 'MENU' -and $_.id } | ForEach-Object { $_.id } | Sort-Object -Unique)
$unclassified = @($need | Where-Object { -not $byId.ContainsKey($_) })
foreach ($n in $unclassified) { $fail.Add("$n : appears in the menu resource and is not classified") }
$extra = @($byId.Keys | Where-Object { $need -notcontains $_ })
foreach ($e in $extra) { $fail.Add("$e : classified but not in the menu resource") }

"MacPad++ inventory: enum=$($variants.Count) lineops=$($lineIds.Count)"
"upstream menu ids: $($need.Count)   classified: $($byId.Count)"
foreach ($k in ($counts.Keys | Sort-Object)) { "  {0,-6} {1}" -f $k, $counts[$k] }
if ($suspect.Count -gt 0) {
    ""
    "SUSPICIOUS GAPS - classified missing, but the words match an existing command."
    "Re-read each before shipping it as a gap:"
    $suspect | Select-Object -First 30 | ForEach-Object { "  $_" }
    if ($suspect.Count -gt 30) { "  ... and $($suspect.Count - 30) more" }
}
if ($fail.Count -eq 0) {
    "OK: every impl row names a real command, and every upstream menu id is classified exactly once."
    exit 0
}
"FAILURES: $($fail.Count)"
$fail | Select-Object -First 40 | ForEach-Object { "  $_" }
exit 1
