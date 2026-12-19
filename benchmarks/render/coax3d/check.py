"""Check local viewer captures. Only aggregate metrics may leave the machine."""
import json
import sys
from PIL import Image, ImageChops, ImageStat


def check(prefix):
    def image(name):
        return Image.open(prefix + name + ".png").convert("RGB")

    def diff(a, b):
        return ImageChops.difference(image(a), image(b))

    assert diff("hosted-pin", "bare-pin").getbbox() is None, "replay mismatch"
    motion = {}
    for mode in ["bevy", "live", "hosted", "bare", "direct"]:
        delta = diff(mode + "-0", mode + "-1")
        motion[mode] = sum(delta.convert("L").histogram()[1:])
        assert motion[mode] > 1000, f"no motion in {mode}"
    scale = image("hold").width // 960
    box = tuple(scale * v for v in (155, 170, 928, 435))
    changed = diff("hold", "still")
    x, y, right, bottom = changed.getbbox()
    assert box[0] <= x < right <= box[2] and box[1] <= y < bottom <= box[3]
    mae = sum(ImageStat.Stat(changed.crop(box)).mean) / 3
    coverage = [sum(min(c) < 245 for c in image(name).crop(box).getdata())
                for name in ["hold", "still"]]
    assert min(coverage) > 70000 * scale**2
    assert abs(coverage[0] - coverage[1]) < 0.01 * coverage[0]
    return dict(pinned_identical=True, motion_pixels=motion, frozen_rgb_mae=mae,
                foreground_pixels=coverage, crop=box)


if __name__ == "__main__":
    print(json.dumps(check(sys.argv[1])))
