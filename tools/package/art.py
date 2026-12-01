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

The nightly's is set apart from Lemon Studio's at a glance: its windows are the night sky of its icon
(crates/os-app/assets/logo/logo-colored-lemon-nightly.svg), with its moon and stars, and the card the page sits in is
night blue. Pith's lemon stays for what is on.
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

# The nightly's night sky: its icon's gradient (top to bottom here), moon, craters and stars.
SKY = [(0.0, "#0c0f2e"), (0.55, "#151b4b"), (1.0, "#262f78")]
SKY_CARD = "#181e4e"  # theme.xml's check boxes and links are drawn on it: build.sh gives them this colour
SKY_LINE = "#2f3a8a"
SKY_WELL = "#0b0e29"
SKY_WELL_LINE = "#070920"
SKY_FACE, SKY_FACE_HOVER, SKY_FACE_DOWN = "#28306c", "#333c86", "#20275a"
SKY_STRIP = "#0a0d26"
# Text on it: Pith's greys are dull on night blue, so the nightly's quieter text is a light blue-grey instead (build.sh
# and UI.wxs give the installers' text these too).
SKY_DIM = "#c3c8ea"
SKY_FAINT = "#9da3cf"
MOON = "#f6f2df"
CRATER = "#d9d4ba"
STAR = "#fff4c2"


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

    def sky(self, x, y, w, h):
        """The nightly's ground: the night sky, dark at the top. Only up and down, so a strip of it looks the same
        anywhere along a row (the setup window's buttons take their corners from it)."""
        top, bottom = self.px(y), self.px(y + h)
        for i in range(top, bottom):
            t = (i - top) / max(1, bottom - top - 1)
            for (t0, c0), (t1, c1) in zip(SKY, SKY[1:]):
                if t <= t1:
                    col = mix(c0, c1, (t - t0) / (t1 - t0))
                    break
            self.d.line([(self.px(x), i), (self.px(x + w) - 1, i)], fill=col)

    def smooth(self, x, y, w, h, paint):
        """Draws `paint(d, at, k)` with smooth edges: at four times the size, on a layer over x, y, w, h, then scaled
        down onto the art. `at(a, b)` is where the 1x point a, b is on the layer, and `k` the layer's pixels a 1x unit."""
        X, Y = self.px(x), self.px(y)
        W, H = max(1, self.px(x + w) - X), max(1, self.px(y + h) - Y)
        k = 4 * self.s
        layer = Image.new("RGBA", (W * 4, H * 4), (0, 0, 0, 0))
        paint(ImageDraw.Draw(layer), lambda a, b: ((a * self.s - X) * 4, (b * self.s - Y) * 4), k)
        small = layer.convert("RGBa").resize((W, H), Image.LANCZOS).convert("RGBA")
        self.im.alpha_composite(small, (X, Y))

    def star(self, x, y, r, fill=STAR):
        """One of the icon's four-pointed stars, `r` from its middle to a point."""
        k = r * 0.3
        pts = [(x, y - r), (x + k, y - k), (x + r, y), (x + k, y + k), (x, y + r), (x - k, y + k), (x - r, y), (x - k, y - k)]
        self.smooth(x - r - 1, y - r - 1, 2 * r + 2, 2 * r + 2, lambda d, at, _: d.polygon([at(a, b) for a, b in pts], fill=fill))

    def stars(self, at):
        for x, y, r in at:
            self.star(x, y, r)

    def moon(self, x, y, r):
        """The icon's moon, with its craters and a faint glow, centred on x, y."""
        def paint(d, at, _):
            def disc(cx, cy, e, fill):
                d.ellipse([at(cx - e, cy - e), at(cx + e, cy + e)], fill=fill)

            # The glow, faint rings drawn one inside another, then the disc over them.
            for i, a in enumerate((10, 16, 24)):
                disc(x, y, r * (1.9 - i * 0.3), hexrgb(MOON) + (a,))
            disc(x, y, r, MOON)
            for dx, dy, cr in ((0.26, -0.42, 0.2), (0.5, 0.3, 0.13), (-0.34, -0.06, 0.1), (-0.12, 0.48, 0.14)):
                disc(x + dx * r, y + dy * r, cr * r, CRATER)

        e = r * 1.9 + 1
        self.smooth(x - e, y - e, 2 * e, 2 * e, paint)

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
    night = channel == "nightly"
    c = Canvas(WIN_W + 1, SHEET_H + 1)
    # The window: its ground, a line round it, the outlined card the page sits in. The nightly's: the night sky, its
    # moon beside the close button and stars round the edges, clear of the name and the buttons, and a night-blue card.
    x, y, w, h = CARD
    if night:
        c.sky(0, 0, WIN_W, WIN_H)
        c.d.rectangle(c.box(0, 0, WIN_W, WIN_H), outline=SKY_WELL_LINE)
        c.moon(522, 32, 15)
        c.stars([(352, 22, 3), (384, 44, 2), (418, 16, 4.5), (446, 40, 2.5), (474, 20, 3), (552, 50, 2.5),
                 (36, 340, 4), (74, 362, 2.5), (110, 330, 2), (150, 350, 3.5), (196, 366, 2)])
        c.rect(x, y, w, h, SKY_CARD, SKY_LINE, 10)
    else:
        c.rect(0, 0, WIN_W, WIN_H, BG, STRIP_LINE)
        c.rect(x, y, w, h, PANEL, PANEL_LINE, 10)
    # What is behind the buttons' rounded corners and the close button: the window's own ground where they sit (the
    # Install button's place, and the close button's), which in the nightly's sky changes from row to row.
    behind_btn = c.im.crop(c.box(WIN_W - 136 - BTN_W, WIN_H - 16 - BTN_H, BTN_W, BTN_H))
    behind_close = c.im.crop(c.box(WIN_W - TITLE_W, 0, TITLE_W, TITLE_H))
    face, face_hover, face_down = (SKY_FACE, SKY_FACE_HOVER, SKY_FACE_DOWN) if night else (FACE, FACE_HOVER, FACE_DOWN)
    # Buttons: normal, hover, pressed, one row each.
    for row, (lit_top, lit_bottom, grey, close) in enumerate(
        [
            (LEMON_HI, LEMON, face, None),
            ("#fff8dc", "#fff0a8", face_hover, RED),
            (LEMON, LEMON_DEEP, face_down, "#d94f48"),
        ]
    ):
        y = SHEET_Y + row * BTN_H
        c.im.paste(behind_btn, (c.px(LIT_X), c.px(y)))
        c.lit(LIT_X, y, BTN_W, BTN_H, lit_top, lit_bottom, LEMON_DEEP, 6)
        c.im.paste(behind_btn, (c.px(GREY_X), c.px(y)))
        c.rect(GREY_X, y, BTN_W, BTN_H, grey, SKY_WELL_LINE if night else FACE_LINE, 6)
        # The window's close button (it has no title bar of its own): a cross, on red when pointed at.
        c.im.paste(behind_close, (c.px(CLOSE_X), c.px(y)))
        if close:
            c.rect(CLOSE_X, y, TITLE_W, TITLE_H, close)
        ink = TEXT if row else DIM
        cx, cy = CLOSE_X + TITLE_W / 2, y + TITLE_H / 2
        c.d.line([c.px(cx - 5), c.px(cy - 5), c.px(cx + 5), c.px(cy + 5)], fill=ink, width=1)
        c.d.line([c.px(cx - 5), c.px(cy + 5), c.px(cx + 5), c.px(cy - 5)], fill=ink, width=1)
    # The progress bar: 4 pixels wide (theme.xml): edge, done, to do, edge.
    for i, col in enumerate([WELL_LINE, LEMON, SKY_WELL if night else WELL, WELL_LINE]):
        c.rect(i, BAR_Y, 1, BAR_H, col)
    return c.im


