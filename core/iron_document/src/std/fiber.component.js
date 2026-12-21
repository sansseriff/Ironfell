import { bind, definition, input, node, output } from "./component.ts";

// std:fiber: optical power through a lossy length; the curve follows
// its two ends, so plugging either end bends it. With a delay, what goes
// in comes out that many seconds later, and is seen travelling: a trace
// of the input (step.rs) lights the stretch of the curve it has reached.
export default definition("fiber", [
  input("loss_db_per_km", 0.5, { id: "$loss" }),
  input("length_km", 2, { id: "$length" }),
  input("in", "0 W", { id: "$in", kind: "optical_power" }),
  input("delay_s", 0, { id: "$delay" }),
  node("trace", { id: "$travel", name: "travel", of: bind("$in"), delay: bind("$delay"), out: "0 W" }),
  output("out", bind("($delay > 0 ? $travel : $in) * pow(10, -$loss * $length / 10)"), { id: "$out", kind: "optical_power" }),
  node("template", { notation: "free" }, [
    node("empty", { id: "$a", name: "in", x: 0, y: 0, "anchor.port": "$in", "anchor.follow": true }),
    node("empty", { id: "$b", name: "out", x: 300, y: 0, "anchor.port": "$out", "anchor.follow": true }),
    node("path", { name: "fiber", x: 0, y: 0, "stroke.color": "#f5b326", "stroke.width": 6 }, [
      node("contour", {  }, [
        node("point", { x: bind("$a.transform2d.x"), y: bind("$a.transform2d.y"), ix: bind("-($b.transform2d.x - $a.transform2d.x) / 2"), iy: 0, ox: bind("($b.transform2d.x - $a.transform2d.x) / 2"), oy: 0 }),
        node("point", { x: bind("$b.transform2d.x"), y: bind("$b.transform2d.y"), ix: bind("-($b.transform2d.x - $a.transform2d.x) / 2"), iy: 0, ox: bind("($b.transform2d.x - $a.transform2d.x) / 2"), oy: 0 }),
      ]),
    ]),
    node("path", { name: "light", x: 0, y: 0, "stroke.color": "#fff6d6", "stroke.width": 2, "stroke.cap": "butt", "stroke.path_length": 1, "stroke.dash": bind("$travel.trace.dash") }, [
      node("contour", {  }, [
        node("point", { x: bind("$a.transform2d.x"), y: bind("$a.transform2d.y"), ix: bind("-($b.transform2d.x - $a.transform2d.x) / 2"), iy: 0, ox: bind("($b.transform2d.x - $a.transform2d.x) / 2"), oy: 0 }),
        node("point", { x: bind("$b.transform2d.x"), y: bind("$b.transform2d.y"), ix: bind("-($b.transform2d.x - $a.transform2d.x) / 2"), iy: 0, ox: bind("($b.transform2d.x - $a.transform2d.x) / 2"), oy: 0 }),
      ]),
    ]),
  ]),
]);
