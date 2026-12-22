"""Independent CPU pixel references. No CPU/GPU timing comparisons."""

from ctypes import (
    CDLL,
    POINTER,
    byref,
    c_bool,
    c_float,
    c_int,
    c_uint,
    c_uint8,
    c_void_p,
)

import numpy as np
import skia
from fixtures import H, W


def skia_frame(items, scale):
    data = np.zeros((H * scale, W * scale, 4), np.uint8)
    info = skia.ImageInfo.Make(W * scale, H * scale, skia.kRGBA_8888_ColorType, skia.kPremul_AlphaType)
    surface = skia.Surface.MakeRasterDirect(info, data, data.strides[0])
    canvas = surface.getCanvas()
    canvas.scale(scale, scale)

    def path(ops):
        p = skia.Path()
        verbs = {"M": p.moveTo, "L": p.lineTo, "C": p.cubicTo, "Z": p.close}
        for op, *args in ops:
            verbs[op](*args)
        return p

    for item in items:
        canvas.save()
        a, b, c, d, x, y = item["matrix"]
        canvas.concat(skia.Matrix.MakeAll(a, c, x, b, d, y, 0, 0, 1))
        if "clip" in item:
            canvas.clipPath(path(item["clip"]), True)
        p = path(item["path"])
        if item.get("even"):
            p.setFillType(skia.PathFillType.kEvenOdd)
        r, g, b, alpha = item["color"]
        paint = skia.Paint(Color=skia.ColorSetARGB(alpha, r, g, b), AntiAlias=True)
        if "width" in item:
            paint.setStyle(skia.Paint.kStroke_Style)
            paint.setStrokeWidth(item["width"])
            paint.setStrokeCap(skia.Paint.kRound_Cap)
            paint.setStrokeJoin(skia.Paint.kRound_Join)
        canvas.drawPath(p, paint)
        canvas.restore()
    if scale == 1:
        return data
    return data.reshape(H, scale, W, scale, 4).mean(axis=(1, 3)).round().astype(np.uint8)


class Thor:
    """ThorVG v1.1.4 C API. Canvas owns its paints and their clips."""

    def __init__(self, lib):
        self.lib = CDLL(str(lib))
        ptr, f = c_void_p, c_float

        def bind(name, *args, result=c_int):
            fn = getattr(self.lib, "tvg_" + name)
            fn.argtypes, fn.restype = args, result

            def call(*params):
                value = fn(*params)
                if (result == ptr and not value) or (result == c_int and value != 0):
                    raise RuntimeError(f"ThorVG {name} failed ({value})")
                return value

            setattr(self, name, call)

        bind("engine_init", c_uint)
        bind("engine_term")
        bind("engine_version", *[POINTER(c_uint)] * 3, ptr)
        bind("swcanvas_create", c_int, result=ptr)
        bind("swcanvas_set_target", ptr, ptr, c_uint, c_uint, c_uint, c_int)
        bind("canvas_add", ptr, ptr)
        bind("canvas_draw", ptr, c_bool)
        bind("canvas_sync", ptr)
        bind("canvas_destroy", ptr)
        bind("shape_new", result=ptr)
        bind("paint_set_transform", ptr, POINTER(f))
        bind("paint_set_clip", ptr, ptr)
        bind("shape_set_fill_rule", ptr, c_int)
        for name in ("fill_color", "stroke_color"):
            bind("shape_set_" + name, ptr, *[c_uint8] * 4)
        bind("shape_set_stroke_width", ptr, f)
        bind("shape_set_stroke_join", ptr, c_int)
        bind("shape_set_stroke_cap", ptr, c_int)
        self.verbs = {}
        for op, name, count in [
            ("M", "move_to", 2),
            ("L", "line_to", 2),
            ("C", "cubic_to", 6),
            ("Z", "close", 0),
        ]:
            bind("shape_" + name, ptr, *[f] * count)
            self.verbs[op] = getattr(self, "shape_" + name)
        self.engine_init(0)
        version = [c_uint() for _ in range(3)]
        self.engine_version(*(byref(x) for x in version), byref(c_void_p()))
        self.version = ".".join(str(x.value) for x in version)

    def render(self, items):
        pixels = np.zeros((H, W, 4), np.uint8)
        canvas = self.swcanvas_create(1)

        def shape(ops):
            p = self.shape_new()
            for op, *args in ops:
                self.verbs[op](p, *args)
            return p

        try:
            self.swcanvas_set_target(canvas, pixels.ctypes.data, W, W, H, 0)
            for item in items:
                p = shape(item["path"])
                a, b, c, d, x, y = item["matrix"]
                self.paint_set_transform(p, (c_float * 9)(a, c, x, b, d, y, 0, 0, 1))
                if "clip" in item:
                    clip = shape(item["clip"])
                    self.paint_set_transform(clip, (c_float * 9)(a, c, x, b, d, y, 0, 0, 1))
                    self.paint_set_clip(p, clip)
                if "width" in item:
                    self.shape_set_fill_color(p, 0, 0, 0, 0)
                    self.shape_set_stroke_color(p, *item["color"])
                    self.shape_set_stroke_width(p, item["width"])
                    self.shape_set_stroke_cap(p, 1)
                    self.shape_set_stroke_join(p, 1)
                else:
                    self.shape_set_fill_rule(p, int(item.get("even", False)))
                    self.shape_set_fill_color(p, *item["color"])
                self.canvas_add(canvas, p)
            self.canvas_draw(canvas, True)
            self.canvas_sync(canvas)
            return pixels
        finally:
            self.canvas_destroy(canvas)
