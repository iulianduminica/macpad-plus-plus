#!/usr/bin/env python
"""A subset font carrying the glyphs an accelerator display needs.

The macOS convention for a shortcut is symbols: ⌘ ⌥ ⇧ ⌃, and the arrows and
returns for the navigation keys. egui's bundled fonts do not have most of them.
Measured against the four files in epaint_default_fonts 0.32.3:

  proportional (Ubuntu-Light)  none of them
  monospace (Hack)             ⇧ ↑ ↓ ← → ↖ ↘ ↩ ⇥
  ⌥ (U+2325) and ⌃ (U+2303)    in no bundled font at all

So drawing "⌥⇧⌘S" in a menu on the default font paints hollow boxes. That is
the failure this project already met with U+2192 in the installer, and the fix
is the same shape: do not render a glyph the font does not have.

DejaVu Sans covers every codepoint the display uses. The whole font is 757 KB,
which is 6.5% of the editor's binary, and the project's rule is to stay smaller
than the program it replaces. Subsetting to the 18 codepoints the accelerator
display emits brings it to a few kilobytes.

DejaVu is under its own permissive licence (Bitstream Vera plus DejaVu additions)
and is free to redistribute; the notice is in THIRD-PARTY-NOTICES.md.
"""
import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "app", "fonts")

# Every codepoint Accel::display can emit.
CODEPOINTS = [
    0x2318,  # ⌘ command
    0x2325,  # ⌥ option
    0x21E7,  # ⇧ shift
    0x2303,  # ⌃ control
    0x2191,  # ↑
    0x2193,  # ↓
    0x2190,  # ←
    0x2192,  # →
    0x2196,  # ↖ home
    0x2198,  # ↘ end
    0x21DE,  # ⇞ page up
    0x21DF,  # ⇟ page down
    0x2326,  # ⌦ forward delete
    0x232B,  # ⌫ backspace
    0x21A9,  # ↩ return
    0x21E5,  # ⇥ tab
    0x2423,  # ␣ space
    0x002B,  # + the separator, for the non-mac form
]

SOURCES = [
    r"C:\Windows\Fonts\DejaVuSans.ttf",
]


def find_source():
    for p in SOURCES:
        if os.path.exists(p):
            return p
    return None


def main():
    src = find_source()
    if not src:
        print("no DejaVu Sans on this machine; cannot build the subset", file=sys.stderr)
        return 1
    have = TTFont(src).getBestCmap()
    missing = [c for c in CODEPOINTS if c not in have]
    if missing:
        print("source lacks: %s" % ", ".join("U+%04X" % c for c in missing), file=sys.stderr)

    os.makedirs(OUT, exist_ok=True)
    dest = os.path.join(OUT, "accel-glyphs.ttf")
    # --name-IDs= drops the name table. It was 10,266 of the file's 13,228
    # bytes: a subset carrying 18 glyphs has nothing about family, style or
    # copyright that anyone using it will read.
    argv = [src, "--output-file=%s" % dest, "--layout-features=", "--name-IDs="]
    argv += ["--unicodes=%s" % ",".join("U+%04X" % c for c in CODEPOINTS)]
    argv += ["--no-hinting", "--desubroutinize", "--notdef-outline"]
    subset.main(argv)

    f = TTFont(dest)
    cmap = f.getBestCmap()
    kept = [c for c in CODEPOINTS if c in cmap]
    print("%s  %d B  %d of %d glyphs" % (os.path.basename(dest), os.path.getsize(dest), len(kept), len(CODEPOINTS)))
    lost = [c for c in CODEPOINTS if c not in cmap]
    if lost:
        print("  dropped: %s" % ", ".join("U+%04X" % c for c in lost), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