def setup_brand(channel, scale):
    """The mark and name, on the window's ground, for theme.xml's brand ImageControl (BRAND_W x BRAND_H)."""
    c = Canvas(BRAND_W, BRAND_H, scale)
    if channel == "nightly":
        # The stretch of sky it covers, so it sits in the sky without a seam.
        c.sky(-BRAND[0], -BRAND[1], WIN_W, WIN_H)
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
    # The page's card, and the strip the buttons sit on (Windows draws the buttons). The nightly's: the night sky, its
    # moon and stars, clear of the name, the title and the buttons, and a night-blue card.
    if channel == "nightly":
        c.sky(0, 0, MSI_W, MSI_H)
        c.moon(MSI_W - 34, 29, 13)
        c.stars([(300, 18, 2.5), (330, 40, 3.5), (362, 14, 2), (392, 34, 4), (420, 50, 2)])
        c.rect(10 * u, 44 * u, 350 * u, 186 * u, SKY_CARD, SKY_LINE, 8)
        c.rect(0, 238 * u, MSI_W, MSI_H - 238 * u, SKY_STRIP)
        c.rect(0, 238 * u, MSI_W, 1, SKY_LINE)
        c.stars([(30, 336, 3.5), (64, 352, 2), (98, 330, 2.5), (140, 348, 3), (180, 334, 2)])
    else:
        c.rect(10 * u, 44 * u, 350 * u, 186 * u, PANEL, PANEL_LINE, 8)
        c.rect(0, 238 * u, MSI_W, MSI_H - 238 * u, STRIP)
        c.rect(0, 238 * u, MSI_W, 1, STRIP_LINE)
    c.brand(channel, 14 * u, 12 * u, 22 * u)
    return c.im.convert("RGB")


