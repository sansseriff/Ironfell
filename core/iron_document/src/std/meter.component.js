import { bind, definition, input, node } from "./component.ts";

// std:meter: a gauge for the power in, over its range: a 240° track
// filled to the reading, ticks every twentieth (longer every quarter),
// a needle (turned by its own formula, unclamped, so a
// drag on it can drive `in`), and the reading beneath. Its colours are theme tokens, so
// it reads in light and dark.
export default definition("dial meter", [
  input("in", "0 W", { id: "$in", kind: "optical_power" }),
  input("range", "20 mW", { id: "$range" }),
  node("template", { notation: "free" }, [
    node("ellipse", { name: "dial", x: 70, y: 70, rx: 66, ry: 66, "fill.color": "@surface", "stroke.color": "@axis", "stroke.width": 1.5 }),
    node("empty", { name: "in", x: 4, y: 70, rot: 3.141592653589793, "anchor.port": "$in", "anchor.follow": false }),
    node("path", { name: "track", d: bind("'M ' + str(70 + 52 * cos(5 * pi / 6)) + ' ' + str(70 + 52 * sin(5 * pi / 6)) + ' A ' + str(52) + ' ' + str(52) + ' 0 ' + (abs((13 * pi / 6) - (5 * pi / 6)) > pi ? '1' : '0') + ' ' + ((13 * pi / 6) >= (5 * pi / 6) ? '1' : '0') + ' ' + str(70 + 52 * cos(13 * pi / 6)) + ' ' + str(70 + 52 * sin(13 * pi / 6))"), "stroke.color": "@grid", "stroke.width": 8, "stroke.cap": "round" }),
    node("path", { name: "ticks", d: "M 37.96 88.5 L 31.03 92.5 M 31.01 82.67 L 27.2 83.91 M 29.22 74.29 L 25.25 74.7 M 29.22 65.71 L 25.25 65.3 M 31.01 57.33 L 27.2 56.09 M 37.96 51.5 L 31.03 47.5 M 39.53 42.57 L 36.56 39.89 M 45.9 36.83 L 43.55 33.59 M 53.32 32.54 L 51.7 28.89 M 61.48 29.9 L 60.64 25.98 M 70 33 L 70 25 M 78.52 29.9 L 79.36 25.98 M 86.68 32.54 L 88.3 28.89 M 94.1 36.83 L 96.45 33.59 M 100.47 42.57 L 103.44 39.89 M 102.04 51.5 L 108.97 47.5 M 108.99 57.33 L 112.8 56.09 M 110.78 65.71 L 114.75 65.3 M 110.78 74.29 L 114.75 74.7 M 108.99 82.67 L 112.8 83.91 M 102.04 88.5 L 108.97 92.5", "stroke.color": "@muted", "stroke.width": 1.5, "stroke.cap": "round" }),
    node("text", { name: "zero", x: 7, y: 99, w: 40, h: 14, "text.sizing": "fixed", content: 0, "font.size": 10, "font.align": "center", "fill.color": "@ink-2" }),
    node("path", { name: "level", d: bind("'M ' + str(70 + 52 * cos(5 * pi / 6)) + ' ' + str(70 + 52 * sin(5 * pi / 6)) + ' A ' + str(52) + ' ' + str(52) + ' 0 ' + (abs((5 * pi / 6 + clamp($in / $range, 0, 1) * 4 * pi / 3) - (5 * pi / 6)) > pi ? '1' : '0') + ' ' + ((5 * pi / 6 + clamp($in / $range, 0, 1) * 4 * pi / 3) >= (5 * pi / 6) ? '1' : '0') + ' ' + str(70 + 52 * cos(5 * pi / 6 + clamp($in / $range, 0, 1) * 4 * pi / 3)) + ' ' + str(70 + 52 * sin(5 * pi / 6 + clamp($in / $range, 0, 1) * 4 * pi / 3))"), "stroke.color": "#e8333a", "stroke.width": 8, "stroke.cap": "round", opacity: bind("$in / $range > 0.002 ? 1 : 0") }),
    node("empty", { name: "pivot", x: 70, y: 70, rot: bind("5 * pi / 6 + $in / $range * 4 * pi / 3") }, [
      node("rect", { name: "needle", x: -7, y: -1.25, w: 40, h: 2.5, "corners.tl": 1.25, "corners.tr": 1.25, "corners.br": 1.25, "corners.bl": 1.25, "fill.color": "@ink" }),
      node("ellipse", { name: "hub", x: 0, y: 0, rx: 5, ry: 5, "fill.color": "@ink" }),
    ]),
    node("text", { name: "readout", x: 20, y: 110, w: 100, h: 20, "text.sizing": "fixed", content: bind("fmt($in, 'mW', 2)"), "font.size": 16, "font.weight": 600, "font.tabular": true, "font.align": "center", "fill.color": "@ink" }),
    node("text", { name: "full scale", x: 89, y: 99, w: 48, h: 14, "text.sizing": "fixed", content: bind("fmt($range, 'mW', 0)"), "font.size": 10, "font.align": "center", "fill.color": "@ink-2" }),
  ]),
]);
