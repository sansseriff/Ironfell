import { plotFrame } from "./plot-frame.ts";
import { bind, definition, input, kernel, node } from "./component.ts";

// std:plot_grid (BL-21): gridlines inside std:plot matching its live scales.
export default definition("plot_grid", [
  input("frame", "NaN", { id: "$frame", datatype: "any", show: "settings", group: "Data" }),
  input("horizontal", true, { id: "$horizontal", datatype: "bool", show: "auto", group: "Look" }),
  input("vertical", true, { id: "$vertical", datatype: "bool", show: "auto", group: "Look" }),
  input("stroke", "NaN", { id: "$stroke", datatype: "color | auto", show: "auto", group: "Look" }),
  input("strokeDasharray", "", { id: "$strokeDasharray", datatype: "text", show: "auto", group: "Look" }),
  input("opacity", 1, { id: "$opacity", datatype: "number", show: "auto", group: "Look" }),
  node("template", { id: "$T", notation: "free", "size.w": 300, "size.h": 200 }, [
    ...plotFrame(),
    kernel("$k", "kernel:plot_layer", { name: "kernel", initial: bind("record(data: record(d: ''))"), input: bind("record(kind: 'grid', frame: $view, horizontal: $horizontal, vertical: $vertical, w: $T.size.w, h: $T.size.h)") }),
    node("path", { name: "grid", x: 0, y: 0, d: bind("get(get($k, 'data', record()), 'd', '')"), "fill.opacity": 0, "stroke.color": bind("kind($stroke) == 'color' ? $stroke : @grid"), "stroke.width": 1, "stroke.dash": bind("$strokeDasharray"), "appearance.opacity": bind("$opacity"), "affords.style": "select: inert" }),
  ]),
]);
