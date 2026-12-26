# SPDX-License-Identifier: GPL-3.0-or-later
# Usage: python3 generate.py mouse-placeholder.png  (needs Pillow)
# Generates TuxRazer's original placeholder "product photo" for the mock
# backend: a generic mouse silhouette, not modeled on any vendor product.
import sys
from PIL import Image, ImageDraw, ImageFilter
S = 4  # supersample
W = H = 600
img = Image.new("RGBA", (W*S, H*S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
def p(x, y): return (x*S, y*S)
def body(dx=0, dy=0, shrink=0):
    pts = []
    import math
    # superellipse-ish outline, narrower at the top
    for i in range(360):
        t = math.radians(i)
        c, s = math.cos(t), math.sin(t)
        y = 310 + 210*s
        wtop = 108 + 5*s
        x = 300 + (wtop - shrink)*(abs(c)**0.8)*(1 if c >= 0 else -1)
        y = 310 + (210 - shrink)*(abs(s)**0.9)*(1 if s >= 0 else -1)
        pts.append(p(x+dx, y+dy))
    return pts
# soft shadow
sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
ImageDraw.Draw(sh).polygon(body(0, 14), fill=(0, 0, 0, 150))
sh = sh.filter(ImageFilter.GaussianBlur(14*S))
img = Image.alpha_composite(img, sh)
d = ImageDraw.Draw(img)
d.polygon(body(), fill=(46, 52, 56, 255))
d.polygon(body(0, -6, 10), fill=(58, 65, 70, 255))
line = (28, 32, 35, 255)
# button split and palm line
d.line([p(300, 100), p(300, 135)], fill=line, width=3*S)
d.line([p(300, 222), p(300, 262)], fill=line, width=3*S)
d.line([p(198, 270), p(300, 290), p(402, 270)], fill=line, width=3*S, joint="curve")
# wheel
d.rounded_rectangle([p(286, 138), p(314, 214)], radius=14*S, fill=(24, 27, 29, 255))
for y in range(150, 206, 8):
    d.line([p(292, y), p(308, y)], fill=(70, 78, 84, 255), width=2*S)
# DPI button
d.rounded_rectangle([p(292, 236), p(308, 266)], radius=5*S, fill=(30, 34, 37, 255), outline=(80, 88, 94, 255), width=2*S)
# side buttons
d.rounded_rectangle([p(186, 236), p(200, 300)], radius=7*S, fill=(36, 41, 44, 255), outline=line, width=2*S)
d.rounded_rectangle([p(186, 304), p(200, 360)], radius=7*S, fill=(36, 41, 44, 255), outline=line, width=2*S)
# a simple ring as the "logo" LED
d.ellipse([p(284, 410), p(316, 442)], outline=(68, 214, 44, 255), width=3*S)
img = img.resize((W, H), Image.LANCZOS)
img = img.quantize(colors=64, method=Image.FASTOCTREE)
img.save(sys.argv[1], optimize=True)
