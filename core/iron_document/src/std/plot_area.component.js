import { plotFrame } from "./plot-frame.ts";
import { bind, definition, input, kernel, node } from "./component.ts";

// std:plot_area (BL-21): a fill-between range band inside std:plot (`low` to `high`, or baseline 0).
export default definition("plot_area", [
  input("frame", "NaN", { id: "$frame", datatype: "any", show: "settings", group: "Data" }),
  input("low", "", { id: "$low", datatype: "text", show: "pin", group: "Data" }),
  input("high", "", { id: "$high", datatype: "text", show: "pin", group: "Data" }),
  input("xKey", "", { id: "$xKey", datatype: "text", show: "auto", group: "Data" }),
  input("fill", "NaN", { id: "$fill", datatype: "color | auto", show: "auto", group: "Look" }),
  input("opacity", 0.2, { id: "$opacity", datatype: "number", show: "auto", group: "Look" }),
  input("stroke", "NaN", { id: "$stroke", datatype: "color | auto", show: "auto", group: "Look" }),
  input("strokeWidth", 0, { id: "$strokeWidth", datatype: "number", show: "auto", group: "Look" }),
  node("template", { id: "$T", notation: "free", "size.w": 300, "size.h": 200 }, [
    ...plotFrame(true),
    kernel("$k", "kernel:plot_layer", { name: "kernel", initial: bind("record(data: record(d: ''))"), input: bind("record(kind: 'area', frame: $view, low: $low == '' ? 0 : series(get($cols, $low, series())), high: series(get($cols, $high, series())), xs: $xs, w: $T.size.w, h: $T.size.h)") }),
    node("path", { name: "band", x: 0, y: 0, d: bind("get(get($k, 'data', record()), 'd', '')"), "fill.color": bind("kind($fill) == 'color' ? $fill : @series-1"), "fill.opacity": bind("$opacity"), "stroke.color": bind("kind($stroke) == 'color' ? $stroke : rgb(0, 0, 0, 0)"), "stroke.width": bind("$strokeWidth"), "affords.style": "select: inert" }),
  ]),
]);
