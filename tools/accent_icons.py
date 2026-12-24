"""Draws the app logo and makes every icon file from it.

    python tools/accent_icons.py

Writes assets/logo.svg and assets/logo.png (in-app logo, README, Linux), assets/streamtube.ico
(the exe and installer) and, per accent colour, assets/accent/<rrggbb>.ico (Windows: window,
taskbar, tray, shortcuts) and assets/accent/<rrggbb>.png (Linux menu icon). The gradient
math matches `accent_stops` in src/ui/app_icon.rs, so the in-app logo looks the same.

The logo: a rounded screen with a play button that a stream (an S) runs through. Icons of
24 px and less leave the stream out: at that size it would only blur the button.
"""
import colorsys
import math
import os
from PIL import Image, ImageDraw

ACCENTS = [0xFF0033, 0xF0307E, 0xAB47BC, 0x3EA6FF, 0x00BFA5, 0x2BA640, 0xFFA000]
BRAND = 0xFF0033
ASSETS = os.path.join(os.path.dirname(__file__), "..", "assets")
S = 1024  # drawn large, scaled down for smooth edges

# all in a 64 x 64 box
CENTER, HALF, POWER = (32, 32), (30, 24), 4.6  # the screen, a superellipse
PLAY = [(24.8, 19.6), (45.0, 32.0), (24.8, 44.4)]
PLAY_ROUND = 5.2  # width of the outline that rounds the play button's corners
STREAM = [(12, 39.6), (29, 39.6), (33, 25.4), (54, 25.4)]  # one cubic curve
STREAM_WIDTH = 3.6
PLAY_SMALL = [(25.5, 21), (43, 32), (25.5, 43)]


def rgb(c):
    return ((c >> 16) & 255, (c >> 8) & 255, c & 255)


def shift(c, dh, lk):
    h, l, s = colorsys.rgb_to_hls(*(x / 255 for x in rgb(c)))
    r, g, b = colorsys.hls_to_rgb((h + dh / 360.0) % 1.0, max(0.0, min(1.0, l * lk)), s)
    return tuple(int(x * 255 + 0.5) for x in (r, g, b))


def stops(accent):
    return [shift(accent, 0, 1.18), rgb(accent), shift(accent, -4, 0.84)]


def screen_outline(n):
    """n points on the screen's edge, evenly spaced along it."""
    (cx, cy), (a, b) = CENTER, HALF

    def at(t):
        c, s = math.cos(t), math.sin(t)
        return (cx + a * math.copysign(abs(c) ** (2 / POWER), c), cy + b * math.copysign(abs(s) ** (2 / POWER), s))

    fine = [at(2 * math.pi * i / 8000) for i in range(8001)]
    length = [0.0]
    for p, q in zip(fine, fine[1:]):
        length.append(length[-1] + math.dist(p, q))
    out, k = [], 0
    for i in range(n):
        while length[k + 1] < length[-1] * i / n:
            k += 1
        out.append(fine[k])
    return out


def svg():
    pts = screen_outline(32)
    n = len(pts)
    d = "M%.2f %.2f" % pts[0]
    for i in range(n):
        p0, p1, p2, p3 = pts[i - 1], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]
        d += "C%.2f %.2f %.2f %.2f %.2f %.2f" % (
            p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6,
            p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6, p2[0], p2[1])
    a, b, c = ("#%02X%02X%02X" % s for s in stops(BRAND))
    play = "M%g %gL%g %gL%g %gZ" % tuple(v for p in PLAY for v in p)
    stream = "M%g %gC%g %g %g %g %g %g" % tuple(v for p in STREAM for v in p)
    top, bottom = CENTER[1] - HALF[1], CENTER[1] + HALF[1]
    # the stream is painted in the screen's own gradient, so it reads as a gap in the button
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="bg" gradientUnits="userSpaceOnUse" x1="0" y1="{top}" x2="0" y2="{bottom}">
      <stop offset="0" stop-color="{a}"/>
      <stop offset="0.5" stop-color="{b}"/>
      <stop offset="1" stop-color="{c}"/>
    </linearGradient>
  </defs>
  <path d="{d}Z" fill="url(#bg)"/>
  <path d="{play}" fill="#FFFFFF" stroke="#FFFFFF" stroke-width="{PLAY_ROUND}" stroke-linejoin="round"/>
  <path d="{stream}" fill="none" stroke="url(#bg)" stroke-width="{STREAM_WIDTH}"/>
</svg>
"""


def thick(draw, pts, width, fill):
    r = width / 2
    for (x1, y1), (x2, y2) in zip(pts, pts[1:]):
        draw.line([x1, y1, x2, y2], fill=fill, width=round(width))
    for x, y in pts:
        draw.ellipse([x - r, y - r, x + r, y + r], fill=fill)


def logo(accent, small=False):
    k = S / 64
    st = stops(accent)
    top, bottom = (CENTER[1] - HALF[1]) * k, (CENTER[1] + HALF[1]) * k
    base = Image.new("RGB", (S, S))
    bd = ImageDraw.Draw(base)
    for y in range(S):
        t = max(0.0, min(1.0, (y - top) / (bottom - top))) * 2
        a, b, t = (st[0], st[1], t) if t < 1 else (st[1], st[2], t - 1)
        bd.line([(0, y), (S, y)], fill=tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3)))
    play = Image.new("L", (S, S), 0)
    pd = ImageDraw.Draw(play)
    tri = [(x * k, y * k) for x, y in (PLAY_SMALL if small else PLAY)]
    pd.polygon(tri, fill=255)
    thick(pd, tri + [tri[0]], PLAY_ROUND * k, 255)
    if not small:
        p = STREAM
        curve = []
        for i in range(401):
            t = i / 400
            w = ((1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3)
            curve.append(tuple(k * sum(w[j] * p[j][c] for j in range(4)) for c in (0, 1)))
        thick(pd, curve, STREAM_WIDTH * k, 0)
    base.paste((255, 255, 255), (0, 0), play)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).polygon([(x * k, y * k) for x, y in screen_outline(720)], fill=255)
    base.putalpha(mask)
    return base


def save(accent, ico, png):
    big, small = logo(accent), logo(accent, small=True)
    fit = lambda px: (small if px <= 24 else big).resize((px, px), Image.LANCZOS)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    fit(256).save(ico, sizes=[(s, s) for s in sizes], append_images=[fit(s) for s in sizes[:-1]])
    fit(256).save(png)


def main():
    os.makedirs(os.path.join(ASSETS, "accent"), exist_ok=True)
    with open(os.path.join(ASSETS, "logo.svg"), "w", encoding="utf-8", newline="\n") as f:
        f.write(svg())
    save(BRAND, os.path.join(ASSETS, "streamtube.ico"), os.path.join(ASSETS, "logo.png"))
    for a in ACCENTS:
        name = os.path.join(ASSETS, "accent", f"{a:06x}")
        save(a, name + ".ico", name + ".png")
        print("wrote", f"{a:06x}")


if __name__ == "__main__":
    main()
