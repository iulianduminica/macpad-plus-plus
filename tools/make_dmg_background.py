#!/usr/bin/env python
"""The drag-and-drop background for the macOS volume.

A .dmg that opens as a folder of icons is a directory wearing a disk image. The
shape people recognise is the one where the app sits on the left, the
Applications folder sits on the right, and an arrow says which way to go.

Three things the first version got wrong.

**The labels.** Finder paints the filename under each icon in the system label
colour. In light mode that is near-black, and on a dark volume it is unreadable
— the user's "macpad and applications are black and hard to see". There is no
knob for that colour in create-dmg, and the record that carries it is Apple's
binary .DS_Store format with no public contract. So the fix is the one available
to a designer: the text sits on a pale panel. Each icon stands on a light
drop-zone, which reads as a target and keeps the label legible in every
appearance mode.

**The geometry.** create-dmg's `--icon NAME x y` is the icon's **top-left**, not
its centre. The first version centred the cards on the same numbers, so every
icon sat to the right of the frame drawn around it. Here the icon's top-left is
the single source of truth and the card is derived from the centre it implies.

**The art.** A flat gradient crossed by a grid is a placeholder. This layers a
diagonal base, a radial glow behind each drop-zone, a soft vignette, and an
arrow that runs the brand's purple into its orange, so the colour itself carries
the direction. The grid is kept at a level that reads as texture rather than
graph paper, and the cards are opaque so nothing crosses them.

Sizes are in points, the space Finder lays the window out in. The @2x file is
the same art at double resolution, which is what a Retina display reads.
"""
import math
import os

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "installer")

W, H = 660, 400

# The brand, measured from the app's own palette.
NAVY_HI = (0x2B, 0x35, 0x4A)
NAVY_LO = (0x14, 0x1A, 0x25)
INK = (0xF7, 0xFF, 0xFF)
DIM = (0xB4, 0xBE, 0xCE)
SUB = (0x8B, 0x96, 0xAC)
PURPLE = (0x94, 0x52, 0xE6)
ORANGE = (0xCF, 0x57, 0x1B)
LAVENDER = (0xEC, 0xDB, 0xFE)
CARD = (0xEE, 0xF2, 0xF9)
CARD_EDGE = (0xC6, 0xCF, 0xDE)

# The icon's top-left, in points, exactly as create-dmg's --icon takes it. The
# card, the label band and the arrow are all derived from these.
ICON = 128
APP_ICON = (60, 118)
APPS_ICON = (470, 118)
CARD_R = 22
# The card is the icon's square plus this padding, and enough room below for the
# label Finder draws under it. Deriving it from the icon rect is the whole point:
# the first version centred the card on the icon's centre and offset it upward,
# so every icon poked out through the top of its own frame.
PAD = 20
LABEL_H = 22
LABEL_GAP = 6


def f(size, bold=False):
    for name in (
        ("segoeui-bold.ttf", "segoeuib.ttf", "arialbd.ttf")
        if bold
        else ("segoeui.ttf", "arial.ttf")
    ):
        p = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", name)
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def centre(site):
    """The centre Finder will draw the icon at, given its top-left."""
    return (site[0] + ICON // 2, site[1] + ICON // 2)


def card_rect(site):
    x, y = site
    return (x - PAD, y - PAD, x + ICON + PAD, y + ICON + LABEL_GAP + LABEL_H + PAD)


def base(w, h):
    img = Image.new("RGBA", (w, h))
    px = img.load()
    for y in range(h):
        for x in range(w):
            t = x / float(w) * 0.40 + y / float(h) * 0.60
            c = tuple(int(a + (b - a) * t) for a, b in zip(NAVY_HI, NAVY_LO))
            px[x, y] = c + (255,)
    return img


def glow(img, cx, cy, r, colour, strength, scale):
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    steps = 22
    for i in range(steps, 0, -1):
        t = i / float(steps)
        rr = r * t
        a = int(strength * (1.0 - t) ** 2.2)
        d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], fill=colour + (a,))
    img.alpha_composite(layer.filter(ImageFilter.GaussianBlur(int(30 * scale))))
    return img


def grid(img, scale):
    """Texture, not graph paper."""
    d = ImageDraw.Draw(img)
    w, h = img.size
    step = 92 * scale
    for x in range(step, w, step):
        d.line([(x, 0), (x, h)], fill=(255, 255, 255, 1), width=1)
    for y in range(step, h, step):
        d.line([(0, y), (w, y)], fill=(255, 255, 255, 1), width=1)
    return img


def vignette(img, scale):
    w, h = img.size
    m = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(m)
    d.rectangle([0, 0, w, h], fill=46)
    d.rounded_rectangle([28 * scale, 28 * scale, w - 28 * scale, h - 28 * scale],
                        radius=28 * scale, fill=0)
    m = m.filter(ImageFilter.GaussianBlur(int(70 * scale)))
    img.paste(Image.new("RGBA", (w, h), (7, 10, 17, 255)), (0, 0), m)
    return img


