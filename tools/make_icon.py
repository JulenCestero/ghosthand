# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10"]
# ///
"""Dibuja el icono de la app y lo guarda como icon.png (256 px) e icon.ico (16-256 px).

Uso: uv run tools/make_icon.py assets
"""

import sys
from PIL import Image, ImageDraw, ImageFilter

S = 1024
out_dir = sys.argv[1]

def lerp(a, b, t):
    return tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))

# Fondo: cuadrado redondeado con degradado diagonal índigo -> turquesa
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

# Estela: curva de Bézier punteada que acaba en la punta del cursor
tip = (560, 470)
p0, p1, p2, p3 = (170, 860), (150, 520), (430, 820), tip
pts = []
for i in range(0, 8):
    t = i / 8
    x = (1-t)**3*p0[0] + 3*(1-t)**2*t*p1[0] + 3*(1-t)*t*t*p2[0] + t**3*p3[0]
    y = (1-t)**3*p0[1] + 3*(1-t)**2*t*p1[1] + 3*(1-t)*t*t*p2[1] + t**3*p3[1]
    pts.append((x, y, t))
for x, y, t in pts[:-2]:
    r = 16 + 20 * t
    a = int(70 + 160 * t)
    d.ellipse([x - r, y - r, x + r, y + r], fill=(255, 255, 255, a))

# Onda de clic en la punta
for r, a, w in [(120, 120, 16), (190, 60, 12)]:
    d.ellipse([tip[0] - r, tip[1] - r, tip[0] + r, tip[1] + r], outline=(255, 255, 255, a), width=w)

# Cursor: flecha clásica con sombra
arrow = [(0, 0), (0, 400), (95, 305), (165, 460), (235, 428), (165, 275), (295, 275)]
def place(off, scale=1.0):
    return [(tip[0] + x * scale + off[0], tip[1] + y * scale + off[1]) for x, y in arrow]
shadow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
ImageDraw.Draw(shadow).polygon(place((18, 26)), fill=(10, 10, 40, 140))
shadow = shadow.filter(ImageFilter.GaussianBlur(18))
icon = Image.alpha_composite(icon, shadow)
d = ImageDraw.Draw(icon)
d.polygon(place((0, 0)), fill=(255, 255, 255, 255), outline=(30, 27, 75, 255), width=22)

# Recorte final por si la sombra o la onda se salen del cuadrado
final = Image.new("RGBA", (S, S), (0, 0, 0, 0))
final.paste(icon, (0, 0), mask)

final.resize((256, 256), Image.Resampling.LANCZOS).save(f"{out_dir}/icon.png")
final.save(f"{out_dir}/icon.ico", sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
print("ok")
