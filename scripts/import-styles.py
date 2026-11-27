"""Regenerate the embedded hand textures from the sibling TinyHand repo (ImageMagick required)."""

import re
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
source = root.parent / "TinyHand"
out = root / "assets/styles"
out.mkdir(exist_ok=True)


def magick(*args):
    return subprocess.check_output(["magick", *map(str, args)])


rows = re.findall(
    r'\("(\w+)", "([^"]+)", Ink\.(purple|red|hex\(0x[0-9A-F]+\))\)',
    (source / "Sources/TinyHand/PointerStyle.swift").read_text(),
)
assert len(rows) == 36
entries = []
for name, title, ink in rows:
    color = {"purple": "#8754F2", "red": "#FF3B30"}.get(ink, "#" + ink[6:-1])
    image = source / f"assets/hand_{name}.png"
    if name == "lavender":
        left, top, wrist, rod_left, tip_x, tip_y, rod_x = 336, 112, 685, 444, 475, 119, 526
        for part, bounds in (("hand", "384x573+336+112"), ("rod", "160x772+444+685")):
            magick(image, "-crop", bounds, "+repage", f"PNG32:{out / f'{name}_{part}.png'}")
    else:
        w, h = map(int, magick("identify", "-format", "%w %h", image).split())
        alpha = magick(image, "-alpha", "extract", "-depth", 8, "gray:-")
        assert len(alpha) == w * h
        pixels = [alpha[y * w : (y + 1) * w] for y in range(h)]
        solid = [[x for x, a in enumerate(row) if a > 128] for row in pixels]
        counts = list(map(len, solid))
        tip_y = next(y for y, count in enumerate(counts) if count)
        widest = max(counts[tip_y : tip_y + int(0.45 * h)])
        fist = next(y for y in range(tip_y, h) if counts[y] > 0.60 * widest)
        wrist = next(y for y in range(fist, h) if counts[y] < 0.35 * widest)
        rw = counts[min(h - 1, wrist + h // 50)]
        end = next(
            (y for y in range(wrist + h // 33, h) if counts[y] > 1.8 * rw),
            max(y + 1 for y, count in enumerate(counts) if count),
        )

        def center(row):
            assert row
            return (row[0] + row[-1]) / 2

        tip_x = center(solid[min(h - 1, tip_y + h // 200)])
        rod_x = center(solid[(wrist + end) // 2])
        top = max(0, tip_y - 7)

        def crop(part, y, bottom):
            xs = [x for row in pixels[y:bottom] for x, a in enumerate(row) if a > 8]
            x = max(0, min(xs) - 5)
            right = min(w, max(xs) + 6)
            magick(
                image, "-crop", f"{right - x}x{bottom - y}+{x}+{y}", "+repage",
                f"PNG32:{out / f'{name}_{part}.png'}",
            )
            return x

        left = crop("hand", top, wrist)
        rod_left = crop("rod", wrist, end)
    points = ", ".join(f"{v:.1f}" for v in (left, top, wrist, rod_left, tip_x, tip_y, rod_x))
    entries.append(f'    style!("{name}", "{title}", "{color}", {points}),')

(out / "catalog.in").write_text("&[\n" + "\n".join(entries) + "\n]\n")
