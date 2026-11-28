<#
.SYNOPSIS
    Builds the editing-core inventory from Notepad++'s own preference.rc.

.DESCRIPTION
    The editing core is the one surface in the parity table that had no
    independent oracle: the 34-of-51 number was my judgement about what
    Notepad++ does, not a measurement of what its source asks for. That is the
    exact shape of defect the audit keeps finding, so this tool replaces the
    judgement with a list.

    Every control on every page of Notepad++'s Preferences dialog is a named
    line in preference.rc. The names are the contract: a checkbox the user can
    tick, a radio in a group, a slider with a number beside it. If MacPad++ has
    no such control, the honest answer is that it is missing.

    The .rc forms are:
      CONTROL "label",IDC_X,"window class",style,x,y,w,h
      CHECKBOX "label",IDC_X,x,y,w,h
      RADIOBUTTON / PUSHBUTTON / LTEXT / RTEXT / GROUPBOX  "label",IDC_X,...
      COMBOBOX IDC_X,x,y,w,h,...        (no label: the static to its left names it)

    So each control is recorded with the nearest preceding static label, which is
    how the dialog reads to a person looking at it.
#>
param(
    [Parameter(Mandatory = $true)][string]$RcPath,
    [Parameter(Mandatory = $true)][string]$OutPath
)
$ErrorActionPreference = 'Stop'

$lines = [System.IO.File]::ReadAllLines($RcPath, [System.Text.Encoding]::UTF8)

$pageRe  = '^\s*(IDD_PREFERENCE_SUB_\w+)\s+DIALOGEX'
$idRe    = '(IDC_\w+|ID_\w+)'
$labelRe = '"([^"]*)"'

# The kinds a user can act on, and the read-only statics that name them.
$interactive = @('CONTROL','CHECKBOX','RADIOBUTTON','PUSHBUTTON','COMBOBOX','EDITTEXT')
$statics     = @('LTEXT','RTEXT','GROUPBOX','CTEXT')

$rows = New-Object System.Collections.Generic.List[object]
$page = ''
$lastStatic = ''
for ($i = 0; $i -lt $lines.Count; $i++) {
    $l = $lines[$i].Trim()
    if ($l -match $pageRe) { $page = $matches[1]; $lastStatic = ''; continue }
    if ($page -eq '') { continue }

    $kind = ''
    foreach ($k in ($interactive + $statics)) {
        if ($l.StartsWith("$k ") -or $l.StartsWith("$k`t")) { $kind = $k; break }
    }
    if ($kind -eq '') { continue }

    $body = $l.Substring($kind.Length).Trim()
    # The label is the first quoted string, when there is one.
    $label = ''
    $qm = [regex]::Match($body, $labelRe)
    if ($qm.Success) { $label = $qm.Groups[1].Value.Trim() }
    # The id is the first bare IDC_ token.
    $im = [regex]::Match($body, $idRe)
    if (-not $im.Success) { continue }
    $id = $im.Groups[1].Value

    if ($statics -contains $kind) {
        # A group box names a region, not a control; a plain static names the
        # control that follows it, which is what the user reads.
        if ($kind -eq 'GROUPBOX') { $lastStatic = ''; continue }
        if ($label -ne '') { $lastStatic = $label }
        continue
    }
    if ($label -eq '') { $label = $lastStatic }
    # A picker dot, a spinner arrow, a single-character readout: not a control a
    # parity report can name, so it is dropped rather than counted.
    if ($label -eq '' -or $label -eq '...' -or $label -eq '?' -or $label -eq '(?)' -or
        $label -eq '->' -or $label -eq '<-' -or $label.Length -le 1) { continue }

    $rows.Add([pscustomobject]@{ Page = $page; Id = $id; Kind = $kind; Label = $label })
}

$keep = @($rows | Sort-Object { $_.Page }, { $_.Id } -Unique)

# The map is tab-separated, so a tab or newline inside a label would split a row
# and the verifier would silently drop it. Notepad++ has labels with embedded
# \r\n in them, written as escapes, and one with a real tab. The escapes are
# stripped as text, not as characters: a literal backslash-n left in the label
# glues its "n" to the next word, so "\nOct" reads as "noct" and matches nothing.
function Clean([string]$s) {
    $s = $s -replace '\\[rnt]', ' '
    return (($s -replace '[\t\r\n]+', ' ') -replace '\s+', ' ').Trim()
}

$sb = New-Object System.Text.StringBuilder
[void]$sb.AppendLine("page`tcontrol`tlabel`tstatus`tcode`twhat")
foreach ($r in $keep) {
    [void]$sb.AppendLine("$($r.Page)`t$($r.Id)`t$(Clean $r.Label)`t`tpreference.rc`t")
}
[System.IO.File]::WriteAllText($OutPath, $sb.ToString(), (New-Object System.Text.UTF8Encoding $false))
$pages = (($keep | Select-Object -ExpandProperty Page) | Sort-Object -Unique).Count
"wrote $OutPath ($($keep.Count) controls from $pages pages)"