def card(img, site, scale):
    """The pale drop-zone an icon and its label stand on."""
    s = scale
    x0, y0, x1, y1 = [v * s for v in card_rect(site)]
    sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ds = ImageDraw.Draw(sh)
    ds.rounded_rectangle([x0 + 4 * s, y0 + 10 * s, x1 + 4 * s, y1 + 14 * s],
                         radius=CARD_R * s, fill=(4, 6, 12, 130))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(int(14 * s))))

    d = ImageDraw.Draw(img)
    d.rounded_rectangle([x0, y0, x1, y1], radius=CARD_R * s, fill=CARD + (255,))
    d.rounded_rectangle([x0, y0, x1, y1], radius=CARD_R * s,
                        outline=(255, 255, 255, 230), width=max(1, int(s)))
    # A dashed inner rule: the mark of a drop target.
    inset = 11 * s
    ix0, iy0, ix1, iy1 = x0 + inset, y0 + inset, x1 - inset, y1 - inset
    pen = (0x9A, 0xA6, 0xBA, 165)
    dash, gap = 10 * s, 8 * s
    w = max(1, int(1.4 * s))
    x = ix0
    while x < ix1:
        seg = min(dash, ix1 - x)
        d.line([(x, iy0), (x + seg, iy0)], fill=pen, width=w)
        d.line([(x, iy1), (x + seg, iy1)], fill=pen, width=w)
        x += dash + gap
    y = iy0
    while y < iy1:
        seg = min(dash, iy1 - y)
        d.line([(ix0, y), (ix0, y + seg)], fill=pen, width=w)
        d.line([(ix1, y), (ix1, y + seg)], fill=pen, width=w)
        y += dash + gap
    return img


def arrow(img, scale):
    """Purple at the app, orange at the folder: the colour is the direction."""
    s = scale
    _, ay0, _, _ = card_rect(APP_ICON)
    ax1, _, _, _ = card_rect(APPS_ICON)
    x0 = (card_rect(APP_ICON)[2] + 16) * s
    x1 = (ax1 - 16) * s
    y = (APP_ICON[1] + ICON // 2 + 14) * s
    rise = 44 * s

    pts = [(x0 + (x1 - x0) * (i / 260.0), y - math.sin(math.pi * i / 260.0) * rise)
           for i in range(261)]
    d = ImageDraw.Draw(img)
    width = max(2, int(5.5 * s))
    for i in range(len(pts) - 1):
        t = i / float(len(pts) - 2)
        c = tuple(int(a + (b - a) * t) for a, b in zip(PURPLE, ORANGE))
        d.line([pts[i], pts[i + 1]], fill=c + (255,), width=width, joint="curve")

    hx, hy = pts[-1]
    px_, py_ = pts[-18]
    ang = math.atan2(hy - py_, hx - px_)
    size = 24 * s
    for turn in (math.radians(150), math.radians(-150)):
        d.line([(hx, hy),
                (hx + size * math.cos(ang + turn), hy + size * math.sin(ang + turn))],
               fill=ORANGE + (255,), width=width)
    return img


def text(img, scale):
    s = scale
    d = ImageDraw.Draw(img)
    ti = f(int(36 * s), bold=True)
    w0 = d.textlength("MacPad", font=ti)
    d.text((44 * s, 28 * s), "MacPad", font=ti, fill=INK + (255,))
    d.text((44 * s + w0, 28 * s), "++", font=ti, fill=ORANGE + (255,))

    lab = "DRAG  &  DROP"
    lf = f(int(16 * s), bold=True)
    b = d.textbbox((0, 0), lab, font=lf)
    d.text(((img.size[0] - (b[2] - b[0])) / 2, (APP_ICON[1] + ICON // 2 + 62) * s),
           lab, font=lf, fill=DIM + (255,))


    return img


def build(scale, name):
    w, h = W * scale, H * scale
    img = base(w, h)
    for site, col, strength in ((APP_ICON, PURPLE, 110), (APPS_ICON, LAVENDER, 70)):
        cx, cy = centre(site)
        img = glow(img, cx * scale, (cy + 20) * scale, 165 * scale, col, strength, scale)
    img = grid(img, scale)
    img = vignette(img, scale)
    for site in (APP_ICON, APPS_ICON):
        img = card(img, site, scale)
    img = arrow(img, scale)
    img = text(img, scale)
    path = os.path.join(OUT, name)
    img.save(path)
    print("%-26s %4dx%-4d  %8d B" % (name, img.size[0], img.size[1], os.path.getsize(path)))
    return path


def icon_positions():
    """The --icon arguments that put the icons where the cards are."""
    return APP_ICON, APPS_ICON


def main():
    os.makedirs(OUT, exist_ok=True)
    build(1, "dmg-background.png")
    build(2, "dmg-background@2x.png")
    a, b = icon_positions()
    print("create-dmg --icon sites (top-left, points): app %s  applications %s" % (a, b))


if __name__ == "__main__":
    main()
