import { bind, definition, input, node } from "./component.ts";

// std:button: a press that writes one value, as one undo step: sets
// target's prop (a param's let.value by default) to `to`, toggles it, or
// steps it by `by`; and/or calls the code model `model`'s action `action`
// with `args` (bitter-lesson BL-5). An unwired button does nothing.
// It hugs its label unless given a width (or stretched by a layout),
// where a long label wraps. `color` fills it (a colour or a @token: the
// primary action); without one it is the theme's plain button.
export default definition("button", [
  input("label", "Button", { id: "$label", datatype: "text", show: "pin", group: "Button" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Button" }),
  input("target", "NaN", { id: "$target", datatype: "node | auto", show: "pin", group: "Action" }),
  input("prop", "let.value", { id: "$prop", datatype: "text", show: "settings", group: "Action" }),
  input("verb", "set", { id: "$verb", datatype: "choice(set|toggle|step)", show: "auto", group: "Action" }),
  input("to", 0, { id: "$to", datatype: "any", show: "auto", group: "Action" }),
  input("by", 1, { id: "$by", datatype: "number", show: "settings", group: "Action" }),
  input("model", "NaN", { id: "$model", datatype: "node | auto", show: "auto", group: "Action" }),
  input("action", "", { id: "$action", datatype: "text", show: "auto", group: "Action" }),
  input("args", "NaN", { id: "$args", datatype: "any", show: "settings", group: "Action" }),
  node("template", { id: "$T", notation: "free", "size.w": 0, "size.h": 0, "context.name": "std:input" }, [
    node("let", { id: "$tint", name: "tinted", value: bind("kind($color) == 'color'") }),
    node("group", { id: "$f", name: "frame", x: 0, y: 0, "layout.mode": "stack_x", "layout.justify": "center", "layout.align": "center", "layout.gap": 0, "layout.pad_l": 14, "layout.pad_r": 14, "layout.pad_t": 6, "layout.pad_b": 6, "size.w": 0, "size.h": 0 }, [
      node("rect", { name: "button", "layout_item.absolute": true, x: 0, y: 0, w: bind("$f.size.w"), h: bind("$f.size.h"), "corners.tl": 6, "corners.tr": 6, "corners.br": 6, "corners.bl": 6, "fill.color": bind("$tint ? $color : @surface"), "stroke.color": bind("$tint ? $color : @axis"), "stroke.width": 1 }),
      node("text", { name: "label", content: bind("$label"), "font.size": 14, "font.weight": 500, "font.align": "center", "fill.color": bind("$tint ? rgb(255, 255, 255) : @ink") }),
    ]),
    node("on", { name: "press", event: "click", "write.target": bind("isnan($target) ? #0 : $target"), "write.prop": bind("$prop"), "write.verb": bind("$verb"), "write.to": bind("$to"), "write.by": bind("$by"), model: bind("$model"), action: bind("$action"), args: bind("$args") }),
  ]),
]);
