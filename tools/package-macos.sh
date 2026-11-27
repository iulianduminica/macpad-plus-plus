#!/usr/bin/env bash
# MacPad++ — build the macOS .app bundle and .dmg.
#
#   ./tools/package-macos.sh 0.1.0
#
# Needs both release binaries built for their Apple targets:
#   cargo build --release -p macpad-app --target aarch64-apple-darwin
#   cargo build --release -p macpad-app --target x86_64-apple-darwin
#
# Only macOS can do this: `lipo`, `codesign` and `hdiutil` are Apple tools.
#
# MACPAD_STUB=1 assembles the bundle and the dmg staging folder without the
# Apple tools, so the layout, Info.plist and resource copying can be checked on
# any machine (and in CI) without a runner.
set -euo pipefail

VERSION="${1:-0.1.0}"
STUB="${MACPAD_STUB:-0}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST="$ROOT/dist"
ARM="$ROOT/target/aarch64-apple-darwin/release/macpad"
X86="$ROOT/target/x86_64-apple-darwin/release/macpad"

if [ "$STUB" != "1" ]; then
  for bin in "$ARM" "$X86"; do
    if [ ! -x "$bin" ]; then
      echo "missing $bin — build it first:" >&2
      echo "  cargo build --release -p macpad-app --target $(basename "$(dirname "$(dirname "$bin")")")" >&2
      exit 1
    fi
  done
fi

APP="$DIST/MacPad.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"

# Universal binary: one executable for Apple Silicon and Intel.
if [ "$STUB" = "1" ]; then
  echo "MACPAD_STUB=1: writing a placeholder executable instead of lipo" >&2
  printf '#!/bin/sh\n# placeholder for the universal binary\n' > "$APP/Contents/MacOS/macpad"
  chmod +x "$APP/Contents/MacOS/macpad"
else
  lipo -create "$ARM" "$X86" -output "$APP/Contents/MacOS/macpad"
  lipo -info "$APP/Contents/MacOS/macpad"
fi

# The icon is required, not optional. A missing asset used to fall through the
# `if [ -f ]` guard with no icon key at all, which produced a bundle that built,
# signed and mounted cleanly and showed a blank generic icon in the volume, the
# Dock and Finder - the one place a user looks first. Regenerate it with
# tools/make_icon.ps1 and tools/make_icon_files.ps1.
if [ ! -f "$ROOT/installer/MacPad.icns" ]; then
  echo "error: $ROOT/installer/MacPad.icns is missing." >&2
  echo "       build it: powershell -File tools/make_icon_files.ps1" >&2
  exit 1
fi
cp "$ROOT/installer/MacPad.icns" "$APP/Contents/Resources/MacPad.icns"
ICON_KEY=$'\t<key>CFBundleIconFile</key>\n\t<string>MacPad</string>\n'

# UI dictionaries: the app looks in Contents/Resources/localization.
if [ -d "$ROOT/localization" ]; then
  cp -R "$ROOT/localization" "$APP/Contents/Resources/localization"
  echo "localization: $(ls "$APP/Contents/Resources/localization" | wc -l | tr -d ' ') dictionaries"
fi

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key>
	<string>MacPad++</string>
	<key>CFBundleDisplayName</key>
	<string>MacPad++</string>
	<key>CFBundleExecutable</key>
	<string>macpad</string>
	<key>CFBundleIdentifier</key>
	<string>com.macpad.editor</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleVersion</key>
	<string>$VERSION</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSHumanReadableCopyright</key>
	<string>GPL-3.0-or-later</string>
	<key>NSPrincipalClass</key>
	<string>NSApplication</string>
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>Plain Text Document</string>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>public.plain-text</string>
				<string>public.source-code</string>
				<string>public.data</string>
			</array>
		</dict>
	</array>
$ICON_KEY</dict>
</plist>
PLIST

printf 'APPL????' > "$APP/Contents/PkgInfo"

STAGE="$DIST/dmg-staging"
rm -rf "$STAGE"
mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/MacPad.app"
ln -s /Applications "$STAGE/Applications" 2>/dev/null || true
cp "$ROOT/README.md" "$STAGE/README.md" 2>/dev/null || true

if [ "$STUB" = "1" ]; then
  echo "stub: bundle at $APP, dmg staging at $STAGE"
  echo "Apple-only steps skipped: lipo, codesign, hdiutil"
  exit 0
fi

# Ad-hoc signature: enough for the same machine, not for distribution.
# Set MACPAD_SIGN_IDENTITY to a Developer ID for a notarizable build.
if [ -n "${MACPAD_SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$MACPAD_SIGN_IDENTITY" "$APP"
else
  codesign --force --deep --sign - "$APP"
fi
codesign --verify --verbose=2 "$APP" || true

DMG="$DIST/MacPad-$VERSION-universal.dmg"
rm -f "$DMG"
hdiutil create -volname "MacPad $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
rm -rf "$STAGE"

echo
echo "bundle: $APP"
echo "dmg:    $DMG"
ls -lh "$DMG"
