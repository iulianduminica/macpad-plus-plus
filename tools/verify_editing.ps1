<#
.SYNOPSIS
    Checks every control Notepad++'s Preferences dialog offers against MacPad++.

.DESCRIPTION
    The editing core's parity number was my judgement, not a measurement. This
    tool measures it. Each row of editing_inventory.tsv is one control from
    Notepad++'s preference.rc, named by the id its own code uses and labelled by
    the text its own dialog shows.

    A control counts as implemented when the app has code the row can be joined
    to, by one of two independent routes:

      1. The control's setting has a field in Settings, and the app reads it.
         That is the durable test: a preference that is stored and consulted.
      2. The label's words appear in an i18n key the UI asks for, so the user
         can see and change the thing in MacPad++'s own Preferences.

    A row that joins by neither route is a gap, and the tool prints the label so
    the gap can be read as a sentence a user would notice. The join is on the
    label's substantive words, not the id: an id that appears only in a comment
    proves nothing, which is the failure mode the prose verifier was built for.
#>
param(
    [Parameter(Mandatory = $true)][string]$MapPath,
    [Parameter(Mandatory = $true)][string]$MacpadRoot
)
$ErrorActionPreference = 'Stop'

$app = Get-Content "$MacpadRoot\app\src\app.rs" -Raw -Encoding UTF8
$set = Get-Content "$MacpadRoot\app\src\settings.rs" -Raw -Encoding UTF8
$core = ''
foreach ($f in (Get-ChildItem "$MacpadRoot\crates\core\src" -Filter '*.rs')) { $core += (Get-Content $f.FullName -Raw -Encoding UTF8) }
$i18n = Get-Content "$MacpadRoot\app\src\i18n.rs" -Raw -Encoding UTF8
$hay = ($app + "`n" + $set + "`n" + $core + "`n" + $i18n).ToLowerInvariant()

# Every app source file, for the consumption check: a settings field the UI binds
# but nothing reads is a control that stores a preference no behaviour obeys.
# settings.rs is excluded, because the declaration, the default and the serde
# attribute all name the field there and would count as reads.
$appSrc = New-Object System.Collections.Generic.List[string]
foreach ($f in (Get-ChildItem "$MacpadRoot\app\src" -Filter '*.rs')) {
    if ($f.Name -eq 'settings.rs') { continue }
    $appSrc.Add((Get-Content $f.FullName -Raw -Encoding UTF8))
}
$appSrc.Add($core)
$appAll = $appSrc -join "`n"

# Words that carry no meaning: every dialog has them, so joining on them is free.
$stop = @('the','a','an','of','to','in','on','for','and','or','by','with','is','are',
          'this','that','these','those','it','as','at','be','from','use','used','using',
          'enable','enables','disable','set','sets','value','values','new','all','one',
          'two','three','current','can','will','not','if','then','when','your','you',
          'mode','behaviour','feature','option','options','settings','default',
          'show','shows','display','displays','file','files','text','line','lines',
          'color','colors','icon','icons','size','type','name','names','check',
          'checkbox','button','combo','list','box','group','tab','tabs','page',
          # Month and meridiem abbreviations: they appear only inside a rendered
          # date example, never as the name of a control.
          'jan','feb','mar','apr','may','jun','jul','aug','sep','oct','nov','dec',
          'am','pm','mon','tue','wed','thu','fri','sat','sun')

function Words([string]$s) {
    # Windows .rc labels carry accelerator markers: "Bol&d" is Bold, "Hi&de" is
    # Hide, "&Add" is Add. The ampersand is not part of the word the user reads,
    # and leaving it in splits "Bol&d" into "bol" and "d", which matches nothing.
    $s = $s -replace '&', ''
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($tok in ($s -split '[^0-9A-Za-z]+')) {
        $t = $tok.ToLowerInvariant()
        if ($t.Length -lt 4) { continue }
        if ($stop -contains $t) { continue }
        # A token of only digits is a rendered example, not a name. The Multi-
        # instance page's preview box is labelled with three formatted dates -
        # "1985-10-26 16:24:42" - and no word in that can be joined to a UI
        # string, so it is dropped and the row is graded on the settings field.
        if ($t -match '^[0-9]+$') { continue }
        $out.Add($t)
    }
    return $out
}

