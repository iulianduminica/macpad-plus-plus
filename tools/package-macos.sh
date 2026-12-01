#!/usr/bin/env bash
# MacPad++ — build the macOS .app bundle and .dmg.
#
#   ./tools/package-macos.sh 0.1.3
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

VERSION="${1:-0.1.3}"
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
mkdir -p "$STAGE/.background"
cp -R "$APP" "$STAGE/MacPad.app"
ln -s /Applications "$STAGE/Applications" 2>/dev/null || true
# The terms travel with the volume. A GPL work that arrives without its licence
# text is not licensed to the person who received it, and the copy used to be
# `cp ... 2>/dev/null || true`, which is how a missing file becomes invisible:
# the Windows installer once shipped Notepad++'s licence and copyright for
# exactly that reason. So a missing licence stops the build here, by name.
for doc in README.md LICENSE COPYING.md; do
  if [ ! -f "$ROOT/$doc" ]; then
    echo "package-macos: $doc is missing from the repository root, so the volume would ship without it" >&2
    exit 1
  fi
  cp "$ROOT/$doc" "$STAGE/$doc"
done

# The drag-and-drop art. Finder draws the app and the Applications folder on
# top of this, which is why the picture leaves both sites empty: the arrow runs
# between them and the words say what to do. The @2x file is what a Retina
# display reads, and Finder picks it by name, so both go in.
BG="$ROOT/installer/dmg-background.png"
if [ -f "$BG" ] && [ -f "$ROOT/installer/dmg-background@2x.png" ]; then
  cp "$BG" "$STAGE/.background/dmg-background.png"
  cp "$ROOT/installer/dmg-background@2x.png" "$STAGE/.background/dmg-background@2x.png"
  echo "dmg background: $(basename "$BG") + @2x"
else
  echo "warning: no dmg background in installer/, the volume opens as a plain folder" >&2
fi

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

# The signature covers the bundle, and the staged copy is the one that ships, so
# the copy is signed after the original: signing the staged copy separately would
# leave the two bundles with different signatures and the check would pass on the
# one nobody downloads.
rm -rf "$STAGE/MacPad.app"
cp -R "$APP" "$STAGE/MacPad.app"

DMG="$DIST/MacPad-$VERSION-universal.dmg"
rm -f "$DMG"
# 1 = the styled volume was built. Set to 0 by either fallback path, and read by
# CI so a plain folder cannot be published as if it were the installer design.
STYLED=1

# create-dmg is the tool that writes the .DS_Store Finder reads for the window
# frame, the icon positions and the background picture. Doing that by hand means
# emitting Apple's binary .DS_Store format, and getting one record wrong shows up
# as a plain folder on someone's desktop with nothing failing in CI.
#
# When it is not installed the volume is still a working installer: the app and
# the Applications shortcut are both there and the drag still works. The styling
# is the thing that degrades, not the install.
CREATEDMG="${CREATE_DMG:-}"
if [ -z "$CREATEDMG" ] && command -v create-dmg >/dev/null 2>&1; then
  CREATEDMG=create-dmg
fi

if [ -n "$CREATEDMG" ]; then
  # The option list is the one create-dmg 1.3.0 accepts. `--hide` is not among
  # them: the run failed with "Unknown option: --hide", fell back to a plain
  # volume, and CI went green while printing that the layout was missing.
  #
  # `--background` is a SOURCE path, resolved from the working directory, not
  # the name inside the volume. Passing ".background/dmg-background.png" — the
  # in-volume path — made create-dmg fail with
  # "cp: .background/dmg-background.png: No such file or directory". The source
  # goes in, and create-dmg copies it into the staging tree itself. Both PNGs
  # are also pre-staged above, which is how the @2x reaches the volume.
  # --volname is the name of the mounted volume, so it is what the user reads in
  # the Finder sidebar while installing.
  # The icon sites are the ones tools/make_dmg_background.py drew the cards for.
  # --icon is the icon's TOP-LEFT, and the pale drop-zones in the art are derived
  # from that, so the two files have to agree: change one and the icons sit
  # outside their frames. The generator prints the pair it used.
  "$CREATEDMG" \
    --volname "MacPad++ $VERSION" \
    --volicon "$ROOT/installer/MacPad.icns" \
    --background "$ROOT/installer/dmg-background.png" \
    --window-pos 160 120 \
    --window-size 660 400 \
    --icon-size 128 \
    --text-size 12 \
    --icon "MacPad.app" 60 118 \
    --hide-extension "MacPad.app" \
    --app-drop-link 470 118 \
    "$DMG" \
    "$STAGE" || {
      echo "STYLING LOST: create-dmg failed, building a plain folder volume" >&2
      STYLED=0
      hdiutil create -volname "MacPad++ $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
    }
else
  echo "STYLING LOST: create-dmg not found, building a plain folder volume" >&2
  STYLED=0
  hdiutil create -volname "MacPad++ $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
fi
echo "styled: $STYLED"
rm -rf "$STAGE"

echo
echo "bundle: $APP"
echo "dmg:    $DMG"
ls -lh "$DMG"
