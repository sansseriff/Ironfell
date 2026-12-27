import { plotFrame } from "./plot-frame.ts";
import { bind, definition, input, kernel, node } from "./component.ts";

// std:plot_line (BL-21): a line series inside std:plot, reading a named column from the plot's data.
export default definition("plot_line", [
  input("frame", "NaN", { id: "$frame", datatype: "any", show: "settings", group: "Data" }),
  input("dataKey", "", { id: "$dataKey", datatype: "text", show: "pin", group: "Data" }),
  input("xKey", "", { id: "$xKey", datatype: "text", show: "auto", group: "Data" }),
  input("stroke", "NaN", { id: "$stroke", datatype: "color | auto", show: "auto", group: "Look" }),
  input("strokeWidth", 2, { id: "$strokeWidth", datatype: "number", show: "auto", group: "Look" }),
  input("strokeDasharray", "", { id: "$strokeDasharray", datatype: "text", show: "auto", group: "Look" }),
  input("smooth", false, { id: "$smooth", datatype: "bool", show: "auto", group: "Look" }),
  input("opacity", 1, { id: "$opacity", datatype: "number", show: "auto", group: "Look" }),
  node("template", { id: "$T", notation: "free", "size.w": 300, "size.h": 200 }, [
    ...plotFrame(true),
    node("let", { id: "$ys", name: "ordinates", value: bind("series(get($cols, $dataKey, series()))") }),
    node("let", { id: "$direct", name: "linear stroke", value: bind("!$smooth && $strokeDasharray == '' && get($f, 'x_scale', '') == 'linear' && get($f, 'y_scale', '') == 'linear' && kind($xs) == 'series' && kind($ys) == 'series'") }),
    kernel("$k", "kernel:plot_layer", { name: "kernel", initial: bind("record(data: record(d: ''))"), input: bind("$direct ? record(kind: 'empty') : record(kind: 'line', frame: $view, ys: $ys, xs: $xs, smooth: $smooth, w: $T.size.w, h: $T.size.h)") }),
    node("path", { name: "line", x: 0, y: 0, d: bind("$direct ? record(series: record(xs: $xs, ys: $ys, x0: get($f, 'vx0', 0), x1: get($f, 'vx1', 1), y0: get($f, 'vy0', 0), y1: get($f, 'vy1', 1), w: $T.size.w, h: $T.size.h)) : get(get($k, 'data', record()), 'd', '')"), "fill.opacity": 0, "stroke.color": bind("kind($stroke) == 'color' ? $stroke : @series-1"), "stroke.width": bind("$strokeWidth"), "stroke.dash": bind("$strokeDasharray"), "appearance.opacity": bind("$opacity"), "affords.style": "select: inert" }),
  ]),
]);
