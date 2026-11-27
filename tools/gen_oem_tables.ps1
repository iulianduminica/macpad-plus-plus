# Generate the OEM code page tables from Windows, validated against .NET.
#
# A code page table written from memory is a guess with 128 chances to be wrong,
# and a wrong entry silently corrupts a file. So this does not use my memory of
# the tables at all: it asks two independent implementations - the Windows API
# (MultiByteToWideChar) and .NET's Encoding - and refuses to emit a page where
# they disagree. Agreement between two implementations written by different
# people against the same specification is the strongest check available here.
#
# The mechanism itself is checked against CP850, whose first entry is the
# widely-known U+00C7 (LATIN CAPITAL LETTER C WITH CEDILLA). An earlier version
# of this script marshalled the output as a `char[]`, which hands back one entry
# per byte and splits every scalar in half; it produced a table of complete
# nonsense that looked entirely plausible, and only the CP850 check caught it.
#
# Run as:  powershell -File tools/gen_oem_tables.ps1
Add-Type -Namespace Win32 -Name CpGen3 -MemberDefinition @'
[DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern int MultiByteToWideChar(
    uint CodePage, uint dwFlags, byte[] lpMultiByteStr, int cbMultiByte,
    System.Text.StringBuilder lpWideCharStr, int cchWideChar);
'@

function Get-ApiTable {
    param([uint32]$Cp)
    $bytes = [byte[]]::new(128)
    for ($i = 0; $i -lt 128; $i++) { $bytes[$i] = [byte](0x80 + $i) }
    $sb = New-Object System.Text.StringBuilder 256
    $n = [Win32.CpGen3]::MultiByteToWideChar($Cp, 0, $bytes, 128, $sb, 128)
    if ($n -ne 128) { throw "CP$Cp mapped $n of 128 bytes" }
    $s = $sb.ToString()
    if ($s.Length -lt 128) { throw "CP$Cp returned $($s.Length) chars, expected 128" }
    return $s
}

function Get-DotNetTable {
    param([int]$Cp)
    $enc = [System.Text.Encoding]::GetEncoding($Cp)
    $bytes = [byte[]]::new(128)
    for ($i = 0; $i -lt 128; $i++) { $bytes[$i] = [byte](0x80 + $i) }
    return $enc.GetString($bytes)
}

# The mechanism check.
$m = Get-ApiTable -Cp 850
if ([int][char]$m[0] -ne 0x00C7) {
    throw ("mechanism check failed: CP850 0x80 -> U+{0:X4}, expected U+00C7" -f [int][char]$m[0])
}
Write-Output "mechanism check passed: CP850 0x80 = U+00C7"

foreach ($cp in @(720, 775)) {
    $a = Get-ApiTable -Cp ([uint32]$cp)
    $d = Get-DotNetTable -Cp $cp
    $diff = @()
    for ($i = 0; $i -lt 128; $i++) {
        if ([int][char]$a[$i] -ne [int][char]$d[$i]) {
            $diff += ('0x{0:X2}: api U+{1:X4} vs net U+{2:X4}' -f (0x80 + $i), [int][char]$a[$i], [int][char]$d[$i])
        }
    }
    if ($diff.Count -gt 0) {
        Write-Output ("CP$cp DISAGREES between Windows and .NET at $($diff.Count) of 128 entries; not emitting.")
        $diff | Select-Object -First 8 | ForEach-Object { Write-Output "  $_" }
        continue
    }
    $lines = @()
    $lines += ('pub const CP' + $cp + ': [char; 128] = [')
    for ($r = 0; $r -lt 128; $r += 8) {
        $lines += ('    // 0x{0:X2} ..' -f (0x80 + $r))
        $vals = @()
        for ($c = 0; $c -lt 8; $c++) {
            $vals += ('\u{0:X4}' -f [int][char]$a[$r + $c])
        }
        $lines += ('    ' + ($vals -join ', ') + ',')
    }
    $lines += ']'
    $path = Join-Path $env:TEMP ('cp' + $cp + '.rs.txt')
    [System.IO.File]::WriteAllLines($path, [string[]]$lines, (New-Object System.Text.UTF8Encoding $false))
    Write-Output ("CP$cp : Windows and .NET agree on all 128 entries; wrote " + $path)
}
