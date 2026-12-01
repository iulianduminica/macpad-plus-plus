#!/usr/bin/env python
"""The macOS volume's background, as a modern static composition.

Finder draws `.background/dmg-background.png` as the volume's wallpaper. It is a
plain PNG: no APNG, no video, no CoreAnimation, no timer. Nothing in it can
move. What can be done is depth — the layered, luminous look a person reads as
"modern" — and that is what this builds.

Layers, back to front:

  base      a deep navy, not flat: two close tones on a vertical
  aurora    large radial fields of the brand's purple, a cool blue and the
            brand's orange, blurred into one another. This is the mesh-gradient
            look: colour that arrives as light rather than as a fill
  streaks   a few wide diagonal bands of light, far below legibility
  grain     per-pixel noise. A smooth dark gradient bands across a display;
            grain breaks that and reads as film
  cards     the drop-zones. Light, with a bright top edge and a soft shadow —
            glass. They are light because Finder paints the filename in the
            system label colour, near-black in light mode, and the two names a
            person must read are MacPad.app and Applications
  arrow     the brand's purple into its orange, so the colour carries direction
  type      the wordmark, with the pluses in the brand's orange

The icon sites are create-dmg's: `--icon NAME x y` is the icon's TOP-LEFT, not
its centre. The cards are derived from that rect, and the pair is printed so
tools/package-macos.sh can be checked against it.
"""
import math
import os
import random

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "installer")

W, H = 660, 400
ICON = 128
# The icon top-lefts, in points. package-macos.sh passes these to --icon.
APP_ICON = (60, 118)
APPS_ICON = (470, 118)

# The brand, from the logo's own values.
NAVY = (0x21, 0x29, 0x39)
NAVY_DEEP = (0x14, 0x1A, 0x26)
PURPLE = (0x94, 0x52, 0xE6)
ORANGE = (0xCF, 0x57, 0x1B)
ORANGE_UP = (0xE4, 0x6C, 0x2C)
BLUE = (0x2F, 0x7D, 0xF6)
INK = (0xF7, 0xFF, 0xFF)

PAD = 20
LABEL_H = 22
LABEL_GAP = 6
CARD_R = 26


