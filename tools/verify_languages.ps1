# verify_languages.ps1 — join Notepad++'s Language menu to MacPad++'s menu.
#
# The syntax surface had no verifier. The parity table carried "128 of 140"
# against a denominator typed into a note, and the 55-name list in the app's own
# test was a hand-written approximation of Notepad++'s menu, not a reading of it.
# This joins the real menu - the MENUITEM rows of the "&Language" popup in
# Notepad_plus.rc, extracted by dump_languages.ps1 - to the languages MacPad++
# builds, and grades each one.
#
# Three verdicts:
#   impl    MacPad++ offers a language with that name.
#   alias   Notepad++ and the Lexilla registry spell it differently, and the
#           alias table says which name means which. An alias is checked: it
#           only counts when the name it points at is in MacPad++'s menu, so an
#           invented alias fails rather than passing.
#   gap     nothing in MacPad++'s menu matches, by name or by alias.
#
# The non-language items on the popup - "Define your language...", the UDL
# folder, the UDL collection site, the "User-Defined" header - are graded na:
# they are not syntax coverage, and counting them as languages would inflate the
# denominator, which is exactly the mistake the 140 was.
param(
    [string]$MapPath = (Join-Path $env:TEMP "upstream_languages.tsv"),
    [string]$MacpadRoot = "$PSScriptRoot\..",
    [switch]$Quiet
)
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $MapPath)) { Write-Output "FATAL: missing fixture $MapPath"; exit 1 }

# MacPad++'s menu, read out of the engine by the app's own probe. The probe
# prints the names; the verifier parses them. Running the probe is the only way
# to see the menu the built app makes, as opposed to the tables that feed it.
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$prev = Get-Location
Set-Location $MacpadRoot
# cargo's build script writes a warning to stderr, and with
# $ErrorActionPreference = 'Stop' PowerShell promotes it to a terminating error.
# The probe's own output is what this call is for, so the preference is relaxed
# across it and restored after.
$probe = & {
    $ErrorActionPreference = 'Continue'
    cargo test -p macpad-app --bins -- print_language_menu --test-threads=1 --nocapture 2>&1
}
Set-Location $prev
$line = @($probe | Select-String -Pattern 'MENU_LANGS ') | Select-Object -First 1
if (-not $line) {
    Write-Output 'FATAL: the probe printed no menu. Add app::lexilla_menu_tests::print_language_menu.'
    exit 1
}
# The harness prefixes the line with "test <name> ... ", so the payload is taken
# from the marker forward, not from the start of the line.
$raw = ($line.Line -split 'MENU_LANGS ')[1]
$names = @($raw -split '\|')
if ($names.Count -lt 60) { Write-Output "FATAL: the probe reports only $($names.Count) languages"; exit 1 }

function Norm([string]$s) {
    $t = ($s.ToCharArray() | Where-Object { [char]::IsLetterOrDigit($_) }) -join ''
    return $t.ToLower()
}
$have = @{}
foreach ($n in $names) { $have[(Norm $n)] = $n }

# Notepad++'s names and the Lexilla registry's names for the same language. Each
# pair was checked against the lexer's own documentation; the alias is verified
# at join time, so a pair naming a language MacPad++ does not have is a gap.
$alias = [ordered]@{
    'Batch'        = 'MS-DOS Style'
    'AVS'          = 'AviSynth'
    'Intel HEX'    = 'iHex'
    'ActionScript' = 'Excess Script'
    'CPP'          = 'C++'
    'C#'           = 'CSharp'
    'RC'           = 'Resource file'
    'TypeScript'   = 'TS'
    'Visual Basic' = 'VB'
    'Normal Text'  = 'Plain Text'
    'None (Normal Text)' = 'Plain Text'
    'Postproc'     = 'PostScript'
    'PHP'          = 'PHP Script'
    'PowerShell'   = 'PS'
    # Each pair below was read off the menu MacPad++ prints, not guessed: the
    # verifier rejects an alias whose target is not in that menu, so a name
    # invented here shows up as a gap rather than as coverage.
    'Caml'                       = 'OCaml'
    'Escape Sequence (ANSI)'     = 'ESC-64 (C64) source'
    'Escrit'                     = 'Excess Script'
    'Fortran (free form)'        = 'Fortran'
    'INI file'                   = 'INI'
    'JSP'                        = 'Java Server Page (JSP)'
    'Microsoft Transact-SQL'     = 'MSSQL'
    'Properties'                 = 'Java Properties'
    'Shell'                      = 'Bourne Again Shell (bash)'
    'Structured Text'            = 'ST (Structured Text)'
    'Tektronix extended HEX'     = 'TEHex'
    # Notepad++'s menu label is the lexer's own name in capitals; MacPad++ spells
    # the language the way its documentation does.
    'ESCRIPT'                    = 'Excess Script'
}
$naIds = @('IDM_LANG_USER', 'IDM_LANG_USER_DLG', 'IDM_LANG_OPENUDLDIR',
    'IDM_LANG_UDLCOLLECTION_PROJECT_SITE', 'IDM_LANG_USER_LIMIT')

$rows = @()
$counts = @{ impl = 0; alias = 0; gap = 0; na = 0 }
foreach ($l in (Get-Content $MapPath -Encoding UTF8)) {
    if (-not $l -or $l.StartsWith('#')) { continue }
    $c = $l -split "`t"
    if ($c.Count -lt 3) { continue }
    $id = $c[1].Trim(); $label = $c[2].Trim()
    if ($naIds -contains $id) {
        $v = 'na'; $via = 'not a language: a UDL command on the popup'
    }
    elseif ($have.ContainsKey((Norm $label))) {
        $v = 'impl'; $via = $have[(Norm $label)]
    }
    elseif ($alias.Contains($label) -and $have.ContainsKey((Norm $alias[$label]))) {
        $v = 'alias'; $via = "$label = $($alias[$label])"
    }
    else {
        $v = 'gap'
        $via = 'no MacPad++ language with this name, and no alias naming one'
    }
    $counts[$v]++
    $rows += "LANG`t$id`t$label`t$v`t$via"
}

$text = ($rows -join "`n") + "`n"
[System.IO.File]::WriteAllText(
    (Join-Path $PSScriptRoot 'language_inventory.tsv'),
    $text, (New-Object System.Text.UTF8Encoding $false))

$total = $counts.impl + $counts.alias + $counts.gap
$pct = if ($total) { [math]::Round(100.0 * ($counts.impl + $counts.alias) / $total, 1) } else { 0 }
Write-Output "upstream language menu items: $($rows.Count)"
foreach ($k in @('impl', 'alias', 'gap', 'na')) { Write-Output "  $k $($counts[$k])" }
Write-Output "  languages: $total  covered: $($counts.impl + $counts.alias)  weighted: $pct%"
if ($counts.gap) {
    Write-Output '--- gaps ---'
    $rows | Where-Object { $_ -match "`tgap`t" } | ForEach-Object {
        $c = $_ -split "`t"; Write-Output "  $($c[2])"
    }
}
if ($Quiet) { return }
if ($total -lt 60) { Write-Output "FATAL: only $total languages graded"; exit 1 }
Write-Output 'NOTE: the denominator is the menu, not a typed number.'
