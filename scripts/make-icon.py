#!/usr/bin/env python3
"""Generate the QuotaPill app icon with Pillow (no external network assets)."""

from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

SIZE = 2048
OUT = SIZE // 2


def lerp(a: tuple[int, int, int], b: tuple[int, int, int], t: float) -> tuple[int, int, int]:
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def multi_color(t: float) -> tuple[int, int, int]:
    stops = [
        (0.00, (89, 224, 194)),
        (0.42, (108, 147, 255)),
        (0.72, (197, 163, 255)),
        (0.92, (255, 195, 92)),
        (1.00, (232, 135, 91)),
    ]
    t = max(0.0, min(1.0, t))
    for (left_t, left), (right_t, right) in zip(stops, stops[1:]):
        if left_t <= t <= right_t:
            local = (t - left_t) / (right_t - left_t)
            return lerp(left, right, local)
    return stops[-1][1]


def main() -> None:
    canvas = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))

    # Soft outer shadow.
    shadow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    shadow_draw = ImageDraw.Draw(shadow)
    shadow_draw.rounded_rectangle((64, 96, SIZE - 64, SIZE - 32), radius=470, fill=(0, 0, 0, 180))
    shadow = shadow.filter(ImageFilter.GaussianBlur(64))
    canvas.alpha_composite(shadow)

    # Rounded square body with a deep navy gradient.
    body = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    body_draw = ImageDraw.Draw(body)
    top = (18, 25, 48)
    bottom = (7, 9, 17)
    for y in range(64, SIZE - 32):
        t = (y - 64) / (SIZE - 96)
        color = lerp(top, bottom, t) + (255,)
        body_draw.line((64, y, SIZE - 64, y), fill=color)

    mask = Image.new("L", (SIZE, SIZE), 0)
    ImageDraw.Draw(mask).rounded_rectangle((64, 64, SIZE - 64, SIZE - 64), radius=460, fill=255)
    body.putalpha(mask)
    canvas.alpha_composite(body)

    # Aurora glow inside the tile.
    glow = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    glow_draw = ImageDraw.Draw(glow)
    glow_draw.ellipse((220, 80, 1380, 1240), fill=(68, 118, 255, 92))
    glow_draw.ellipse((820, 780, 1960, 1900), fill=(255, 138, 92, 70))
    glow_draw.ellipse((1050, -220, 1900, 620), fill=(189, 139, 255, 68))
    glow = glow.filter(ImageFilter.GaussianBlur(190))
    glow.putalpha(Image.composite(glow.getchannel("A"), Image.new("L", (SIZE, SIZE), 0), mask))
    canvas.alpha_composite(glow)

    ring_layer = Image.new("RGBA", (SIZE, SIZE), (0, 0, 0, 0))
    ring_draw = ImageDraw.Draw(ring_layer)
    center = SIZE / 2
    radius = 640
    width = 150
    start = -90
    sweep = 308
    steps = 420
    for index in range(steps):
        a0 = math.radians(start + sweep * index / steps)
        a1 = math.radians(start + sweep * (index + 1.4) / steps)
        color = multi_color(index / (steps - 1)) + (255,)
        box = (center - radius, center - radius, center + radius, center + radius)
        ring_draw.arc(box, math.degrees(a0), math.degrees(a1), fill=color, width=width)
    for angle in (start, start + sweep):
        a = math.radians(angle)
        cx = center + radius * math.cos(a)
        cy = center + radius * math.sin(a)
        cap_color = multi_color(0 if angle == start else 1) + (255,)
        ring_draw.ellipse((cx - width / 2, cy - width / 2, cx + width / 2, cy + width / 2), fill=cap_color)
    ring_layer = ring_layer.filter(ImageFilter.GaussianBlur(1.4))
    canvas.alpha_composite(ring_layer)

    # Core dial marks: three colored pips around a dark center.
    dial = ImageDraw.Draw(canvas)
    dial.ellipse((center - 330, center - 330, center + 330, center + 330), fill=(8, 11, 20, 238))
    pip_positions = [
        (center, center - 168, (89, 224, 194)),
        (center + 150, center + 92, (255, 195, 92)),
        (center - 150, center + 92, (197, 163, 255)),
    ]
    for px, py, color in pip_positions:
        dial.ellipse((px - 76, py - 76, px + 76, py + 76), fill=color + (255,))
    dial.ellipse(
        (center - 46, center - 12, center + 46, center + 80),
        fill=(242, 246, 255, 255),
    )

    canvas = canvas.resize((1024, 1024), Image.Resampling.LANCZOS)
    out = Path("build/app-icon.png")
    out.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(out)
    print(f"wrote {out}")


if __name__ == "__main__":
    main()
