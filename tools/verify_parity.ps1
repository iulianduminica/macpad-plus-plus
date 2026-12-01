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
# The function inventory covers the app and the crates: a feature implemented in
# the syntax engine (the Lexilla languages are) is not in app.rs, and naming the
# function that does the work is the point of `impl_ui`, not a formality about
# which file it lives in.
#
# The app's own modules used to be the exception, and it bit at once: the update
# check lives in app/src/update.rs, so every function there was invisible to this
# check, and a row that named one honestly would have failed. app.rs is one file
# among the app's modules, not the app.
$appFns = @()
Get-ChildItem "$MacpadRoot\app\src" -Recurse -Filter '*.rs' | ForEach-Object {
    $txt = [System.IO.File]::ReadAllText($_.FullName)
    $appFns += @([regex]::Matches($txt, '(?m)^\s*(?:pub )?fn ([a-z_0-9]+)') | ForEach-Object { $_.Groups[1].Value })
}
$crateFns = @()
Get-ChildItem "$MacpadRoot\crates" -Recurse -Filter '*.rs' | ForEach-Object {
    $txt = [System.IO.File]::ReadAllText($_.FullName)
    $crateFns += @([regex]::Matches($txt, '(?m)^\s*(?:pub )?fn ([a-z_0-9]+)') | ForEach-Object { $_.Groups[1].Value })
}
$fnames = @($appFns + $crateFns | Sort-Object -Unique)
$fns = @{}
foreach ($f in $fnames) { $fns[$f] = $true }

# The labels the menus actually show, and the identifiers the app source uses for
# them. A feature wired inline in a menu is not a Command and not a function, so
# the two inventories above cannot see it - and the classifier that wrote the map
# could not either. IDM_SETTING_SHORTCUT_MAPPER was recorded as "no way to edit
# the keymap from the app" while the Shortcut Mapper dialog was openable from the
# Settings menu. The label is the evidence, so the label is in the inventory.
$i18nRs = [System.IO.File]::ReadAllText("$MacpadRoot\app\src\i18n.rs")
$i18nKeys = @([regex]::Matches($i18nRs, '(?m)^\s*\(\s*"([a-z_]+\.[a-z_0-9]+)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
# Every identifier the app source mentions, which includes the label keys it uses.
$appIdents = @([regex]::Matches($appRs, '"([a-z_]+\.[a-z_0-9]+)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
$usedKeys = @($appIdents | Where-Object { $i18nKeys -contains $_ })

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
    # The label test: the words of the upstream id against the words of a label
    # key the app uses. SHORTCUT_MAPPER matches menu.shortcut_mapper. This catches
    # the inline-menu class of false gap, which no command-name test can see. The
    # words come from the id's own parts, not from $rest: $rest is joined with no
    # separator, so splitting it finds one long word and the test never fires.
    $idWords = @($parts | ForEach-Object { $_.ToLower() } | Where-Object { $_.Length -gt 3 })
    if ($idWords.Count -ge 2) {
        foreach ($k in $usedKeys) {
            $kw = @((($k -split '\.')[1] -split '_') | Where-Object { $_.Length -gt 3 })
            if ($kw.Count -ge 2 -and @($idWords | Where-Object { $kw -contains $_ }).Count -eq $kw.Count) {
                $suspect.Add("$($r.id): gap, but the app uses the label key '$k' whose words all appear in the id")
                break
            }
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

# The tally is also prose. AUDIT.md's result row and README's not-applicable
# count are read by people who have no reason to doubt them, and a number that
# has drifted from the map is a claim that is no longer true - the same failure
# as an impl row naming a command the app does not have, one degree further out.
#
# This is not hypothetical. The map said 375 impl, 105 impl_ui, 6 na; AUDIT.md
# said 375, 97, 11 and 3 gaps. Both were in the repository at the same time,
# neither verifier noticed, and the README quoted the map while the audit quoted
# a state that had not existed for some number of commits.
$gap = 0
if ($counts.ContainsKey('gap')) { $gap = $counts['gap'] }
$docClaims = @(
    @{
        Path    = "$MacpadRoot\AUDIT.md"
        Pattern = '\*\*(\d+) ids: (\d+) impl . (\d+) impl_ui . (\d+) na . (\d+) gap\*\*'
        Expect  = @($need.Count, $counts['impl'], $counts['impl_ui'], $counts['na'], $gap)
        Named   = 'AUDIT.md result row'
    },
    @{
        Path    = "$MacpadRoot\README.md"
        Pattern = '(\d+) command ids, all classified, (\d+) marked not applicable'
        Expect  = @($need.Count, $counts['na'])
        Named   = 'README comparison table'
    }
)
foreach ($d in $docClaims) {
    if (-not (Test-Path $d.Path)) { $fail.Add("$($d.Named): the document is not there: $($d.Path)"); continue }
    $txt = [System.IO.File]::ReadAllText($d.Path)
    $m = [regex]::Match($txt, $d.Pattern)
    if (-not $m.Success) {
        $fail.Add("$($d.Named): no parity claim in the documented form, so the numbers cannot be checked")
        continue
    }
    for ($i = 1; $i -le $d.Expect.Count; $i++) {
        $said = [int]$m.Groups[$i].Value
        $true_ = [int]$d.Expect[$i - 1]
        if ($said -ne $true_) {
            $fail.Add("$($d.Named): says $said, the map says $true_")
        }
    }
}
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