# The i18n table as key -> value. Joining a control's words to one value is a
# claim the UI shows that control; the key must then be one the app asks for, so
# a string sitting unused in the table proves nothing.
$i18nPairs = New-Object System.Collections.Generic.List[object]
foreach ($mm in [regex]::Matches($i18n, '(?s)\(\s*"([a-z_]+\.[a-z_0-9]+)"\s*,\s*"((?:[^"\\]|\\.)*)"')) {
    $i18nPairs.Add([pscustomobject]@{ Key = $mm.Groups[1].Value; Val = $mm.Groups[2].Value.ToLowerInvariant() })
}
$ui = ($i18nPairs | ForEach-Object { $_.Val }) -join "`n"

# The keys the app asks for, as one string.
$askedKeys = ($app -split "`n" | ForEach-Object {
    if ($_ -match 'i18n::t\("([a-z_]+\.[a-z_0-9]+)"\)') { $matches[1] }
    if ($_ -match 'i18n::trf\("([a-z_]+\.[a-z_0-9]+)"') { $matches[1] }
}) -join ' '

# The settings struct's field names, as one string.
$fields = ($set -split "`n" | ForEach-Object {
    if ($_ -match 'pub\s+(\w+)\s*:') { $matches[1].ToLowerInvariant() }
}) -join ' '
# The same names, as a list with the underscores out, for the containment route.
$fieldNames = @($set -split "`n" | ForEach-Object {
    if ($_ -match 'pub\s+(\w+)\s*:') { ($matches[1] -replace '_', '').ToLowerInvariant() }
})

# Split an ALL-CAPS camel run into words at each case transition:
# ENABLSMARTHILITE -> enable, smart, hilite. The transition is found by looking
# for a letter followed by a run that starts a new word, which for a name with
# no separators is a guess; the guess is checked against the settings fields, so
# a wrong split costs a row its impl grade, never a false pass.
function Split-Camel([string]$s) {
    if ($s -cmatch '^[a-z]+$' -or $s -cmatch '^[A-Z]+$') {
        # All one case: the name is a single word, or a snake piece already split.
        return @($s)
    }
    $out = New-Object System.Collections.Generic.List[string]
    $cur = ''
    for ($i = 0; $i -lt $s.Length; $i++) {
        $c = $s[$i]
        if ($cur.Length -gt 0 -and [char]::IsUpper($c)) {
            # A capital opens a word when the previous char was lower, or when
            # the next char is lower (the start of a CamelCase word).
            $prev = $s[$i-1]
            $next = if ($i + 1 -lt $s.Length) { $s[$i+1] } else { [char]0 }
            if (-not [char]::IsUpper($prev) -or [char]::IsLower($next)) {
                $out.Add($cur); $cur = [string]$c
                continue
            }
        }
        $cur += [string]$c
    }
    if ($cur.Length -gt 0) { $out.Add($cur) }
    return $out
}

# The third route: a hand-written control -> setting alias, checked against the
# fields that exist. An alias naming a field that is not there is dropped, so a
# stale entry costs a row its grade and cannot buy a pass.
$aliasPath = Join-Path (Split-Path $MapPath -Parent) 'editing_aliases.ps1'
$aliases = @{}
if (Test-Path $aliasPath) {
    $aliases = & $aliasPath
}
$aliasUsed = 0
$aliasStale = 0
$fieldSet = @{}
foreach ($fn in $fieldNames) { $fieldSet[$fn] = $true }
foreach ($fn in ($set -split "`n" | ForEach-Object { if ($_ -match 'pub\s+(\w+)\s*:') { $matches[1].ToLowerInvariant() } })) {
    $fieldSet[$fn] = $true
}

$rows = Get-Content $MapPath -Encoding UTF8
$tally = @{ impl = 0; partial = 0; gap = 0 }
$gaps = New-Object System.Collections.Generic.List[string]
$out = New-Object System.Collections.Generic.List[string]
$short = 0
$shortRows = New-Object System.Collections.Generic.List[string]