# --------------------------------------------------------------------------------------------- .dmg window

# dmg.sh's window and icon places, in Finder's points.
DMG_W, DMG_H = 660, 440
DMG_ICON_Y = 190
DMG_APP_X, DMG_APPS_X = 170, 490


def dmg_background(channel, scale):
    night = channel == "nightly"
    c = Canvas(DMG_W, DMG_H, scale)
    if night:
        # The night sky, its moon and stars, clear of the icons, their names and the note (dmg.sh puts it at 596, 54).
        c.sky(0, 0, DMG_W, DMG_H)
        c.moon(486, 44, 18)
        c.stars([(370, 30, 3), (404, 62, 4.5), (440, 22, 2.5), (530, 76, 2.5), (330, 92, 2), (36, 96, 3),
                 (90, 82, 2), (628, 150, 3.5), (612, 262, 2.5), (40, 250, 2.5), (22, 180, 4)])
    c.brand(channel, 28, 24, 30)
    well, well_line = (SKY_WELL, SKY_LINE) if night else (WELL, WELL_LINE)
    # The drag: two wells the icons sit on, a lemon arrow between them.
    for x in (DMG_APP_X, DMG_APPS_X):
        c.rect(x - 74, DMG_ICON_Y - 74, 148, 168, well, well_line, 10)
    ay = DMG_ICON_Y
    c.d.line([c.px(DMG_APP_X + 92), c.px(ay), c.px(DMG_APPS_X - 100), c.px(ay)], fill=LEMON, width=c.px(4))
    tip = DMG_APPS_X - 90
    c.d.polygon([(c.px(tip), c.px(ay)), (c.px(tip - 16), c.px(ay - 11)), (c.px(tip - 16), c.px(ay + 11))], fill=LEMON)
    c.text(DMG_W / 2, ay - 26, "Drag to Applications", "ui-bold", 15, TEXT, "ms")
    # Opening it the first time: the steps past Gatekeeper.
    app = "Lemon Studio Nightly" if channel == "nightly" else "Lemon Studio"
    x, y, w, h = 28, 300, DMG_W - 56, 116
    c.rect(x, y, w, h, SKY_CARD if night else PANEL, SKY_LINE if night else PANEL_LINE, 10)
    c.text(x + 18, y + 14, "Opening it the first time", "cond", 19, TEXT)
    steps = [
        f"1. Open {app} from Applications. macOS says it can't check it: choose Done.",
        "2. Open System Settings, then Privacy & Security, and choose Open Anyway.",
        "3. Updates install themselves after that, without asking again.",
    ]
    for i, s in enumerate(steps):
        c.text(x + 18, y + 46 + i * 21, s, "ui", 14.5, SKY_DIM if night else DIM)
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
