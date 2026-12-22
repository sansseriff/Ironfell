import { bind, definition, input, node, output } from "./component.ts";

// std:clock: seconds since it was placed, advancing while `playing`.
// Headless by default (`show: false`, `BL-18`) so it never adds a stray
// timer pill to a page; wire your own `std:button` to toggle `playing`, or
// set `show: true` for a built-in Play/Pause button, which `color` fills
// (a colour or a @token) as it does a std:button.
export default definition("clock", [
  input("playing", true, { id: "$playing", datatype: "bool", show: "pin", group: "Clock" }),
  input("show", false, { id: "$show", datatype: "bool", show: "auto", group: "Clock" }),
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "auto", group: "Clock" }),
  node("accumulate", { id: "$t", name: "time", initial: 0, next: bind("$playing ? $t + $t.accumulate.dt : $t") }),
  output("seconds", bind("$t")),
  node("template", { id: "$T", notation: "free", "size.w": 0, "size.h": 0, "context.name": "std:input" }, [
    // Bound to the input, so the press's toggle writes the input.
    node("let", { id: "$p", name: "playing", value: bind("$playing") }),
    node("let", { id: "$tint", name: "tinted", value: bind("kind($color) == 'color'") }),
    node("group", { name: "widget", "when.is": bind("$show") }, [
      node("rect", { name: "clock", x: 0, y: 0, w: bind("$T.size.w > 0 ? $T.size.w : 84"), h: bind("$T.size.h > 0 ? $T.size.h : 30"), "corners.tl": 6, "corners.tr": 6, "corners.br": 6, "corners.bl": 6, "fill.color": bind("$tint ? $color : @surface"), "stroke.color": bind("$tint ? $color : @axis"), "stroke.width": 1 }),
      node("text", { name: "reading", x: 0, y: bind("($T.size.h > 0 ? $T.size.h : 30) / 2 - 9"), "size.w": bind("$T.size.w > 0 ? $T.size.w : 84"), "size.h": 18, "text.sizing": "fixed", "font.align": "center", content: bind("$playing ? 'Pause' : 'Play'"), "font.size": 13, "font.weight": 500, "fill.color": bind("$tint ? rgb(255, 255, 255) : @ink") }),
    ]),
    node("on", { name: "play or pause", event: "click", "write.target": "$p", "write.prop": "let.value", "write.verb": "toggle" }),
  ]),
]);
