import { bind, definition, input, node } from "./component.ts";

// std:readout: a value as text, with an optional label, at any `fontSize`
// (default 14; 28 for a headline), and a reference value under it to read it
// against (bitter-lesson BL-9/BL-19). Sizes to its content in a layout unless
// placed with width or height (`BL-17`).
export default definition("readout", [
  input("value", 0, { id: "$value" }),
  input("label", "", { id: "$label", datatype: "text", show: "pin", group: "Readout" }),
  input("fontSize", 14, { id: "$fontSize", datatype: "number", show: "auto", group: "Readout" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Readout" }),
  input("reference", "NaN", { id: "$reference", datatype: "any", show: "auto", group: "Readout" }),
  input("reference_label", "reference", { id: "$reference_label", datatype: "text", show: "settings", group: "Readout" }),
  node("template", { id: "$T", notation: "free", "size.w": 0, "size.h": 0 }, [
    node("text", { name: "label", x: 0, y: 0, content: bind("$label"), "font.size": 12, "font.weight": 500, "fill.color": "@muted" }),
    node("text", { name: "readout", x: 0, y: bind("$label != '' ? 16 : 0"), content: bind("fmt($value)"), "font.size": bind("$fontSize"), "font.weight": bind("$fontSize >= 20 ? 600 : 400"), "fill.color": bind("kind($color) == 'color' ? $color : @ink") }),
    node("text", { name: "reference", x: 0, y: bind("($label != '' ? 16 : 0) + $fontSize + 8"), content: bind("iferror(isnan($reference), false) ? '' : $reference_label + ' ' + fmt($reference)"), "font.size": 12, "fill.color": "@muted" }),
  ]),
]);
