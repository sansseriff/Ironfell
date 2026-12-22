import { bind, definition, input, node, output } from "./component.ts";

// std:slider: a level between min and max, out as a quantity (`unit`
// 1: a plain number). Its box holds all it draws: a header (the label,
// wrapping, and the value when `readout`) over a track that spans the
// box. Its width is the layout's unless given (CSS `width: auto`), its
// height what it shows. `color` is the level, `track` and `thumb` the
// rest: each a colour or a @token, the theme's by default.
export default definition("slider", [
  input("level", 10, { id: "$level" }),
  input("min", 0, { id: "$min" }),
  input("max", 20, { id: "$max" }),
  input("unit", "1 mW", { id: "$unit", datatype: "any" }),
  input("step", 0.1, { id: "$step", datatype: "number", show: "settings", group: "Look" }),
  input("label", "", { id: "$label", datatype: "text", show: "auto", group: "Look" }),
  input("readout", false, { id: "$readout", datatype: "bool", show: "auto", group: "Look" }),
  input("suffix", "", { id: "$suffix", datatype: "text", show: "settings", group: "Look" }),
  input("digits", 2, { id: "$digits", datatype: "number", show: "settings", group: "Look" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Look" }),
  input("track", "NaN", { id: "$track", datatype: "color | auto", show: "settings", group: "Look" }),
  input("thumb", "NaN", { id: "$thumb", datatype: "color | auto", show: "settings", group: "Look" }),
  output("value", bind("$level * $unit")),
  node("template", { id: "$T", notation: "free", "size.w": 200, "size.h": 0, "context.name": "std:input" }, [
    node("group", { name: "body", x: 0, y: 0, "layout.mode": "stack_y", "layout.gap": 4, "layout.align": "stretch", "size.w": 0, "size.h": 0 }, [
      node("group", { name: "header", x: 0, y: 0, "layout.mode": "stack_x", "layout.gap": 8, "layout.align": "start", "layout_item.absolute": bind("$label == '' && !$readout") }, [
        node("text", { name: "label", content: bind("$label"), "font.size": 13, "fill.color": "@ink-2", "layout_item.w": "fill" }),
        node("text", { name: "value", content: bind("$readout ? fmt($level, '', $digits) + $suffix : ''"), "font.size": 13, "font.tabular": true, "fill.color": "@ink-2" }),
      ]),
      node("slider", { name: "slider", "size.w": 200, "size.h": 24, "layout_item.w": "fill", min: bind("$min"), max: bind("$max"), step: bind("$step"), value: bind("$level"), "slider.color": bind("kind($color) == 'color' ? $color : @accent"), "slider.track_color": bind("kind($track) == 'color' ? $track : @slider-track"), "slider.thumb_color": bind("kind($thumb) == 'color' ? $thumb : @slider-thumb") }),
    ]),
  ]),
]);