def font(size, bold=False):
    for name in (("segoeui-bold.ttf", "arialbd.ttf") if bold else ("segoeui.ttf", "arial.ttf")):
        p = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", name)
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def centre(site):
    return (site[0] + ICON // 2, site[1] + ICON // 2)


def card_rect(site):
    x, y = site
    return (x - PAD, y - PAD, x + ICON + PAD, y + ICON + LABEL_GAP + LABEL_H + PAD)


def base(scale):
    """Two close navies, so the field has a direction instead of a fill."""
    w, h = W * scale, H * scale
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    for y in range(h):
        t = y / float(h)
        c = tuple(int(NAVY[i] + (NAVY_DEEP[i] - NAVY[i]) * t) for i in range(3))
        d.line([(0, y), (w, y)], fill=c)
    return img


def aurora(scale):
    """The colour fields: big, soft, overlapping. Light, not shapes."""
    w, h = W * scale, H * scale
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    fields = [
        # (centre x, centre y, radius, colour, alpha)
        (0.15, 0.28, 0.64, PURPLE, 186),
        (0.87, 0.74, 0.60, PURPLE, 140),
        (0.79, 0.20, 0.44, BLUE, 124),
        (0.50, 0.98, 0.48, ORANGE, 104),
        (0.31, 0.04, 0.36, BLUE, 80),
    ]
    steps = 44
    for cx, cy, r, col, a in fields:
        rad = int(r * w)
        x, y = int(cx * w), int(cy * h)
        # Concentric discs stand in for a radial gradient: PIL has no gradient
        # primitive, and the blur that follows turns the steps into one field.
        for i in range(steps, 0, -1):
            t = i / float(steps)
            rr = int(rad * t)
            alpha = int(a * (1.0 - t) ** 1.6)
            d.ellipse([x - rr, y - rr, x + rr, y + rr], fill=col + (alpha,))
    return layer.filter(ImageFilter.GaussianBlur(int(70 * scale)))


def streaks(scale):
    """Wide diagonal bands of light, kept far below legibility."""
    w, h = W * scale, H * scale
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    for i, (x0, a) in enumerate([(0.05, 26), (0.34, 18), (0.62, 22), (0.88, 14)]):
        x = int(x0 * w)
        width = int((0.10 + 0.03 * (i % 3)) * w)
        d.polygon([(x, 0), (x + width, 0),
                   (x + width - int(0.22 * w), h), (x - int(0.22 * w), h)],
                  fill=(255, 255, 255, a))
    return layer.filter(ImageFilter.GaussianBlur(int(26 * scale)))


def sweep(img, scale):
    """One broad diagonal of light across the upper field."""
    w, h = img.size
    layer = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    band = int(0.30 * w)
    for i in range(band):
        x = int(0.05 * w) + i
        a = int(30 * math.sin(math.pi * i / float(band)))
        d.line([(x, 0), (x - int(0.42 * w), h)], fill=(255, 255, 255, a), width=2)
    img.alpha_composite(layer.filter(ImageFilter.GaussianBlur(int(30 * scale))))


def grain(img, scale, amount=7):
    """Per-pixel noise. A dark smooth gradient bands; grain breaks the bands."""
    w, h = img.size
    rnd = random.Random(7)
    noise = Image.new("L", (w, h))
    px = noise.load()
    for y in range(h):
        for x in range(w):
            px[x, y] = 128 + rnd.randint(-amount, amount)
    noise = noise.filter(ImageFilter.GaussianBlur(0.6 * scale))
    return Image.blend(img, Image.merge("RGB", (noise, noise, noise)), 0.055)


def card_glow(img, rect, scale, colour):
    """A coloured bloom behind a card, so the panel floats on light."""
    x0, y0, x1, y1 = [int(v * scale) for v in rect]
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
    rad = int((x1 - x0) * 1.15)
    steps = 30
    for i in range(steps, 0, -1):
        tt = i / float(steps)
        rr = int(rad * tt)
        d.ellipse([cx - rr, cy - rr, cx + rr, cy + rr],
                  fill=colour + (int(74 * (1.0 - tt) ** 1.5),))
    img.alpha_composite(layer.filter(ImageFilter.GaussianBlur(int(34 * scale))))


def card(img, rect, scale):
    """The drop-zone: a light panel, a bright top edge, a soft shadow.

    It is light on purpose. Finder paints the filename under the icon in the
    system label colour, near-black in light mode, and create-dmg has no knob
    for that. The names have to be readable, so the panel carries them and the
    glass look comes from the edges.
    """
    x0, y0, x1, y1 = [int(v * scale) for v in rect]
    r = int(CARD_R * scale)
    # The shadow, offset down and blurred.
    sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ds = ImageDraw.Draw(sh)
    ds.rounded_rectangle([x0 + 6 * scale, y0 + 14 * scale, x1 + 6 * scale, y1 + 16 * scale],
                         radius=r, fill=(0, 0, 0, 120))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(int(16 * scale))))
    # The panel: a vertical gradient from near-white to a cool pale, clipped to
    # the rounded rect.
    mask = Image.new("L", img.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([x0, y0, x1, y1], radius=r, fill=255)
    grad = Image.new("RGBA", img.size, (0, 0, 0, 0))
    dg = ImageDraw.Draw(grad)
    top, bot = (252, 253, 255), (222, 231, 244)
    for y in range(y0, y1):
        t = (y - y0) / float(max(1, y1 - y0))
        c = tuple(int(top[i] + (bot[i] - top[i]) * t) for i in range(3))
        dg.line([(x0, y), (x1, y)], fill=c + (240,))
    panel = Image.new("RGBA", img.size, (0, 0, 0, 0))
    panel.paste(grad, (0, 0), mask)
    img.alpha_composite(panel)
    d = ImageDraw.Draw(img)
    # The top edge catches the light; the border is a hairline of white.
    d.line([x0 + r, y0, x1 - r, y0], fill=(255, 255, 255, 215), width=max(1, int(scale)))
    d.arc([x0, y0, x1, y0 + 2 * r], 180, 360, fill=(255, 255, 255, 200), width=max(1, int(scale)))
    d.rounded_rectangle([x0, y0, x1, y1], radius=r, outline=(255, 255, 255, 95),
                        width=max(1, int(scale)))
    # The dashed inner rule marks it as a target.
    inset = int(9 * scale)
    dash, gap = int(9 * scale), int(7 * scale)
    x0i, y0i, x1i, y1i = x0 + inset, y0 + inset, x1 - inset, y1 - inset
    for (ax, ay, bx, by) in [(x0i, y0i, x1i, y0i), (x1i, y0i, x1i, y1i),
                             (x1i, y1i, x0i, y1i), (x0i, y1i, x0i, y0i)]:
        L = int(math.hypot(bx - ax, by - ay))
        for t in range(0, L, dash + gap):
            s = t / float(L)
            f = min(t + dash, L) / float(L)
            d.line([(ax + (bx - ax) * s, ay + (by - ay) * s),
                    (ax + (bx - ax) * f, ay + (by - ay) * f)],
                   fill=(0x5A, 0x63, 0x70, 120), width=max(1, int(scale)))


def arrow(img, scale):
    """A gradient stroke from purple to orange along a lifted arc."""
    x0 = (APP_ICON[0] + ICON + 14) * scale
    x1 = (APPS_ICON[0] - 28) * scale
    y = (APP_ICON[1] + ICON // 2 + 14) * scale
    lift = 46 * scale
    n = 220
    pts = []
    for i in range(n + 1):
        t = i / float(n)
        pts.append((x0 + (x1 - x0) * t, y - math.sin(math.pi * t) * lift, t))
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    width = int(5.5 * scale)
    for i in range(len(pts) - 1):
        (ax, ay, _), (bx, by, bt) = pts[i], pts[i + 1]
        col = tuple(int(PURPLE[k] + (ORANGE_UP[k] - PURPLE[k]) * bt) for k in range(3))
        d.line([(ax, ay), (bx, by)], fill=col + (255,), width=width)
    # The head. The two barbs sit at +/- the spread from the direction the stroke
    # came from. The first version used 2.30 rad — 132 degrees — which is not a
    # chevron at all: one barb went up-left and the other went straight down, and
    # the user saw the vertical stub and called it a bug. It was.
    hx, hy = x1, y
    ang = math.atan2(y - pts[-14][1], x1 - pts[-14][0])
    back = ang + math.pi
    spread, L = 0.58, 21.0
    for da in (spread, -spread):
        d.line([(hx, hy),
                (hx + math.cos(back + da) * L * scale, hy + math.sin(back + da) * L * scale)],
               fill=ORANGE_UP + (255,), width=width)
    img.alpha_composite(layer.filter(ImageFilter.GaussianBlur(int(7 * scale))))
    img.alpha_composite(layer)


def text(img, scale):
    d = ImageDraw.Draw(img)
    s = scale
    def f(n):
        return font(int(n * s), bold=True)
    title = "MacPad"
    tf = f(30)
    tb = d.textbbox((0, 0), title, font=tf)
    tw = tb[2] - tb[0]
    ph = d.textbbox((0, 0), "++", font=f(26))
    pw = ph[2] - ph[0]
    x = (img.size[0] - (tw + pw + 6 * s)) / 2
    y = 26 * s
    d.text((x, y), title, font=tf, fill=INK + (255,))
    d.text((x + tw + 6 * s, y + 3 * s), "++", font=f(26), fill=ORANGE_UP + (255,))
    lab = "DRAG  &  DROP"
    lf = f(13)
    lb = d.textbbox((0, 0), lab, font=lf)
    d.text(((img.size[0] - (lb[2] - lb[0])) / 2, (APP_ICON[1] + ICON // 2 + 62) * s),
           lab, font=lf, fill=(0xC8, 0xD2, 0xE4, 235))


def build(scale, name):
    img = base(scale).convert("RGBA")
    img.alpha_composite(aurora(scale))
    img.alpha_composite(streaks(scale))
    # The vignette keeps the centre calm so the icons and the words read.
    vig = Image.new("L", img.size, 0)
    m = int(26 * scale)
    ImageDraw.Draw(vig).rectangle([0, 0, img.size[0], img.size[1]], fill=24)
    ImageDraw.Draw(vig).rounded_rectangle(
        [m, m, img.size[0] - m, img.size[1] - m], radius=int(30 * scale), fill=0)
    vig = vig.filter(ImageFilter.GaussianBlur(int(70 * scale)))
    img.paste(Image.new("RGBA", img.size, (0x0B, 0x0F, 0x18, 255)), (0, 0), vig)
    sweep(img, scale)
    for site, glow in ((APP_ICON, PURPLE), (APPS_ICON, BLUE)):
        card_glow(img, card_rect(site), scale, glow)
        card(img, card_rect(site), scale)
    arrow(img, scale)
    text(img, scale)
    rgb = grain(img.convert("RGB"), scale)
    rgb.save(os.path.join(OUT, name))
    return rgb.size, os.path.getsize(os.path.join(OUT, name))


def main():
    os.makedirs(OUT, exist_ok=True)
    for scale, name in ((1, "dmg-background.png"), (2, "dmg-background@2x.png")):
        size, n = build(scale, name)
        print("%-26s %4dx%-4d %8d B" % (name, size[0], size[1], n))
    print("create-dmg --icon sites (top-left, points): app %s  applications %s" % (APP_ICON, APPS_ICON))


if __name__ == "__main__":
    main()
