"""Pixel measurements for the visual-quality benchmark (vq.ts, vq-human.ts; needs Pillow).

  python3 vq-metrics.py metrics <armDir> <stage>        -> JSON on stdout
  python3 vq-metrics.py mask <src.png> <dst.png>        -> ../images.py mask_iron on any side
  python3 vq-metrics.py synth <out.png> <w> <h> <scheme> <layout> <tone>   (offline fixtures)

`metrics` reads vq-<stage>-{wide,narrow}-{light,dark}.png and reports model-free,
arm-agnostic heuristics: whether the dark capture differs from (and is darker than)
the light one, whether the narrow capture reflowed or is just a crop of the wide
one, and how much non-background content touches the narrow capture's right and
bottom edges (a clipping proxy). They are functional signals, not quality scores.
"""
import json
import os
import random
import sys

from PIL import Image, ImageChops, ImageDraw, ImageStat

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

VARIANTS = ["wide-light", "wide-dark", "narrow-light", "narrow-dark"]


def load(path):
    return Image.open(path).convert("RGB")


def lum_stats(im):
    s = ImageStat.Stat(im.convert("L"))
    return round(s.mean[0], 2), round(s.stddev[0], 2)


def dominant(im):
    small = im.resize((64, max(1, round(64 * im.height / im.width))))
    counts = small.getcolors(64 * 64) or []
    return max(counts)[1] if counts else (0, 0, 0)


def edge_contact(im, side):
    bg = dominant(im)
    w, h = im.size
    box = (w - 3, 0, w, h) if side == "right" else (0, h - 3, w, h)
    strip = im.crop(box)
    px = list(strip.getdata())
    hit = sum(1 for p in px if sum(abs(p[i] - bg[i]) for i in range(3)) > 60)
    return round(hit / max(1, len(px)), 3)


def mean_diff(a, b):
    if a.size != b.size:
        b = b.resize(a.size)
    return round(ImageStat.Stat(ImageChops.difference(a, b).convert("L")).mean[0], 2)


def metrics(arm_dir, stage):
    paths = {v: os.path.join(arm_dir, f"vq-{stage}-{v}.png") for v in VARIANTS}
    missing = [v for v, p in paths.items() if not os.path.exists(p)]
    out = {"stage": stage, "missing": missing, "variants": {}}
    if missing:
        return out
    ims = {v: load(p) for v, p in paths.items()}
    for v, im in ims.items():
        mean, std = lum_stats(im)
        out["variants"][v] = {"size": list(im.size), "lum_mean": mean, "lum_std": std}
    wl, wd, nl, nd = (ims[v] for v in VARIANTS)
    out["theme_delta"] = mean_diff(wl, wd)
    out["dark_minus_light_lum"] = round(out["variants"]["wide-dark"]["lum_mean"] - out["variants"]["wide-light"]["lum_mean"], 2)
    crop = wl.crop((0, 0, min(nl.width, wl.width), min(nl.height, wl.height)))
    out["narrow_vs_crop_delta"] = mean_diff(nl, crop)
    out["narrow_right_edge"] = max(edge_contact(nl, "right"), edge_contact(nd, "right"))
    out["narrow_bottom_edge"] = max(edge_contact(nl, "bottom"), edge_contact(nd, "bottom"))
    out["narrow_width_ok"] = nl.width < wl.width
    return out


def mask(src, dst):
    import images  # ../images.py

    images.mask_iron(load(src)).save(dst)


def synth(out, w, h, scheme, layout, tone):
    """A deterministic fake app screenshot: panels on a background. Offline fixtures only."""
    w, h = int(w), int(h)
    rnd = random.Random(f"{w}x{h}:{scheme}:{layout}:{tone}")
    dark = scheme == "dark" and layout != "nodark"
    bg = (24, 26, 30) if dark else (246, 245, 242)
    surf = (38, 41, 47) if dark else (255, 255, 255)
    ink = (225, 228, 232) if dark else (30, 32, 36)
    im = Image.new("RGB", (w, h), bg)
    d = ImageDraw.Draw(im)
    # Panels laid out for the 1600 px design; "reflow" stacks them when narrow, "crop" keeps them.
    cols = 1 if (w < 1200 and layout in ("reflow", "nodark")) else 3
    design_w = w if cols == 1 or layout != "crop" else 1600
    pw = (design_w - 40 * (cols + 1)) // cols
    rows = 3 if cols == 1 else 1
    ph = (h - 40 * (rows + 1)) // rows
    for i in range(cols * rows):
        c, r = i % cols, i // cols
        x0, y0 = 40 + c * (pw + 40), 40 + r * (ph + 40)
        d.rectangle((x0, y0, x0 + pw, y0 + ph), fill=surf)
        for k in range(6):
            y = y0 + 20 + k * (ph // 7)
            d.line((x0 + 16, y, x0 + pw - 16, y + rnd.randint(-8, 8)), fill=ink, width=2)
        d.ellipse((x0 + pw // 2 - 8, y0 + ph // 2 - 8, x0 + pw // 2 + 8, y0 + ph // 2 + 8), fill=(240, 130, 30))
    if tone == "noisy":  # a deliberately rough side: stray marks
        for _ in range(40):
            x, y = rnd.randint(0, w - 1), rnd.randint(0, h - 1)
            d.rectangle((x, y, x + 6, y + 6), fill=(200, 40, 40))
    im.save(out)


if __name__ == "__main__":
    cmd, *args = sys.argv[1:]
    if cmd == "metrics":
        print(json.dumps(metrics(*args)))
    elif cmd == "mask":
        mask(*args)
    elif cmd == "synth":
        synth(*args)
    else:
        sys.exit(f"unknown command {cmd}")
