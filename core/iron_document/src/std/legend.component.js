import { bind, definition, input, node, repeat } from "./component.ts";

// std:legend (bitter-lesson BL-9): a key, one row per entry, its swatch
// drawn as the series is (line, dashed, dot or area), in its colour (a
// colour or a @token). It sizes to its entries in a layout.
export default definition("legend", [
  input("entries", "[]", { id: "$entries", datatype: "list(record(label: text, color: color, style: choice(line|dashed|dot|area) = 'line'))", show: "pin", group: "Legend" }),
  node("template", { notation: "free", "size.w": 0, "size.h": 0 }, [
    repeat("$r", "$entries", { name: "entries" }, [
      node("let", { id: "$e", name: "entry", value: bind("kind($r.repeat.item) == 'record' ? $r.repeat.item : record(label: '', color: @ink, style: 'line')") }),
      node("let", { id: "$st", name: "style", value: bind("get($e, 'style', 'line')") }),
      node("path", { name: "swatch", x: 0, y: bind("$r.repeat.index * 20"), "fill.color": bind("get($e, 'color', @ink)"), "fill.opacity": bind("$st == 'dot' ? 1 : ($st == 'area' ? 0.3 : 0)"), "stroke.color": bind("get($e, 'color', @ink)"), "stroke.width": 2, "stroke.dash": bind("$st == 'dashed' ? '5 3' : ''"), d: bind("$st == 'dot' ? 'M 6 8 A 4 4 0 1 0 14 8 A 4 4 0 1 0 6 8 Z' : ($st == 'area' ? 'M 0 3 L 20 3 L 20 13 L 0 13 Z' : 'M 0 8 L 20 8')") }),
      node("text", { name: "label", x: 28, y: bind("$r.repeat.index * 20"), content: bind("get($e, 'label', '')"), "font.size": 12, "fill.color": "@ink" }),
    ]),
  ]),
]);
