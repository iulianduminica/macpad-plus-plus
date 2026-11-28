# dump_languages.ps1 — extract Notepad++'s Language menu from its own .rc.
#
# The syntax surface had no fixture. The 128/140 number in the parity table was a
# count typed into a note, with nothing behind it. This reads the menu Notepad++
# actually builds: every MENUITEM in the "&Language" popup of Notepad_plus.rc,
# with the label exactly as the resource compiler spells it and the IDM_LANG_ id
# it invokes.
#
# The label is the ground truth for what the user sees. The id is the ground
# truth for what the command is. A name typed by hand matches neither, which is
# how "140" survived as long as it did.
#
# Output: one row per menu item, tab-separated:
#   LANG	<id>	<label>
param(
    [string]$RcPath = "$PSScriptRoot\..\parity\Notepad_plus.rc",
    [string]$OutPath = (Join-Path $env:TEMP "upstream_languages.tsv"),
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $RcPath)) { Write-Output "FATAL: missing fixture $RcPath"; exit 1 }

$text = [System.IO.File]::ReadAllText($RcPath, [System.Text.Encoding]::UTF8)
$at = $text.IndexOf('POPUP "&Language"')
if ($at -lt 0) { Write-Output 'FATAL: no "&Language" popup in the resource file'; exit 1 }

# Take the popup's own text: from the opener to the END that closes it at column
# four. Notepad++'s .rc has TWO "&Language" popups: the menu bar's, and the
# compact menu's, which lists the same languages grouped under A, B, C... The
# dump takes the first, and the terminator is matched on the indentation, because
# a nested POPUP (the alphabet groups, and "Define blank characters...") has its
# own END at a deeper indent. Taking both yields 196 rows for 98 languages.
$tail = $text.Substring($at)
$lines = @($tail -split "`r?`n")
$stop = $lines.Count
for ($i = 1; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^    END$') { $stop = $i; break }
}
$seg = $lines[0..($stop - 1)] -join "`n"

$rows = @()
foreach ($m in [regex]::Matches($seg, 'MENUITEM\s+"((?:[^"\\]|\\.)*)"\s*,\s*(IDM_LANG_\w+)')) {
    $label = $m.Groups[1].Value
    # The resource escape for a literal quote is "".
    $label = $label.Replace('""', '"')
    $rows += "LANG`t$($m.Groups[2].Value)`t$label"
}
if ($rows.Count -lt 60) { Write-Output "FATAL: only $($rows.Count) menu items parsed"; exit 1 }

$text2 = ($rows -join "`n") + "`n"
if ($Quiet) {
    [System.IO.File]::WriteAllText($OutPath, $text2, (New-Object System.Text.UTF8Encoding $false))
    Write-Output "wrote $OutPath ($($rows.Count) language menu items)"
}
else {
    Write-Output $text2
}
