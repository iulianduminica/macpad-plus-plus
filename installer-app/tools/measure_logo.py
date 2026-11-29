#!/usr/bin/env python
"""Find the artwork's box in the master logo, and where the wordmark starts.

The master is one square: the rounded navy tile with the chameleon, the
document and the gear, and the "MacPad++" wordmark baked in along the bottom.
The installer draws the wordmark as live text, so it needs the artwork alone.
This measures the split rather than guessing at a crop.
"""
from PIL import Image
import os

SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                   "..", "..", "assets", "macpad-master.png")
NAVY = (0x23, 0x2B, 0x38)


def is_navy(p, tol=26):
    return sum(abs(a - b) for a, b in zip(p[:3], NAVY)) < tol


def main():
    im = Image.open(SRC).convert("RGBA")
    w, h = im.size
    px = im.load()

    # The tile: columns and rows that contain navy.
    cols = [x for x in range(w) if any(is_navy(px[x, y]) for y in range(0, h, 7))]
    rows = [y for y in range(h) if any(is_navy(px[x, y]) for x in range(0, w, 7))]
    print("tile: x %d..%d  y %d..%d" % (min(cols), max(cols), min(rows), max(rows)))

    # The wordmark is the band of rows near the bottom whose navy is broken by
    # a lot of white ink. Scan the ink fraction per row and find where it jumps.
    x0, x1 = min(cols), max(cols)
    y0, y1 = min(rows), max(rows)
    prev = 0.0
    for y in range(y0, y1, 8):
        ink = sum(1 for x in range(x0, x1, 4)
                  if px[x, y][3] > 0 and not is_navy(px[x, y]) and px[x, y][0] > 200)
        frac = ink / ((x1 - x0) // 4)
        if frac > 0.12 and prev <= 0.12:
            print("wordmark ink begins near y=%d (frac %.2f)" % (y, frac))
        prev = frac

    # The pluses are orange; find the orange rows to confirm the band.
    def is_orange(p):
        return p[0] > 170 and 60 < p[1] < 140 and p[2] < 90
    orows = [y for y in range(y0, y1, 4) if any(is_orange(px[x, y]) for x in range(x0, x1, 4))]
    if orows:
        print("orange rows: %d..%d" % (min(orows), max(orows)))


if __name__ == "__main__":
    main()
