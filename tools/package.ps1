# MacPad++ — package the Windows build.
#
#   .\tools\package.ps1                     # uses version from Cargo.toml
#   .\tools\package.ps1 -Version 0.2.0
#
# Produces, in macpad\dist:
#   MacPad-<version>-x86_64-win64.zip       portable, no installer needed
#   MacPad-<version>-win64-Setup.exe        NSIS installer, if makensis exists
param(
    [string]$Version = "",
    [string]$Configuration = "release",
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $root "dist" }

$exe = Join-Path $root "target\$Configuration\macpad.exe"
if (-not (Test-Path $exe)) {
    throw "not built: $exe  (run: cargo build --release -p macpad-app)"
}
if (-not $Version) {
    $Version = (Get-Content (Join-Path $root "Cargo.toml") |
        Select-String -Pattern '^version = "([^"]+)"' |
        Select-Object -First 1).Matches[0].Groups[1].Value
}

$stage = Join-Path $OutDir "MacPad-$Version-x86_64-win64"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item $exe (Join-Path $stage "macpad.exe")
# The licence lives in the repository root, which is $root. It used to be read
# from "..\LICENSE", outside the tree: on a developer's machine that picks up
# whatever LICENSE sits beside the checkout, and every portable build produced
# here shipped Notepad++'s licence with Notepad++'s copyright in it. The
# Test-Path guard below made a missing file silent, so nothing said the licence
# had not been copied. A document that is not found is now an error.
foreach ($doc in @("README.md", "LICENSE", "COPYING.md")) {
    $src = Join-Path $root $doc
    if (-not (Test-Path $src)) { throw "$doc is not at $src; the package would ship without it" }
    Copy-Item $src (Join-Path $stage (Split-Path -Leaf $src))
}

# UI dictionaries: the app looks for a `localization` folder next to the exe.
$loc = Join-Path $root "localization"
if (Test-Path $loc) {
    Copy-Item $loc (Join-Path $stage "localization") -Recurse
    Write-Output "localization: $((Get-ChildItem $loc -Filter *.json).Count) dictionaries"
}

$zip = Join-Path $OutDir "MacPad-$Version-x86_64-win64.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $stage -DestinationPath $zip
Write-Output "zip:      $zip"

$makensis = Get-Command makensis -ErrorAction SilentlyContinue
if (-not $makensis) {
    $nsis = Get-ChildItem "C:\Program Files (x86)\NSIS\makensis.exe","C:\Program Files\NSIS\makensis.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($nsis) { $makensis = $nsis.FullName }
}
if (-not $makensis) {
    Write-Output "installer: skipped (makensis not found; install with: choco install nsis)"
    exit 0
}

# The resource file wants a numeric version, and $Version may carry a suffix
# (CI builds the smoke installer as "<ver>-smoke" so its output cannot be
# mistaken for the release's). Cut the suffix here, at the place that knows the
# string is a decoration, and hand the number to the script.
$numeric = ($Version -split '-')[0]
& $makensis "/DMACPAD_VERSION=$Version" "/DNUMERIC_VERSION=$numeric" "/DMACPAD_EXE=$exe" "/DMACPAD_ROOT=$root" "/DMACPAD_OUT=$OutDir" (Join-Path $root "installer\macpad.nsi")
if ($LASTEXITCODE -ne 0) { throw "makensis failed with $LASTEXITCODE" }
Write-Output "installer: $OutDir\MacPad-$Version-win64-Setup.exe"
