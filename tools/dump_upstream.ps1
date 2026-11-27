# Dump every menu item and dialog control from Notepad++'s resource script.
#
# The audit's job is to produce the list a human then classifies. It does not
# decide parity: upstream ids and MacPad++ names are different words for the same
# thing (IDM_EDIT_DUP_LINE is DuplicateLine), so any automatic match over-reports
# and the classification is where the answer comes from.
param(
    [Parameter(Mandatory = $true)][string]$RcPath,
    [Parameter(Mandatory = $true)][string]$OutPath
)

$rc = [System.IO.File]::ReadAllText($RcPath)
$lines = $rc -split "`r?`n"

# --- menus -------------------------------------------------------------
# Every `NAME MENU` resource, walked with the POPUP stack kept so each item is
# reported with the menu it lives in.
function Get-MenuItems {
    param([string[]]$Lines, [int]$Header)
    $stack = New-Object System.Collections.Generic.List[string]
    $out = @()
    $done = $false
    for ($i = $Header; $i -lt $Lines.Count -and -not $done; $i++) {
        $t = $Lines[$i].Trim()
        # The resource's own END sits at column 0; nested ENDs are indented.
        if ($i -gt $Header -and $Lines[$i] -match '^END\s*$') { $done = $true; continue }
        if ($t -match '^POPUP\s+"((?:[^"\\]|\\.)*)"') {
            $stack.Add([regex]::Match($t, '"((?:[^"\\]|\\.)*)"').Groups[1].Value)
            continue
        }
        if ($t -match '^BEGIN\s*$') { continue }
        if ($t -match '^END\s*$') {
            if ($stack.Count -gt 0) { $stack.RemoveAt($stack.Count - 1) }
            continue
        }
        if ($t -match '^MENUITEM\s+"((?:[^"\\]|\\.)*)"\s*,\s*([A-Za-z_][A-Za-z0-9_]*)') {
            $label = [regex]::Match($t, '"((?:[^"\\]|\\.)*)"').Groups[1].Value
            $id = [regex]::Match($t, ',\s*([A-Za-z_][A-Za-z0-9_]*)\s*$').Groups[1].Value
            $out += [pscustomobject]@{
                Kind  = 'MENU'
                Menu  = ($(if ($stack.Count -gt 0) { $stack -join '>' } else { '(root)' }))
                Label = $label
                Id    = $id
            }
            continue
        }
        if ($t -match '^MENUITEM\s+SEPARATOR') {
            $out += [pscustomobject]@{ Kind = 'SEP'; Menu = ($stack -join '>'); Label = ''; Id = '' }
        }
    }
    return $out
}

$all = @()
for ($i = 0; $i -lt $lines.Count; $i++) {
    $m = [regex]::Match($lines[$i], '^([A-Za-z_][A-Za-z0-9_]*)\s+MENU\s*$')
    if ($m.Success) {
        $all += Get-MenuItems -Lines $lines -Header $i
    }
}

# --- dialogs -----------------------------------------------------------
# Each DIALOGEX block, with its controls. The control id is what a keyboard
# accelerator or a settings file refers to; the caption is what the user reads.
for ($i = 0; $i -lt $lines.Count; $i++) {
    $m = [regex]::Match($lines[$i], '^([A-Za-z_][A-Za-z0-9_]*)\s+DIALOGEX\b')
    if (-not $m.Success) { continue }
    $dlg = $m.Groups[1].Value
    $j = $i + 1
    while ($j -lt $lines.Count -and -not ($lines[$j] -match '^END\s*$')) {
        $t = $lines[$j].Trim()
        $c = [regex]::Match($t, '^(PUSHBUTTON|CHECKBOX|RADIOBUTTON|EDITTEXT|COMBOBOX|LTEXT|CTEXT|GROUPBOX|LISTBOX|SYSLISTBOX|TREEVIEW|SCROLLBAR|ICON)\s+"?((?:[^"\\]|\\.)*)"?\s*,\s*([A-Za-z_][A-Za-z0-9_]*)')
        if (-not $c.Success) {
            $c = [regex]::Match($t, '^(PUSHBUTTON|CHECKBOX|RADIOBUTTON|EDITTEXT|COMBOBOX|LTEXT|CTEXT|GROUPBOX|LISTBOX)\s*,\s*([A-Za-z_][A-Za-z0-9_]*)')
            if ($c.Success) {
                $all += [pscustomobject]@{ Kind = "DLG:$dlg"; Menu = $c.Groups[1].Value; Label = ''; Id = $c.Groups[2].Value }
            }
        } else {
            $all += [pscustomobject]@{
                Kind  = "DLG:$dlg"
                Menu  = $c.Groups[1].Value
                Label = $c.Groups[2].Value
                Id    = $c.Groups[3].Value
            }
        }
        $j++
    }
    $i = $j
}

# Emit.
$sb = New-Object System.Text.StringBuilder
[void]$sb.AppendLine("kind`tmenu`tid`tlabel")
foreach ($x in $all) {
    if ($x.Kind -eq 'SEP') { continue }
    $lbl = ($x.Label -replace '\t', ' ')
    [void]$sb.AppendLine("$($x.Kind)`t$($x.Menu)`t$($x.Id)`t$lbl")
}
[System.IO.File]::WriteAllText($OutPath, $sb.ToString(), (New-Object System.Text.UTF8Encoding $false))

$menus = ($all | Where-Object { $_.Kind -eq 'MENU' -and $_.Id })
$dlgs = ($all | Where-Object { $_.Kind -like 'DLG:*' })
"menu items:   $($menus.Count)  distinct ids: $(($menus | Select-Object -ExpandProperty Id | Sort-Object -Unique).Count)"
"dialog controls: $($dlgs.Count)  distinct ids: $(($dlgs | Select-Object -ExpandProperty Id | Sort-Object -Unique).Count)"
"dialogs: $(($dlgs | Select-Object -ExpandProperty Kind | Sort-Object -Unique).Count)"
"wrote $OutPath"
