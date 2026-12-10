"""Draws Pulse's logo (the glowing heartbeat line) at full resolution.

Run from the repository root:  python android/icon.py
Needs Pillow. Writes:
  android/res/drawable-nodpi/ic_launcher_fg.png    adaptive icon foreground, 432 px
  android/res/drawable-nodpi/ic_launcher_mono.png  themed (monochrome) icon, 432 px
  android/res/mipmap-nodpi/ic_launcher.png       legacy icon, 192 px, rounded tile
  phone/icon.png                                    web page / home screen icon, 512 px
"""
from PIL import Image, ImageDraw, ImageFilter

NIGHT = (12, 19, 34, 255)
# the heartbeat line on a 0..1 square: flat, tall spike, dip below, small bump, flat
LINE = [(0.10, 0.58), (0.28, 0.58), (0.39, 0.20), (0.555, 0.66), (0.615, 0.47), (0.69, 0.58), (0.90, 0.58)]
STOPS = [(0.0, (63, 208, 255)), (0.38, (95, 240, 184)), (0.66, (255, 194, 75)), (1.0, (255, 45, 111))]


def gradient(size, x0=0.0, x1=1.0):
    """Horizontal glacier -> mint -> amber -> magma, from x0 to x1 (fractions of size)."""
    g = Image.new("RGBA", (size, 1))
    for x in range(size):
        t = min(max((x / (size - 1) - x0) / (x1 - x0), 0.0), 1.0)
        for (a, ca), (b, cb) in zip(STOPS, STOPS[1:]):
            if a <= t <= b:
                k = (t - a) / (b - a)
                g.putpixel((x, 0), tuple(round(ca[i] + (cb[i] - ca[i]) * k) for i in range(3)) + (255,))
                break
    return g.resize((size, size))


def stroke(size, inset, width):
    """The line as an alpha mask, drawn 4x and scaled down for smooth edges."""
    s = size * 4
    m = Image.new("L", (s, s), 0)
    d = ImageDraw.Draw(m)
    span = 1 - 2 * inset
    pts = [((inset + x * span) * s, (inset + y * span) * s) for x, y in LINE]
    w = round(width * span * s)
    d.line(pts, fill=255, width=w, joint="curve")
    for p in (pts[0], pts[-1]):
        d.ellipse([p[0] - w / 2, p[1] - w / 2, p[0] + w / 2, p[1] + w / 2], fill=255)
    return m.resize((size, size), Image.LANCZOS)


def logo(size, inset, background=None, radius=0.0):
    """The glowing line on a transparent (or tile) background."""
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    if background:
        tile = Image.new("L", (size * 4, size * 4), 0)
        ImageDraw.Draw(tile).rounded_rectangle([0, 0, size * 4 - 1, size * 4 - 1], radius=radius * size * 4, fill=255)
        tile = tile.resize((size, size), Image.LANCZOS)
        out.paste(Image.new("RGBA", (size, size), background), (0, 0), tile)
    span = 1 - 2 * inset
    grad = gradient(size, inset + LINE[0][0] * span, inset + LINE[-1][0] * span)
    line = stroke(size, inset, 0.085)
    # soft glow under the line
    glow = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    glow.paste(grad, (0, 0), line)
    glow = glow.filter(ImageFilter.GaussianBlur(size * 0.035))
    out = Image.alpha_composite(out, glow)
    out = Image.alpha_composite(out, glow)
    # the line itself
    body = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    body.paste(grad, (0, 0), line)
    out = Image.alpha_composite(out, body)
    # bright core
    core = stroke(size, inset, 0.03).point(lambda v: v * 0.45)
    out.paste(Image.new("RGBA", (size, size), (255, 255, 255, 255)), (0, 0), core)
    return out


def mono(size, inset):
    m = stroke(size, inset, 0.085)
    out = Image.new("RGBA", (size, size), (255, 255, 255, 0))
    out.putalpha(m)
    return out


if __name__ == "__main__":
    # adaptive icons are 108 dp with the middle 72 dp always visible: keep the line inside it
    logo(432, 0.15).save("android/res/drawable-nodpi/ic_launcher_fg.png", optimize=True)
    mono(432, 0.15).save("android/res/drawable-nodpi/ic_launcher_mono.png", optimize=True)
    logo(192, 0.06, NIGHT, 0.22).save("android/res/mipmap-nodpi/ic_launcher.png", optimize=True)
    logo(512, 0.06, NIGHT, 0.22).save("phone/icon.png", optimize=True)
