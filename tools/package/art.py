# Copyright (C) 2026 ItsAlphaNeon
# SPDX-License-Identifier: GPL-3.0-or-later
# This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

"""Draws the installers' art in Pith, Lemon Studio's look (docs/installers.md), for Lemon Studio and its nightly:

    python tools/package/art.py        (from the repository root; needs Pillow)

Writes, for each of `stable` and `nightly`:

  tools/package/windows/art/<channel>/setup.png     the setup .exe's window: its background, then its buttons' faces
                                                     (theme.xml takes them from here by position)
  tools/package/windows/art/<channel>/brand*.png     the mark and name at the top of the window, at 1x, 1.5x and 2x
  tools/package/windows/art/<channel>/msi.bmp        the .msi's dialogs' background (Windows Installer draws the rest)
  tools/package/macos/art/<channel>/background.png   the .dmg's window, at 1x and 2x (background@2x.png)

The art is committed, so a build needs none of this. Colours and fonts are the product's own (crates/os-ui/fonts, and
the Pith values in crates/os-ui/src/kit/lemon.rs); sizes match theme.xml, Package.wxs and dmg.sh, which say so where
they depend on them.
"""

import os

from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
FONTS = os.path.join(ROOT, "crates", "os-ui", "fonts")
LOGO = os.path.join(ROOT, "crates", "os-app", "assets", "logo")
OUT = os.path.join(ROOT, "tools", "package")

# Pith
BG = "#2b2b2b"
PANEL = "#333333"
PANEL_LINE = "#232323"
WELL = "#1f1f1f"
WELL_LINE = "#181818"
FACE = "#464646"
FACE_HOVER = "#505050"
FACE_DOWN = "#3b3b3b"
FACE_LINE = "#232323"
STRIP = "#252525"
STRIP_LINE = "#1c1c1c"
TEXT = "#ececec"
DIM = "#a3a3a3"
FAINT = "#8a8a8a"
WORDMARK = "#8f8f8f"
LEMON = "#ffe066"
LEMON_HI = "#fff1b8"
LEMON_DEEP = "#c9a92c"
LEMON_INK = "#473900"
RED = "#ff6159"
NIGHT = "#2b3a8a"


def font(name, size):
    path = {
        "brand": os.path.join(FONTS, "Cuprum", "Cuprum.ttf"),
        "ui": os.path.join(FONTS, "Barlow", "BarlowSemiCondensed-Regular.ttf"),
        "ui-bold": os.path.join(FONTS, "Barlow", "BarlowSemiCondensed-SemiBold.ttf"),
        "cond": os.path.join(FONTS, "Barlow", "BarlowCondensed-Medium.ttf"),
    }[name]
    return ImageFont.truetype(path, size)


def hexrgb(c):
    c = c.lstrip("#")
    return tuple(int(c[i : i + 2], 16) for i in (0, 2, 4))


def mix(a, b, t):
    a, b = hexrgb(a), hexrgb(b)
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def mark(channel, size):
    """The app's icon (the owner's bitmap), at `size` pixels square."""
    name = "icon-lemon-nightly.png" if channel == "nightly" else "icon-lemon.png"
    return Image.open(os.path.join(LOGO, name)).convert("RGBA").resize((size, size), Image.LANCZOS)


