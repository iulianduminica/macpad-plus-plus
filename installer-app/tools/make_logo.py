#!/usr/bin/env python
"""Draw the brand gear in the installer's palette, for the setup window.

The mark is the same geometry app/src/tray.rs draws at 32 px: a ring with eight
trapezoid teeth and a round hole. Here it is rendered at 160 px in the purples
sampled from the reference, on the navy the window is painted in, so the logo
and the page share one background and the mark needs no alpha channel.
"""
import math
import os

from PIL import Image, ImageDraw

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "artwork")
S = 160
SS = 4                      # supersample, so the teeth have clean edges
BG = (0x21, 0x29, 0x39)
BODY = (0x94, 0x52, 0xE6)
TOOTH = (0xB8, 0x8A, 0xEE)
HILIGHT = (0xEC, 0xDB, 0xFE)

# The gear, in the same proportions the tray icon uses: the tip radius, the root
# radius, the hole, the tooth half-angle and the count.
R_TIP = 0.44
R_ROOT = 0.335
R_HOLE = 0.155
TEETH = 8
HALF = 0.34


def gear():
    img = Image.new("RGB", (S * SS, S * SS), BG)
    d = ImageDraw.Draw(img)
    c = S * SS / 2.0
    scale = S * SS

    # The ring: a filled disc at the root radius, then the hole punched out.
    d.ellipse([c - R_ROOT * scale, c - R_ROOT * scale, c + R_ROOT * scale, c + R_ROOT * scale],
              fill=BODY)
    for i in range(TEETH):
        a = 2 * math.pi * i / TEETH
        # A tooth is a trapezoid from the root circle out to the tip circle.
        pts = []
        for sign, r in ((-1, R_ROOT), (1, R_ROOT), (1, R_TIP), (-1, R_TIP)):
            ang = a + sign * HALF
            pts.append((c + r * scale * math.cos(ang), c + r * scale * math.sin(ang)))
        d.polygon(pts, fill=TOOTH)
    d.ellipse([c - R_HOLE * scale, c - R_HOLE * scale, c + R_HOLE * scale, c + R_HOLE * scale],
              fill=BG)
    # A short highlight arc on the upper left, so the mark is not a flat disc.
    d.arc([c - R_ROOT * scale, c - R_ROOT * scale, c + R_ROOT * scale, c + R_ROOT * scale],
          200, 250, fill=HILIGHT, width=int(0.03 * scale))

    return img.resize((S, S), Image.LANCZOS)


def main():
    os.makedirs(OUT, exist_ok=True)
    g = gear()
    g.save(os.path.join(OUT, "logo.png"))
    print("wrote %s  %dx%d  %d bytes" % (os.path.join(OUT, "logo.png"), g.width, g.height,
                                         os.path.getsize(os.path.join(OUT, "logo.png"))))


if __name__ == "__main__":
    main()
