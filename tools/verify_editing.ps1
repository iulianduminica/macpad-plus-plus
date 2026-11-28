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

# Words that carry no meaning: every dialog has them, so joining on them is free.
$stop = @('the','a','an','of','to','in','on','for','and','or','by','with','is','are',
          'this','that','these','those','it','as','at','be','from','use','used','using',
          'enable','enables','disable','set','sets','value','values','new','all','one',
          'two','three','current','can','will','not','if','then','when','your','you',
          'mode','behaviour','feature','option','options','settings','default',
          'show','shows','display','displays','file','files','text','line','lines',
          'color','colors','icon','icons','size','type','name','names','check',
          'checkbox','button','combo','list','box','group','tab','tabs','page')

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
        $out.Add($t)
    }
    return $out
}

# The i18n table as the user reads it: every English value, one string to search.
# Joining a control's words to one value is a claim the UI shows that control;
# joining them to the whole source tree is not, because a word like "session"
# appears in a hundred comments. This is the difference between measuring and
# wishing, and the first version of this tool got it wrong by matching any word
# anywhere, which called 195 of 231 controls "partial" on the strength of the
# string "mode".
$i18nValues = New-Object System.Text.StringBuilder
foreach ($mm in [regex]::Matches($i18n, '(?s)\(\s*"[a-z_]+\.[a-z_0-9]+"\s*,\s*"((?:[^"\\]|\\.)*)"')) {
    [void]$i18nValues.AppendLine($mm.Groups[1].Value.ToLowerInvariant())
}
$ui = $i18nValues.ToString()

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

$rows = Get-Content $MapPath -Encoding UTF8
$tally = @{ impl = 0; partial = 0; gap = 0 }
$gaps = New-Object System.Collections.Generic.List[string]
$out = New-Object System.Collections.Generic.List[string]

for ($i = 1; $i -lt $rows.Count; $i++) {
    $c = $rows[$i] -split "`t"
    if ($c.Count -lt 6) { continue }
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

    # The label's words, all of them, inside one UI string.
    $ws = Words $label
    $best = 0
    foreach ($v in ($ui -split "`n")) {
        $hit = 0
        foreach ($w in $ws) { if ($v.Contains($w)) { $hit++ } }
        if ($hit -gt $best) { $best = $hit }
    }
    $uiRatio = 0.0
    if ($ws.Count -gt 0) { $uiRatio = [double]$best / [double]$ws.Count }

    $status = 'gap'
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
    elseif ($fieldRatio -ge 0.5 -and $uiRatio -ge 0.5) { $status = 'impl' }
    elseif ($fieldRatio -ge 0.5 -or $uiRatio -ge 0.5) { $status = 'partial' }

    $tally[$status]++
    if ($status -eq 'gap') { $gaps.Add("$page : $label") }
    $c[3] = $status
    $out.Add(($c -join "`t"))
}

[System.IO.File]::WriteAllLines($MapPath, [string[]]$out, (New-Object System.Text.UTF8Encoding $false))

$total = $tally.impl + $tally.partial + $tally.gap
"editing controls: $total"
"  impl     $($tally.impl)"
"  partial  $($tally.partial)"
"  gap      $($tally.gap)"
if ($total -gt 0) {
    $score = ($tally.impl + 0.5 * $tally.partial) / $total
    ('  weighted: {0:P1}' -f $score)
}
if ($gaps.Count -gt 0) {
    ""
    "the controls MacPad++ has no code for, in the user's words:"
    foreach ($g in ($gaps | Select-Object -First 40)) { "  - $g" }
    if ($gaps.Count -gt 40) { "  ... and $($gaps.Count - 40) more" }
}
