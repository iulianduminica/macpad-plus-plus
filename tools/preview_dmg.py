#!/usr/bin/env python
"""Preview the dmg background as Finder will show it.

The user's complaint is about the labels: Finder paints the filename under each
icon in the system label colour, and on a dark volume in light mode that is
near-black on near-black. The background is the only thing under that text, so
the only way to check the fix is to draw the text the way Finder does, at the
position Finder puts it, and look.

The geometry is create-dmg's: `--icon NAME x y` is the icon's top-left, the icon
is drawn at --icon-size, and the label is centred under it.
"""
import os

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
BG = os.path.join(HERE, "..", "installer", "dmg-background.png")
MASTER = os.path.join(HERE, "..", "assets", "macpad-master.png")
OUT = os.path.join(HERE, "artwork", "dmg-preview.png")

ICON = 128
APP_ICON = (60, 118)
APPS_ICON = (470, 118)
# The label Finder draws: centred under the icon, 12 pt, near-black in light mode.
LABEL_COLOUR = (18, 18, 20)


def font(size, bold=False):
    for n in (("segoeui-bold.ttf", "arialbd.ttf") if bold else ("segoeui.ttf", "arial.ttf")):
        p = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", n)
        if os.path.exists(p):
            return ImageFont.truetype(p, size)
    return ImageFont.load_default()


def app_icon(size):
    """The brand mark, cropped above the baked-in wordmark the way the
    installer's logo is, so the preview shows the tile Finder will draw."""
    im = Image.open(MASTER).convert("RGBA").crop((36, 36, 990, 782))
    return im.resize((size, size), Image.LANCZOS)


def folder_icon(size):
    """A stand-in for the macOS Applications folder: the blue folder tile."""
    s = size * 4
    im = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    body = (0x5B, 0xA9, 0xE8)
    tab = (0x3E, 0x8F, 0xD4)
    d.rounded_rectangle([s * 0.06, s * 0.22, s * 0.46, s * 0.34], radius=s * 0.05, fill=tab + (255,))
    d.rounded_rectangle([s * 0.06, s * 0.28, s * 0.94, s * 0.86], radius=s * 0.07, fill=body + (255,))
    d.rounded_rectangle([s * 0.06, s * 0.36, s * 0.94, s * 0.86], radius=s * 0.07,
                        fill=(0x6F, 0xBB, 0xF2, 255))
    # The A glyph the Applications folder carries.
    d.text((s * 0.42, s * 0.42), "A", font=font(int(s * 0.34), bold=True), fill=(0x1E, 0x63, 0x9C, 255))
    return im.resize((size, size), Image.LANCZOS)


def main():
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    img = Image.open(BG).convert("RGBA")
    d = ImageDraw.Draw(img)
    lf = font(12)

    for site, icon, label in (
        (APP_ICON, app_icon(ICON), "MacPad.app"),
        (APPS_ICON, folder_icon(ICON), "Applications"),
    ):
        x, y = site
        img.alpha_composite(icon, (x, y))
        b = d.textbbox((0, 0), label, font=lf)
        tw = b[2] - b[0]
        cx = x + ICON // 2
        ly = y + ICON + 6
        # Finder draws the label centred, in the system label colour.
        d.text((cx - tw / 2, ly), label, font=lf, fill=LABEL_COLOUR + (255,))

    img.save(OUT)
    print("preview: %s  %d B" % (OUT, os.path.getsize(OUT)))
    # The contrast that was the complaint: the label's darkest pixel against the
    # card it sits on.
    px = img.load()
    _, ly = APPS_ICON[0] + ICON // 2, APPS_ICON[1] + ICON + 12
    print("sample under the Applications label: %s" % (px[ly, APPS_ICON[0] + ICON // 2][:3],))


if __name__ == "__main__":
    main()
