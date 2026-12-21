import { bind, definition, input, node } from "./component.ts";

// std:dimension (bitter-lesson BL-9): a dimension line across its box,
// ticked at both ends, its value (or label) beside it: horizontal along w,
// or vertical along h.
export default definition("dimension", [
  input("value", 0, { id: "$value", show: "pin", group: "Dimension" }),
  input("label", "", { id: "$label", datatype: "text", show: "auto", group: "Dimension" }),
  input("orientation", "horizontal", { id: "$orientation", datatype: "choice(horizontal|vertical)", show: "auto", group: "Dimension" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Dimension" }),
  node("template", { id: "$T", notation: "free", "size.w": 160, "size.h": 28 }, [
    node("let", { id: "$w", name: "w", value: bind("$T.size.w") }),
    node("let", { id: "$h", name: "h", value: bind("$T.size.h") }),
    node("let", { id: "$v", name: "vertical", value: bind("$orientation == 'vertical'") }),
    node("let", { id: "$c", name: "colour", value: bind("kind($color) == 'color' ? $color : @muted") }),
    node("path", { name: "dimension line", x: 0, y: 0, "stroke.color": bind("$c"), "stroke.width": 1, "fill.opacity": 0, d: bind("$v ? 'M ' + str($w / 2) + ' 0 L ' + str($w / 2) + ' ' + str($h) + ' M ' + str($w / 2 - 6) + ' 0 L ' + str($w / 2 + 6) + ' 0 M ' + str($w / 2 - 6) + ' ' + str($h) + ' L ' + str($w / 2 + 6) + ' ' + str($h)         : 'M 0 ' + str($h - 6) + ' L ' + str($w) + ' ' + str($h - 6) + ' M 0 ' + str($h - 12) + ' L 0 ' + str($h) + ' M ' + str($w) + ' ' + str($h - 12) + ' L ' + str($w) + ' ' + str($h)") }),
    node("text", { name: "value", x: bind("$v ? $w / 2 + 8 : 0"), y: bind("$v ? $h / 2 - 8 : $h - 24"), "size.w": bind("$v ? 120 : $w"), "size.h": 16, "text.sizing": "fixed", "font.align": bind("$v ? 'left' : 'center'"), content: bind("$label != '' ? $label : fmt($value)"), "font.size": 12, "font.weight": 500, "fill.color": bind("$c") }),
  ]),
]);