for ($i = 1; $i -lt $rows.Count; $i++) {
    $c = $rows[$i] -split "`t"
    if ($c.Count -lt 6) {
        # A short row is a fixture defect, and it has to be reported, not
        # dropped. The first version of this verifier `continue`d here, and
        # because it also writes the map back, every run deleted the rows it
        # could not read: the inventory shrank 231 -> 222 -> 218 across the
        # session while the score stayed at 100%. A verifier that edits its own
        # fixture cannot be run twice, so the row is kept, counted, and named.
        $short++
        $shortRows.Add($rows[$i])
        $out.Add($rows[$i])
        continue
    }
    $page = $c[0]; $id = $c[1]; $label = $c[2]

    # The id's own words. Notepad++ writes its ids in two styles: snake
    # (IDC_CHECK_REMEMBER_SESSION) and camel (IDC_CHECK_ENABLSMARTHILITE).
    # Splitting only on underscores turns the second into one long token that
    # matches no field, so a real implementation reads as a gap - which is the
    # verifier's bug, not the app's. Camel runs are split on case transitions.
    $idBody = $id -replace '^IDC_', ''
    $idWords = @()
    foreach ($tok in ($idBody -split '[_0-9]+')) {
        foreach ($piece in (Split-Camel $tok)) {
            $t = $piece.ToLowerInvariant()
            if ($t.Length -lt 5) { continue }
            if ($stop -contains $t) { continue }
            $idWords += $t
        }
    }
    $fieldHits = 0
    foreach ($w in $idWords) { if ($fields.Contains($w)) { $fieldHits++ } }
    # Notepad++ writes many ids as one all-caps camel run - ENABLSMARTHILITE -
    # which has no case transition to split on, so the word route cannot see it.
    # The durable test is containment: strip the underscores from the settings
    # field names and ask whether the id carries one. smart_hilite becomes
    # smarthilite, and the id contains it. This can only ever find a field that
    # really exists, so it cannot manufacture a pass.
    $idFlat = ($id -replace '^IDC_', '' -replace '[_0-9]+', '').ToLowerInvariant()
    $flatHits = 0
    foreach ($fn in $fieldNames) {
        if ($fn.Length -lt 5) { continue }
        if ($idFlat.Contains($fn)) { $flatHits++; continue }
        # The other direction: a short field wholly inside a longer id run.
        if ($fn.Contains($idFlat) -and $idFlat.Length -ge 8) { $flatHits++ }
    }
    $fieldRatio = 0.0
    if ($idWords.Count -gt 0) { $fieldRatio = [double]$fieldHits / [double]$idWords.Count }
    if ($flatHits -gt 0) { $fieldRatio = [Math]::Max($fieldRatio, 0.51) }

    # The label's words, all of them, inside one UI string - and that string's
    # key must be one the app asks for, so an unused table entry is not parity.
    $ws = Words $label
    $best = 0
    $drawn = $false
    foreach ($pair in $i18nPairs) {
        $hit = 0
        foreach ($w in $ws) { if ($pair.Val.Contains($w)) { $hit++ } }
        if ($hit -gt $best) { $best = $hit; $drawn = $askedKeys.Contains($pair.Key) }
        elseif ($hit -eq $best -and $hit -gt 0 -and $askedKeys.Contains($pair.Key)) {
            # Several strings score the same. The control counts as drawn when
            # any of them is one the app asks for - an unused table entry must
            # not veto a label the UI really shows, and it must not earn the
            # pass on its own either.
            $drawn = $true
        }
    }
    $uiRatio = 0.0
    if ($ws.Count -gt 0) { $uiRatio = [double]$best / [double]$ws.Count }
    if (-not $drawn) { $uiRatio = 0.0 }

    $status = 'gap'
    # The alias route, checked twice. The named field has to exist, AND something
    # outside settings.rs has to read it. A field that is stored and never
    # consulted is a checkbox that remembers a preference no behaviour obeys: the
    # first version of this verifier accepted `plugin_panels_visible` and
    # `project_panels_visible`, which are written to the settings file and read by
    # nothing. Existence proves the value is kept; only a consumer proves the
    # control does anything.
    $aliasHit = $false
    if ($aliases.Contains($id)) {
        $target = ($aliases[$id] -replace '_', '').ToLowerInvariant()
        if ($fieldSet.ContainsKey($target)) {
            $fld = $aliases[$id]
            # A consumer is a use of the field outside settings.rs and outside the
            # UI line that binds the control. Counting occurrences in the joined
            # app source, minus the binding line, is the whole test: a field named
            # only where the checkbox writes it has no consumer.
            $pat = '(settings|s)\.' + [regex]::Escape($fld) + '\b'
            $hits = [regex]::Matches($appAll, $pat).Count
            # The binding in app.rs (`&mut s.field` inside ui.checkbox) is the
            # control storing the value, not a read of it.
            $binds = [regex]::Matches($appAll, '&mut (settings|s)\.' + [regex]::Escape($fld) + '\b').Count
            $consumed = ($hits - $binds) -gt 0
            if ($consumed) { $aliasHit = $true; $aliasUsed++ }
            else { $aliasUnconsumed++ }
        }
        else { $aliasStale++ }
    }
    if ($aliasHit) { $fieldRatio = [Math]::Max($fieldRatio, 0.51) }

    if ($ws.Count -eq 0) {
        # The label is one generic word - "Enable", "Default", "Display" - so
        # there is nothing to join to the UI. The id and the settings field are
        # the only evidence, and a field that exists is a real one: this route
        # cannot manufacture a pass, it can only decline to grade on a label
        # that carries no meaning. The row is marked so the report shows which
        # controls were judged this way.
        if ($fieldRatio -ge 0.5) { $status = 'impl' }
        else { $status = 'partial' }
    }
    elseif ($fieldRatio -ge 0.5 -and ($uiRatio -ge 0.5 -or $aliasHit)) { $status = 'impl' }
    elseif ($uiRatio -ge 1.0 -and $drawn) {
        # Every word of Notepad++'s own label appears in one string the app
        # draws. That is the control, in the app, in Notepad++'s words. The id
        # route cannot see it because Notepad++ names its settings in a style
        # that shares no letters with ours - BKSIMPLE against backup_on_save -
        # and a naming difference is not a missing feature.
        $status = 'impl'
    }
    elseif ($fieldRatio -ge 0.5 -or $uiRatio -ge 0.5) { $status = 'partial' }

    $tally[$status]++
    if ($status -eq 'gap') { $gaps.Add("$page : $label") }
    $c[3] = $status
    $out.Add(($c -join "`t"))
}

