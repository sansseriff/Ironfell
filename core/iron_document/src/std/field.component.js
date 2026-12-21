import { bind, definition, input, node } from "./component.ts";

// std:field: a value you type (bitter-lesson BL-5). A click puts the caret
// in it; Enter (or a click elsewhere) commits, Escape too, as one undo step,
// through what `value` is bound to: a param, a slider's level, an entry of
// overrides. A number takes the unit it is shown in, or the one typed.
// Its box holds the label (above, wrapping) and the entry under it. Its
// width is the layout's unless given (CSS `width: auto`). `color` outlines
// the entry (a colour or a @token).
export default definition("field", [
  input("value", 0, { id: "$value", datatype: "any", show: "pin", group: "Field" }),
  input("label", "", { id: "$label", datatype: "text", show: "pin", group: "Field" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Field" }),
  node("template", { id: "$T", notation: "free", "size.w": 160, "size.h": 0, "context.name": "std:input" }, [
    node("group", { name: "body", x: 0, y: 0, "layout.mode": "stack_y", "layout.gap": 4, "layout.align": "stretch", "size.w": 0, "size.h": 0 }, [
      node("text", { name: "label", content: bind("$label"), "font.size": 13, "fill.color": "@ink-2", "layout_item.absolute": bind("$label == ''") }),
      // The entry's own context: a click anywhere in the box reaches the words.
      node("group", { id: "$e", name: "entry box", x: 0, y: 0, "layout.mode": "stack_x", "layout.align": "center", "layout.pad_l": 8, "layout.pad_r": 8, "layout.sizing_h": "fixed", "size.h": 28, "context.name": "std:field" }, [
        node("rect", { name: "box", "layout_item.absolute": true, x: 0, y: 0, w: bind("$e.size.w"), h: 28, "corners.tl": 4, "corners.tr": 4, "corners.br": 4, "corners.bl": 4, "fill.color": "@surface", "stroke.color": bind("kind($color) == 'color' ? $color : @axis"), "stroke.width": 1 }),
        node("text", { name: "entry", "layout_item.w": "fill", "size.h": 18, "text.sizing": "fixed", content: bind("fmt($value)"), "font.size": 14, "font.tabular": true, "fill.color": "@ink" }),
      ]),
    ]),
  ]),
]);
