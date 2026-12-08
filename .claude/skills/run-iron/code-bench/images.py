"""Image steps for a red-team round (round.ts calls this; needs Pillow).

  python3 images.py shrink <src> <dst.jpg> [width=1000] [quality=72]
  python3 images.py pairs <spec.json> <outdir> <key.json>

`pairs` builds blind judging pairs. The spec is {seed, items: [{task, turn, a, b}]},
with items sorted by task then turn. For each pair it masks Iron's chrome on Arm B (the
floating tool bar, bottom centre, and the settings button, top right), puts the two
arms in random order, and writes pair-NN-left.png and pair-NN-right.png. The key
({NN: {task, turn, left}}) goes to key.json, which must sit outside outdir so the
judges never see it. The random sequence is fixed (shuffle the items, then one draw
per pair), so a seed always rebuilds the same pairs.
"""
import json
import random
import sys

from PIL import Image, ImageDraw


def shrink(src, dst, width=1000, quality=72):
    im = Image.open(src).convert("RGB")
    if im.width > width:
        im = im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)
    im.save(dst, "JPEG", quality=quality, optimize=True)


def mask_iron(im):
    w, h = im.size
    d = ImageDraw.Draw(im)
    d.rectangle((w // 2 - 100, h - 89, w // 2 + 105, h - 4), fill=(128, 128, 128))  # tool bar
    d.rectangle((w - 45, 0, w, 45), fill=(128, 128, 128))  # settings button
    return im


def pairs(spec_path, outdir, key_path):
    spec = json.load(open(spec_path))
    random.seed(spec["seed"])
    items = list(spec["items"])
    random.shuffle(items)
    key = {}
    for i, it in enumerate(items, 1):
        a = Image.open(it["a"]).convert("RGB")
        b = mask_iron(Image.open(it["b"]).convert("RGB"))
        left_is_a = random.random() < 0.5
        left, right = (a, b) if left_is_a else (b, a)
        n = f"{i:02d}"
        left.save(f"{outdir}/pair-{n}-left.png")
        right.save(f"{outdir}/pair-{n}-right.png")
        key[n] = {"task": it["task"], "turn": it["turn"], "left": "A" if left_is_a else "B"}
    json.dump(key, open(key_path, "w"), indent=1)


if __name__ == "__main__":
    cmd, *args = sys.argv[1:]
    if cmd == "shrink":
        shrink(args[0], args[1], *(int(x) for x in args[2:]))
    elif cmd == "pairs":
        pairs(*args)
    else:
        sys.exit(f"unknown command {cmd}")
