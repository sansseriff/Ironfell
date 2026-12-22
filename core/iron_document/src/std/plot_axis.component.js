import { plotFrame } from "./plot-frame.ts";
import { bind, definition, input, kernel, node } from "./component.ts";

// std:plot_axis (BL-21): a labelled reference line in data coordinates inside std:plot.
export default definition("plot_axis", [
  input("frame", "NaN", { id: "$frame", datatype: "any", show: "settings", group: "Data" }),
  input("axis", "y", { id: "$axis", datatype: "choice(x|y)", show: "pin", group: "Axis" }),
  input("at", 0, { id: "$at", datatype: "number", show: "pin", group: "Axis" }),
  input("label", "", { id: "$label", datatype: "text", show: "auto", group: "Axis" }),
  input("stroke", "NaN", { id: "$stroke", datatype: "color | auto", show: "auto", group: "Look" }),
  input("strokeDasharray", "", { id: "$strokeDasharray", datatype: "text", show: "auto", group: "Look" }),
  node("template", { id: "$T", notation: "free", "size.w": 300, "size.h": 200 }, [
    ...plotFrame(),
    kernel("$k", "kernel:plot_layer", { name: "kernel", initial: bind("record(data: record())"), input: bind("record(kind: 'axis', frame: $view, axis: $axis, at: $at, label: $label, w: $T.size.w, h: $T.size.h)") }),
    node("let", { id: "$d", name: "drawn", value: bind("get($k, 'data', record())") }),
    node("let", { id: "$c", name: "colour", value: bind("kind($stroke) == 'color' ? $stroke : @muted") }),
    node("path", { name: "line", x: 0, y: 0, d: bind("get($d, 'd', '')"), "fill.opacity": 0, "stroke.color": bind("$c"), "stroke.width": 1, "stroke.dash": bind("$strokeDasharray == '' ? '5 4' : ($strokeDasharray == 'none' ? '' : $strokeDasharray)"), "affords.style": "select: inert" }),
    node("text", { name: "label", x: bind("get($d, 'lx', 0)"), y: bind("get($d, 'ly', 0)"), "size.w": 120, "size.h": 14, "text.sizing": "fixed", content: bind("get($d, 'text', '')"), "font.size": 10, "font.align": bind("get($d, 'align', 'left')"), "fill.color": bind("$c") }),
  ]),
]);
