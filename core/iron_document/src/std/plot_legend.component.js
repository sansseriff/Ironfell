import { bind, definition, input, kernel, node, repeat } from "./component.ts";

// std:plot_legend (BL-21): an in-plot legend child positioned in a corner of std:plot.
export default definition("plot_legend", [
  input("frame", "NaN", { id: "$frame", datatype: "any", show: "settings", group: "Data" }),
  input("entries", "[]", { id: "$entries", datatype: "list(record(label: text, color: color, style: choice(line|dashed|dot|area) = 'line'))", show: "pin", group: "Legend" }),
  input("position", "top-right", { id: "$position", datatype: "choice(top-right|top-left|bottom-right|bottom-left)", show: "auto", group: "Legend" }),
  node("template", { id: "$T", notation: "free", "size.w": 300, "size.h": 200 }, [
    kernel("$k", "kernel:plot_layer", { name: "kernel", initial: bind("record(data: record(items: list()))"), input: bind("record(kind: 'legend', frame: $frame, entries: $entries, position: $position, w: $T.size.w, h: $T.size.h)") }),
    node("let", { id: "$d", name: "drawn", value: bind("get($k, 'data', record())") }),
    node("rect", { name: "bg", x: bind("get($d, 'bx', 0)"), y: bind("get($d, 'by', 0)"), w: bind("get($d, 'bw', 0)"), h: bind("get($d, 'bh', 0)"), "corners.tl": 4, "corners.tr": 4, "corners.br": 4, "corners.bl": 4, "fill.color": "@surface", "fill.opacity": 0.9, "stroke.color": "@grid", "stroke.width": bind("get($d, 'bh', 0) > 0 ? 1 : 0") }),
    repeat("$r", "get($d, 'items', list())", { name: "rows" }, [
      node("let", { id: "$it", name: "row", value: bind("kind($r.repeat.item) == 'record' ? $r.repeat.item : record(x: 0, y: 0, text: '', color: '#1c7ed6', dash: '', isArea: false)") }),
      node("rect", { name: "swatch", x: bind("get($it, 'x', 0)"), y: bind("get($it, 'y', 0) + (get($it, 'isArea', false) ? 2 : 5)"), w: 14, h: bind("get($it, 'isArea', false) ? 9 : 3"), "fill.color": bind("get($it, 'color', '#1c7ed6')"), "fill.opacity": bind("get($it, 'isArea', false) ? 0.35 : 1") }),
      node("text", { name: "label", x: bind("get($it, 'x', 0) + 20"), y: bind("get($it, 'y', 0)"), content: bind("get($it, 'text', '')"), "font.size": 11, "fill.color": "@ink" }),
    ]),
  ]),
]);
