#!/usr/bin/env python
"""Build the installer's logo from the real brand mark.

The first version of the installer drew a gear in the reference's purples. That
is not the MacPad++ logo: the brand is a chameleon on a document with an orange
gear carrying an R, on the navy tile. The user said so, and they are the one
whose product it is.

The master artwork has the wordmark baked in along the bottom. The installer
draws the wordmark as live text, in the brand's own colours, so the mark is
cropped above it. The crop is measured, not eyeballed: the tile fills the
1024 square, the gear's last orange row is 740, and the wordmark's first white
row is 801.
"""
import os

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, "..", "..", "assets", "macpad-master.png")
OUT = os.path.join(HERE, "artwork")

# Measured from the master: the artwork ends and the wordmark begins.
CROP = (36, 36, 990, 782)
SIZE = 256


def main():
    os.makedirs(OUT, exist_ok=True)
    im = Image.open(SRC).convert("RGBA")
    mark = im.crop(CROP)
    mark = mark.resize((SIZE, SIZE), Image.LANCZOS)

    # The window paints the page in #212939. The brand tile is #232B38, three
    # steps away, and at 136 px that difference is visible as the edge of a
    # square: a pasted rectangle with a seam, not artwork on a page. The tile's
    # navy is remapped to the page's, which makes the tile's outline disappear
    # and leaves the chameleon, the document and the gear sitting on the page.
    BG = (0x21, 0x29, 0x39, 255)
    NAVY_BRAND = (0x23, 0x2B, 0x38)
    px = mark.load()
    mw, mh = mark.size
    for y in range(mh):
        for x in range(mw):
            r, g, b, a = px[x, y]
            if (abs(r - NAVY_BRAND[0]) <= 4 and abs(g - NAVY_BRAND[1]) <= 4
                    and abs(b - NAVY_BRAND[2]) <= 4):
                px[x, y] = (BG[0], BG[1], BG[2], a)

    page = Image.new("RGBA", (SIZE, SIZE), BG)
    page.alpha_composite(mark)
    page.save(os.path.join(OUT, "logo.png"))
    open(os.path.join(OUT, "logo.rgba"), "wb").write(page.tobytes())
    print("logo: %dx%d from crop %s, %d bytes of RGBA"
          % (SIZE, SIZE, CROP, len(page.tobytes())))


if __name__ == "__main__":
    main()
