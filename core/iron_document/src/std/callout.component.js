import { bind, definition, input, node } from "./component.ts";

// std:callout (bitter-lesson BL-9): a note joined by a leader to the
// point it is placed at (a dot marks it), dx, dy away.
export default definition("callout", [
  input("text", "Note", { id: "$text", datatype: "text", show: "pin", group: "Callout" }),
  input("dx", 60, { id: "$dx", datatype: "number", show: "auto", group: "Callout" }),
  input("dy", -40, { id: "$dy", datatype: "number", show: "auto", group: "Callout" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Callout" }),
  node("template", { notation: "free" }, [
    node("let", { id: "$c", name: "colour", value: bind("kind($color) == 'color' ? $color : @ink") }),
    node("let", { id: "$left", name: "note on the left", value: bind("$dx < 0") }),
    node("path", { name: "leader", x: 0, y: 0, d: bind("'M 0 0 L ' + str($dx) + ' ' + str($dy) + ' L ' + str($dx + ($left ? -8 : 8)) + ' ' + str($dy)"), "stroke.color": bind("$c"), "stroke.width": 1, "fill.opacity": 0 }),
    node("path", { name: "point", x: 0, y: 0, d: "M -3 0 A 3 3 0 1 0 3 0 A 3 3 0 1 0 -3 0 Z", "fill.color": bind("$c") }),
    node("text", { name: "note", x: bind("$left ? $dx - 212 : $dx + 12"), y: bind("$dy - 9"), "size.w": 200, "size.h": 18, "text.sizing": "fixed", "font.align": bind("$left ? 'right' : 'left'"), content: bind("$text"), "font.size": 12, "font.weight": 500, "fill.color": bind("$c") }),
  ]),
]);