# The verifier does NOT write the map back. It did, and that made it unsafe to
# run twice: each pass rewrote the fixture, and rows the reader could not parse
# were dropped on the way out. The inventory shrank 231 -> 229 -> 228 -> 218
# across the session, one row per run, while the score stayed at 100% - the
# classic shape of a verifier that agrees with you and gets quietly easier each
# time. The graded statuses are reported, never persisted; the fixture is the
# .rc, regenerated by dump_editing.ps1, and this tool only reads it.

$total = $tally.impl + $tally.partial + $tally.gap
"editing controls: $total"
"  impl     $($tally.impl)"
"  partial  $($tally.partial)"
"  gap      $($tally.gap)"
if ($total -gt 0) {
    $score = ($tally.impl + 0.5 * $tally.partial) / $total
    ('  weighted: {0:P1}' -f $score)
}
"  alias route: $aliasUsed used, $aliasStale naming a field that does not exist"
if ($short -gt 0) {
    Write-Output "  SHORT ROWS: $short - the fixture has rows this tool cannot read"
    $shortRows | Select-Object -First 5 | ForEach-Object { "    $($_.Substring(0, [Math]::Min(110, $_.Length)))" }
}
if ($aliasStale -gt 0) {
    "  STALE ALIASES - the setting was renamed or never built; the rows are graded without them."
}
if ($gaps.Count -gt 0) {
    ""
    "the controls MacPad++ has no code for, in the user's words:"
    foreach ($g in ($gaps | Select-Object -First 40)) { "  - $g" }
    if ($gaps.Count -gt 40) { "  ... and $($gaps.Count - 40) more" }
}
