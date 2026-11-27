# Check that the vendored C++ editor sources are present.
#
# The build script for macpad-scintilla degrades on purpose: if scintilla/ and
# lexilla/ are missing it emits a warning and builds a stub, so the Rust side
# still compiles. That is the right call for a contributor working on the core,
# and the wrong call for a release: the build succeeds, the tests pass, and the
# native editor surface that lets plugins drive the editor is simply gone.
#
# A silent feature loss looks exactly like a clean build, so CI runs this first
# and fails loudly, naming what is missing.
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$missing = @()
foreach ($d in @('scintilla', 'lexilla')) {
    $p = Join-Path $root "vendor\$d"
    if (-not (Test-Path $p)) {
        $missing += "vendor\$d"
        continue
    }
    $n = (Get-ChildItem $p -Recurse -File | Measure-Object).Count
    if ($n -lt 50) {
        $missing += "vendor\$d (only $n files)"
    }
}

if ($missing.Count -gt 0) {
    Write-Host "error: the vendored editor sources are missing:" -ForegroundColor Red
    $missing | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    Write-Host "The build will succeed without them and silently drop the native"
    Write-Host "editor surface. Restore them, or delete the feature deliberately."
    exit 1
}

Write-Host "OK: vendor/scintilla and vendor/lexilla are present."
