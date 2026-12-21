import { bind, definition, input, node, output } from "./component.ts";

// std:energy: optical energy received since it started (or was reset):
// an accumulator integrates the power in over time (step.rs), so Reset in
// the Inspector starts the count over.
export default definition("energy meter", [
  input("in", "0 W", { id: "$in", kind: "optical_power" }),
  node("accumulate", { id: "$energy", name: "energy", initial: "0 J", next: bind("$energy + $in * $energy.accumulate.dt * 1 s") }),
  output("energy", bind("$energy"), { id: "$out" }),
  node("template", { notation: "free" }, [
    node("rect", { name: "body", x: 0, y: 0, w: 140, h: 56, "corners.tl": 8, "corners.tr": 8, "corners.br": 8, "corners.bl": 8, "fill.color": "@surface", "stroke.color": "@axis", "stroke.width": 1.5 }),
    node("empty", { name: "in", x: 0, y: 28, rot: 3.141592653589793, "anchor.port": "$in", "anchor.follow": false }),
    node("text", { name: "label", x: 12, y: 8, content: "energy received", "font.size": 11, "fill.color": "@ink-2" }),
    node("text", { name: "readout", x: 12, y: 24, content: bind("fmt($energy, 'mJ', 1)"), "font.size": 18, "font.weight": 600, "font.tabular": true, "fill.color": "@ink" }),
  ]),
]);