class Canvas:
    """Drawing at `s` times the art's size: everything is given in 1x units."""

    def __init__(self, w, h, s=1, bg=BG):
        self.s = s
        self.im = Image.new("RGBA", (round(w * s), round(h * s)), bg)
        self.d = ImageDraw.Draw(self.im)

    def px(self, v):
        return round(v * self.s)

    def box(self, x, y, w, h):
        return [self.px(x), self.px(y), self.px(x + w) - 1, self.px(y + h) - 1]

    def rect(self, x, y, w, h, fill, line=None, r=0):
        self.d.rounded_rectangle(self.box(x, y, w, h), radius=self.px(r), fill=fill, outline=line, width=max(1, self.px(1)) if line else 0)

    def lit(self, x, y, w, h, top, bottom, line, r):
        """The lit face: Pith's one gradient, top light to lemon."""
        face = Image.new("RGBA", (self.px(w), self.px(h)))
        fd = ImageDraw.Draw(face)
        for i in range(face.height):
            fd.line([(0, i), (face.width, i)], fill=mix(top, bottom, i / max(1, face.height - 1)))
        mask = Image.new("L", face.size, 0)
        ImageDraw.Draw(mask).rounded_rectangle([0, 0, face.width - 1, face.height - 1], radius=self.px(r), fill=255)
        self.im.paste(face, (self.px(x), self.px(y)), mask)
        self.d.rounded_rectangle(self.box(x, y, w, h), radius=self.px(r), outline=line, width=max(1, self.px(1)))

    def text(self, x, y, s, f, size, fill, anchor="la"):
        self.d.text((self.px(x), self.px(y)), s, font=font(f, self.px(size)), fill=fill, anchor=anchor)

    def width(self, s, f, size):
        return self.d.textlength(s, font=font(f, self.px(size))) / self.s

    def paste(self, img, x, y):
        self.im.alpha_composite(img, (self.px(x), self.px(y)))

    def brand(self, channel, x, y, size):
        """The mark and the name beside it: "Lemon Studio", and "Nightly" in lemon for the nightly."""
        self.paste(mark(channel, self.px(size)), x, y)
        tx = x + size + size * 0.33
        name_size = size * 0.72
        base = y + size * 0.5
        self.text(tx, base, "Lemon Studio", "brand", name_size, TEXT, "lm")
        if channel == "nightly":
            self.text(tx + self.width("Lemon Studio ", "brand", name_size), base, "Nightly", "brand", name_size, LEMON, "lm")


# --------------------------------------------------------------------------------------------- setup .exe (Burn)

# theme.xml's window and controls, in its (1x) pixels.
WIN_W, WIN_H = 600, 380
CARD = (16, 64, 568, 248)  # x, y, w, h
BTN_W, BTN_H = 112, 32
TITLE_W, TITLE_H = 36, 28
BRAND = (20, 16, 32)  # x, y, size of the mark
# Below the background in setup.png: the buttons' faces, a row each (normal, hover, pressed), at these x.
SHEET_Y = WIN_H
LIT_X, GREY_X, CLOSE_X = 0, BTN_W, 2 * BTN_W
# Then the progress bar's row: its 4 pixels at the left (the setup program reads the bar's whole width from the sheet,
# so the row is the sheet's width and the bar in theme.xml is narrower).
BAR_Y, BAR_H = WIN_H + 3 * BTN_H, 8
SHEET_H = BAR_Y + BAR_H


def setup_sheet(channel):
    # A pixel to spare on the right and at the bottom: the setup program wants every image to end inside the sheet.
    c = Canvas(WIN_W + 1, SHEET_H + 1)
    # The window: flat ground, a line under the title area, the outlined card the page sits in.
    c.rect(0, 0, WIN_W, WIN_H, BG, STRIP_LINE)
    x, y, w, h = CARD
    c.rect(x, y, w, h, PANEL, PANEL_LINE, 10)
    if channel == "nightly":
        # The nightly's own touch: a thin night-blue rule along the card's top.
        c.rect(x + 10, y, w - 20, 2, NIGHT)
    # Buttons: normal, hover, pressed, one row each.
    for row, (lit_top, lit_bottom, grey, close) in enumerate(
        [
            (LEMON_HI, LEMON, FACE, BG),
            ("#fff8dc", "#fff0a8", FACE_HOVER, RED),
            (LEMON, LEMON_DEEP, FACE_DOWN, "#d94f48"),
        ]
    ):
        y = SHEET_Y + row * BTN_H
        c.rect(LIT_X, y, BTN_W, BTN_H, BG)
        c.lit(LIT_X, y, BTN_W, BTN_H, lit_top, lit_bottom, LEMON_DEEP, 6)
        c.rect(GREY_X, y, BTN_W, BTN_H, BG)
        c.rect(GREY_X, y, BTN_W, BTN_H, grey, FACE_LINE, 6)
        # The window's close button (it has no title bar of its own): a cross, on red when pointed at.
        c.rect(CLOSE_X, y, TITLE_W, TITLE_H, close)
        ink = TEXT if row else DIM
        cx, cy = CLOSE_X + TITLE_W / 2, y + TITLE_H / 2
        c.d.line([c.px(cx - 5), c.px(cy - 5), c.px(cx + 5), c.px(cy + 5)], fill=ink, width=1)
        c.d.line([c.px(cx - 5), c.px(cy + 5), c.px(cx + 5), c.px(cy - 5)], fill=ink, width=1)
    # The progress bar: 4 pixels wide (theme.xml): edge, done, to do, edge.
    for i, col in enumerate([WELL_LINE, LEMON, WELL, WELL_LINE]):
        c.rect(i, BAR_Y, 1, BAR_H, col)
    return c.im


