"""Compare two folders of page screenshots (`<variant>/<page>.png`). Run with Python 3 and Pillow."""
from argparse import ArgumentParser
from csv import writer
from pathlib import Path
from sys import stdout

from PIL import Image, ImageChops, ImageStat

parser = ArgumentParser(description=__doc__)
parser.add_argument("reference", type=Path)
parser.add_argument("candidate", type=Path)
args = parser.parse_args()


def files(root):
    return {path.relative_to(root) for path in root.glob("*/*.png")}


reference, candidate = files(args.reference), files(args.candidate)
if not reference or reference != candidate:
    raise SystemExit(f"Empty or mismatched screenshot sets {reference ^ candidate}")

rows = writer(stdout, lineterminator="\n")
rows.writerow(["variant", "tab", "mean_abs_rgb", "percent_luma_error_ge_32", "percent_luma_error_ge_128"])
for name in sorted(reference):
    a, b = (Image.open(root / name).convert("RGB") for root in (args.reference, args.candidate))
    if a.size != b.size:
        raise SystemExit(f"{name} changed size from {a.size} to {b.size}")
    diff = ImageChops.difference(a, b)
    hist = diff.convert("L").histogram()
    rows.writerow([name.parent.name, name.stem, round(sum(ImageStat.Stat(diff).mean) / 3, 5),
                   *(round(100 * sum(hist[k:]) / sum(hist), 5) for k in (32, 128))])
