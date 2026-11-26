# MacPad++ — build the test plugin and run the plugin host against it.
#
#   .\tools\test-plugins.ps1
#
# Builds the cdylib in crates\plugins\test-plugin, then runs the integration
# test with MACPAD_TEST_PLUGIN_DLL pointing at it. That test is the only one
# that loads real native code, so it is opt-in: a plain `cargo test` skips it
# with a message.
param(
    [switch]$Release
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$profile = if ($Release) { "release" } else { "debug" }
if ($Release) { cargo build -p macpad-test-plugin --release } else { cargo build -p macpad-test-plugin }
if ($LASTEXITCODE -ne 0) { throw "building the test plugin failed" }

$dll = Join-Path $root "target\$profile\macpad_test_plugin.dll"
if (-not (Test-Path $dll)) {
    $dll = Get-ChildItem (Join-Path $root "target\$profile") -Filter 'macpad_test_plugin*.dll' |
        Select-Object -First 1 -ExpandProperty FullName
}
if (-not (Test-Path $dll)) { throw "test plugin dll not found under target\$profile" }
"plugin: $dll  ($((Get-Item $dll).Length) bytes)"

$env:MACPAD_TEST_PLUGIN_DLL = $dll
cargo test -p macpad-plugins --test live -- --nocapture
if ($LASTEXITCODE -ne 0) { throw "the plugin host test failed" }
"plugin host handshake: OK"