def setup_brand(channel, scale):
    """The mark and name, on the window's ground, for theme.xml's brand ImageControl (BRAND_W x BRAND_H)."""
    c = Canvas(BRAND_W, BRAND_H, scale)
    c.brand(channel, 0, 0, BRAND[2])
    return c.im


BRAND_W, BRAND_H = 300, 32


# --------------------------------------------------------------------------------------------- .msi dialogs

# Package.wxs's dialogs are 370 x 270 dialog units; the bitmap is drawn at 4/3 pixels a unit (Segoe UI 9).
MSI_W, MSI_H = 493, 360
MSI_U = MSI_W / 370


def msi_background(channel):
    c = Canvas(MSI_W, MSI_H)
    u = MSI_U
    c.brand(channel, 14 * u, 12 * u, 22 * u)
    # The page's card, and the strip the buttons sit on (Windows draws the buttons).
    c.rect(10 * u, 44 * u, 350 * u, 186 * u, PANEL, PANEL_LINE, 8)
    if channel == "nightly":
        c.rect(18 * u, 44 * u, 334 * u, 2, NIGHT)
    c.rect(0, 238 * u, MSI_W, MSI_H - 238 * u, STRIP)
    c.rect(0, 238 * u, MSI_W, 1, STRIP_LINE)
    return c.im.convert("RGB")


# --------------------------------------------------------------------------------------------- .dmg window

# dmg.sh's window and icon places, in Finder's points.
DMG_W, DMG_H = 660, 440
DMG_ICON_Y = 190
DMG_APP_X, DMG_APPS_X = 170, 490


def dmg_background(channel, scale):
    c = Canvas(DMG_W, DMG_H, scale)
    c.brand(channel, 28, 24, 30)
    # The drag: two wells the icons sit on, a lemon arrow between them.
    for x in (DMG_APP_X, DMG_APPS_X):
        c.rect(x - 74, DMG_ICON_Y - 74, 148, 168, WELL, WELL_LINE, 10)
    ay = DMG_ICON_Y
    c.d.line([c.px(DMG_APP_X + 92), c.px(ay), c.px(DMG_APPS_X - 100), c.px(ay)], fill=LEMON, width=c.px(4))
    tip = DMG_APPS_X - 90
    c.d.polygon([(c.px(tip), c.px(ay)), (c.px(tip - 16), c.px(ay - 11)), (c.px(tip - 16), c.px(ay + 11))], fill=LEMON)
    c.text(DMG_W / 2, ay - 26, "Drag to Applications", "ui-bold", 15, TEXT, "ms")
    # Opening it the first time: the steps past Gatekeeper.
    app = "Lemon Studio Nightly" if channel == "nightly" else "Lemon Studio"
    x, y, w, h = 28, 300, DMG_W - 56, 116
    c.rect(x, y, w, h, PANEL, PANEL_LINE, 10)
    c.text(x + 18, y + 14, "Opening it the first time", "cond", 19, TEXT)
    steps = [
        f"1. Open {app} from Applications. macOS says it can't check it: choose Done.",
        "2. Open System Settings, then Privacy & Security, and choose Open Anyway.",
        "3. Updates install themselves after that, without asking again.",
    ]
    for i, s in enumerate(steps):
        c.text(x + 18, y + 46 + i * 21, s, "ui", 14.5, DIM)
    return c.im.convert("RGB")


def save(im, *parts):
    path = os.path.join(OUT, *parts)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    im.save(path)
    print(os.path.relpath(path, ROOT).replace(os.sep, "/"), im.size)


def main():
    for channel in ("stable", "nightly"):
        save(setup_sheet(channel), "windows", "art", channel, "setup.png")
        for scale, suffix in ((1, ""), (1.5, "@1.5x"), (2, "@2x")):
            save(setup_brand(channel, scale), "windows", "art", channel, f"brand{suffix}.png")
        save(msi_background(channel), "windows", "art", channel, "msi.bmp")
        save(dmg_background(channel, 1), "macos", "art", channel, "background.png")
        save(dmg_background(channel, 2), "macos", "art", channel, "background@2x.png")


if __name__ == "__main__":
    main()
