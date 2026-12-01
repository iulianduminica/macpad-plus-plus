<#
.SYNOPSIS
    Build the one-file Windows Setup.

.DESCRIPTION
    Assembles the payload from the repository, embeds it in the installer, and
    leaves exactly one artifact in dist.

    The payload used to be staged in dist\setup\payload and read from there,
    which left 90 MB of build residue lying around and made the installer depend
    on a folder beside it. Now the tree is assembled under target\ (which is
    ignored), compressed into the binary at build time, and dist holds a single
    .exe.

.PARAMETER Invoker
    Build the asInvoker variant used by the automated checks. A release build
    asks for elevation, and a non-elevated harness cannot send input to an
    elevated window, so the two variants are separate binaries.
#>
[CmdletBinding()]
param(
    [switch]$Invoker,
    # CI builds the NSIS installer and the portable zip into the same dist folder
    # first. Clearing it there would delete them, so the packaging job asks for a
    # build that adds to dist rather than replacing it.
    [switch]$NoClean
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$cargo = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargo) { $env:PATH = "$cargo;$env:PATH" }

# A running Setup locks its own image, and the link step fails with "failed to
# remove file" when that happens.
Get-Process MacPad-Setup, uninstall -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

"editor ..."
# The package is macpad-app; the binary it produces is macpad.
cargo build --release -p macpad-app --message-format=short | Out-Null
if ($LASTEXITCODE -ne 0) { throw "the editor build failed" }

"payload ..."
$payload = Join-Path $root 'target\payload'
Remove-Item $payload -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path (Join-Path $payload 'localization') | Out-Null

Copy-Item (Join-Path $root 'target\release\macpad.exe') (Join-Path $payload 'macpad.exe') -Force
Copy-Item (Join-Path $root 'LICENSE') (Join-Path $payload 'LICENSE') -Force
Copy-Item (Join-Path $root 'COPYING.md') (Join-Path $payload 'COPYING.md') -Force
Copy-Item (Join-Path $root 'README.md') (Join-Path $payload 'README.md') -Force
foreach ($loc in (Get-ChildItem (Join-Path $root 'localization') -Filter '*.json')) {
    Copy-Item $loc.FullName (Join-Path $payload 'localization') -Force
}

$env:MACPAD_PAYLOAD_DIR = $payload
if ($Invoker) { $env:MACPAD_NO_ELEVATION = '1' } else { Remove-Item Env:MACPAD_NO_ELEVATION -ErrorAction SilentlyContinue }

"installer ..."
cargo build --release -p macpad-installer --message-format=short | Out-Null
if ($LASTEXITCODE -ne 0) { throw "the installer build failed" }

$built = Join-Path $root 'target\release\MacPad-Setup.exe'
$out = if ($Invoker) {
    Join-Path $root 'target\MacPad-Setup-invoker.exe'
} else {
    New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist') | Out-Null
    if (-not $NoClean) {
        # One artifact. Everything else that was here is build residue.
        Get-ChildItem (Join-Path $root 'dist') -Recurse -File | Remove-Item -Force
        Get-ChildItem (Join-Path $root 'dist') -Recurse -Directory | Remove-Item -Recurse -Force
    }
    Join-Path $root 'dist\MacPad-Setup.exe'
}
Copy-Item $built $out -Force

$bytes = (Get-Item $out).Length
"wrote $out"
"      $([math]::Round($bytes / 1MB, 2)) MB ($bytes bytes)"
"      payload: $((Get-ChildItem $payload -Recurse -File).Count) files, $((Get-ChildItem $payload -Recurse -File | Measure-Object Length -Sum).Sum) bytes unpacked"
