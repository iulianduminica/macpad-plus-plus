#!/usr/bin/env python
"""The drag-and-drop background for the macOS volume.

A .dmg that opens as a folder of icons is a directory wearing a disk image. The
shape people recognise is the one where the app sits on the left, the
Applications folder sits on the right, and an arrow says which way to go. The
arrow and the words are the whole interface: nothing runs, nothing asks for a
password, and the install is one drag.

The art leaves the two icon sites empty. Finder draws the app and the folder
there, so anything painted under them is hidden by the thing it is meant to
frame.

Sizes are in points, the coordinate space Finder lays the window out in. The
@2x file is the same art at double resolution, which is what a Retina display
reads.
"""
import math
import os

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "installer")

# Points, matching the window the layout script asks Finder for.
W, H = 660, 400

# The brand, measured from the app's own palette.
NAVY_TOP = (0x23, 0x2B, 0x38)
NAVY_BOT = (0x1B, 0x22, 0x2E)
INK = (0xF7, 0xFF, 0xFF)
DIM = (0x9A, 0xA3, 0xB0)
GRID = (0x2C, 0x36, 0x46)
PURPLE = (0x94, 0x52, 0xE6)
ORANGE = (0xCF, 0x57, 0x1B)

# The two icon sites. The app lands at the left one, Applications at the right,
# and the arrow runs between them.
APP_SITE = (120, 150)
APPS_SITE = (540, 150)


def font(size):
    for path in (
        r"C:\Windows\Fonts\SegoeUI.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ):
        if os.path.exists(path):
            return ImageFont.truetype(path, size)
    return ImageFont.load_default()


def gradient(w, h):
    img = Image.new("RGBA", (w, h))
    px = img.load()
    for y in range(h):
        t = y / float(max(1, h - 1))
        row = tuple(int(a + (b - a) * t) for a, b in zip(NAVY_TOP, NAVY_BOT))
        for x in range(w):
            px[x, y] = row + (255,)
    return img


def grid(img, step):
    d = ImageDraw.Draw(img)
    w, h = img.size
    for x in range(0, w, step):
        d.line([(x, 0), (x, h)], fill=GRID + (70,), width=1)
    for y in range(0, h, step):
        d.line([(0, y), (w, y)], fill=GRID + (70,), width=1)
    return img


def arrow(img, scale):
    """A curved arrow from the app site to the Applications site."""
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    w, h = img.size
    x0 = (APP_SITE[0] + 78) * scale
    x1 = (APPS_SITE[0] - 78) * scale
    y = (APP_SITE[1] + 62) * scale
    rise = 46 * scale

    pts = []
    steps = 220
    for i in range(steps + 1):
        t = i / float(steps)
        x = x0 + (x1 - x0) * t
        # A shallow arc: it lifts off the app and lands level with the folder.
        yy = y - math.sin(math.pi * t) * rise
        pts.append((x, yy))

    width = int(4.5 * scale)
    d.line(pts, fill=PURPLE + (255,), width=width, joint="curve")

    # The head, drawn as a chevron so it reads at both scales.
    hx, hy = pts[-1]
    px_, py_ = pts[-14]
    ang = math.atan2(hy - py_, hx - px_)
    size = 20 * scale
    for turn in (math.radians(150), math.radians(-150)):
        d.line(
            [(hx, hy), (hx + size * math.cos(ang + turn), hy + size * math.sin(ang + turn))],
            fill=PURPLE + (255,),
            width=width,
        )

    glow = layer.filter(ImageFilter.GaussianBlur(6 * scale))
    img.alpha_composite(glow)
    img.alpha_composite(layer)
    return img


def label(img, scale):
    d = ImageDraw.Draw(img)
    w, _ = img.size
    text = "Drag & Drop"
    f = font(int(17 * scale))
    box = d.textbbox((0, 0), text, font=f)
    tw = box[2] - box[0]
    x = (w - tw) // 2
    y = int((APP_SITE[1] + 78) * scale)
    d.text((x, y), text, font=f, fill=DIM + (255,))
    return img


def title(img, scale):
    d = ImageDraw.Draw(img)
    f = font(int(30 * scale))
    d.text((int(40 * scale), int(34 * scale)), "MacPad++", font=f, fill=INK + (255,))
    # The pluses in the brand orange, the way the app's own icon sets them.
    base = font(int(30 * scale))
    w0 = d.textlength("MacPad", font=base)
    d.text((int(40 * scale) + w0, int(34 * scale)), "++", font=base, fill=ORANGE + (255,))
    return img


def build(scale, name):
    img = gradient(W * scale, H * scale)
    img = grid(img, 44 * scale)
    img = title(img, scale)
    img = arrow(img, scale)
    img = label(img, scale)
    path = os.path.join(OUT, name)
    img.save(path)
    print("%-26s %4dx%-4d  %7d B" % (name, img.size[0], img.size[1], os.path.getsize(path)))
    return path


def main():
    os.makedirs(OUT, exist_ok=True)
    build(1, "dmg-background.png")
    build(2, "dmg-background@2x.png")


if __name__ == "__main__":
    main()
