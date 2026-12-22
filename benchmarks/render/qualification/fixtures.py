"""Resolved paths, with local clip, premultiplied output and straight RGBA input."""

from math import cos, sin
from random import Random

W, H = 512, 384


def rect(x, y, w, h):
    return [["M", x, y], ["L", x + w, y], ["L", x + w, y + h], ["L", x, y + h], ["Z"]]


def draw(path, color, x=0, y=0, **kwargs):
    return dict(path=path, color=color, matrix=[1, 0, 0, 1, x, y], **kwargs)


def field(mode, tick, count=192):
    items = []
    for i in range(count):
        x, y = 16 + 32 * (i % 16), 16 + 32 * (i // 16)
        angle = tick * 0.08 if mode == "animate" else 0
        scale = 1 + tick / 40 if mode == "zoom" else 1
        dx, dy = (tick * 0.375, tick * 0.625) if mode == "pan" else (0, 0)
        c, s = cos(angle) * scale, sin(angle) * scale
        color = [25 + i % 7 * 26, 165 - i % 5 * 30, 195, 238]
        if mode == "edit" and i == 37 and tick:
            color = [243, 126, 41, 255]
        bend = tick if mode == "rebuild" or (mode == "edit" and i == 100) else 0
        if mode == "distinct":
            bend = 3 * sin(i * 0.37 + tick * (0.12 + i / 800))
        p = [["M", -12, 0], ["C", -10, -18, 3 + bend, -15, 12, 0], ["C", 7, 8, -3, 20 - bend, -12, 0], ["Z"]]
        items.append(
            {
                "path": p,
                "color": color,
                "matrix": [c, s, -s, c, (x - 256) * scale + 256 + dx, (y - 192) * scale + 192 + dy],
            }
        )
    return items


def fixtures(seed=427):
    blue = [32, 84, 221, 255]
    red = [240, 48, 16, 128]
    basic = [
        draw(rect(16, 16, 128, 100), blue),
        draw(rect(64, 64, 128, 100), red),
        draw(rect(250, 10, 200, 150) + rect(280, 40, 140, 90), blue, even=True),
        draw(rect(250, 200, 200, 150) + rect(280, 230, 140, 90), blue),
        draw(rect(20, 180, 200, 170), blue, clip=rect(55, 225, 122, 80)),
    ]
    curves = [
        draw(
            [["M", 24, 52 + i * 85], ["C", 200, -85 + i * 85, 230, 180 + i * 85, 476, 38 + i * 85]],
            blue,
            width=w,
        )
        for i, w in enumerate([0.55, 1.25, 4.5, 18])
    ]
    rng = Random(seed)
    adversarial = [draw([["M", 1, 1], ["L", 1, 1], ["Z"]], blue)]
    for i in range(20):
        path = [["M", 3, 4]] + [["L", rng.randrange(4, 90), rng.randrange(4, 82)] for _ in range(7)] + [["Z"]]
        a = draw(path, blue, even=bool(i % 2))
        a["matrix"] = [-1, 0, 0.05, 1, 98 + i % 5 * 100, 10 + i // 5 * 92]
        adversarial.append(a)
    clip = [["M", 24, 40], ["C", 245, -50, 480, 100, 413, 270], ["C", 310, 385, 0, 312, 24, 40], ["Z"]]
    clipped = [draw(rect(-30, -30, 540, 420), red, t, t / 2, clip=clip) for t in (0, 1.25, 16, 0)]
    cases = {
        "basic": [basic],
        "stroke": [curves],
        "crossings": [adversarial],
        "clip": [[item] for item in clipped],
        "static": [field("static", 0)],
    }
    for mode in ("pan", "zoom", "edit", "animate"):
        cases[mode] = [field(mode, t) for t in (0, 1, 2, 5, 8, 3, 1, 0)]
    # Many independently owned shapes. Keep them small enough that the
    # background between rows remains visible to the interior checks.
    cases["dense"] = [
        [
            draw(
                rect(0, 0, 6, 5),
                [34, 120, 211, 224],
                2 + (i % 48) * 10 + t * 0.25,
                2 + (i // 48) * 11 + t * 0.5,
            )
            for i in range(1536)
        ]
        for t in (0, 1, 2, 0)
    ]
    cases["rebuild"] = [field("rebuild", t) for t in (0, 1, 2, 3, 4, 3, 2, 1)]
    cases["distinct"] = [field("distinct", t) for t in (0, 1, 2, 3, 0)]
    cases["independent"] = [
        [draw(rect(0, 0, 6, 5), [34, 120, 211, 224],
              2 + i % 48 * 10 + sin(i + t), 2 + i // 48 * 11 + cos(i * 0.3 + t))
         for i in range(1536)] for t in (0, 1, 2, 0)
    ]
    cases["lifetime"] = [field("edit", t, n) for t, n in [(0, 192), (1, 32), (0, 0), (3, 192), (0, 192)]]
    return cases


# Samples are strictly inside or outside edges. Expected bytes are computed
# from source-over arithmetic, independently of the rendering libraries.
PROBES = [
    (0, 0, [0, 0, 0, 0]),
    (20, 20, [32, 84, 221, 255]),
    (75, 80, [136, 66, 118, 255]),
    (180, 140, [120, 24, 8, 128]),
    (315, 80, [0, 0, 0, 0]),
    (315, 280, [32, 84, 221, 255]),
    (30, 240, [0, 0, 0, 0]),
    (100, 240, [32, 84, 221, 255]),
]
