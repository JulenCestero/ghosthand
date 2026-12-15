# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10"]
# ///
"""Draws the Ghosthand icon and saves it as icon.png (256 px) and icon.ico (16-256 px).

Usage: uv run tools/make_icon.py assets
"""

import sys
from PIL import Image, ImageDraw, ImageFilter

S = 1024
out_dir = sys.argv[1]

def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))

# Background: rounded square with a diagonal indigo -> teal gradient
bg = Image.new("RGBA", (S, S))
c1, c2 = (67, 56, 202), (20, 184, 166)
px = bg.load()
assert px is not None
for y in range(S):
    for x in range(S):
        t = (x + y) / (2 * S)
        px[x, y] = lerp(c1, c2, t) + (255,)
mask = Image.new("L", (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([40, 40, S - 40, S - 40], radius=220, fill=255)
icon = Image.new("RGBA", (S, S), (0, 0, 0, 0))
icon.paste(bg, (0, 0), mask)


d = ImageDraw.Draw(icon)

tip = (575, 400)
arrow = [(0, 0), (0, 400), (95, 305), (165, 460), (235, 428), (165, 275), (295, 275)]


def place(off, scale=1.0):
    return [(tip[0] + x * scale + off[0], tip[1] + y * scale + off[1]) for x, y in arrow]


# Ghost echoes: fading copies of the cursor along the path it came from
ghosts = Image.new("RGBA", (S, S), (0, 0, 0, 0))
gd = ImageDraw.Draw(ghosts)
for off, scale, a in [((-370, -255), 0.74, 60), ((-195, -135), 0.87, 115)]:
    gd.polygon(place(off, scale), fill=(255, 255, 255, a))
icon = Image.alpha_composite(icon, ghosts.filter(ImageFilter.GaussianBlur(3)))
d = ImageDraw.Draw(icon)

# Click ripple at the tip
for r, a, w in [(120, 120, 16), (190, 60, 12)]:
    d.ellipse([tip[0] - r, tip[1] - r, tip[0] + r, tip[1] + r], outline=(255, 255, 255, a), width=w)

# Cursor: classic arrow with a shadow
shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
ImageDraw.Draw(shadow).polygon(place((18, 26)), fill=(10, 10, 40, 140))
shadow = shadow.filter(ImageFilter.GaussianBlur(18))
icon = Image.alpha_composite(icon, shadow)
d = ImageDraw.Draw(icon)
d.polygon(place((0, 0)), fill=(255, 255, 255, 255), outline=(30, 27, 75, 255), width=22)

# Final crop, in case the shadow or the ripple goes past the square
final = Image.new("RGBA", (S, S), (0, 0, 0, 0))
final.paste(icon, (0, 0), mask)

final.resize((256, 256), Image.Resampling.LANCZOS).save(f"{out_dir}/icon.png")
final.save(f"{out_dir}/icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok")
