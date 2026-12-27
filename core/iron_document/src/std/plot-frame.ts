import { node, bind } from "./component.ts";

// Narrow the public frame before crossing into the sandbox. Every layer
// shares the view; only sample consumers subscribe to columns.
export function plotFrame(samples = false) {
  return [
    node("let", { id: "$f", name: "view", value: bind("kind($frame) == 'record' ? $frame : record()") }),
    node("let", { id: "$view", name: "projection", value: bind("record(vx0: get($f, 'vx0', 0), vx1: get($f, 'vx1', 1), vy0: get($f, 'vy0', 0), vy1: get($f, 'vy1', 1), x_scale: get($f, 'x_scale', 'linear'), y_scale: get($f, 'y_scale', 'linear'))") }),
    ...(samples ? [
      node("let", { id: "$cols", name: "columns", value: bind("get($f, 'data', record())") }),
      node("let", { id: "$xs", name: "abscissas", value: bind("$xKey == '' ? get($f, 'xs', series()) : series(get($cols, $xKey, series()))") }),
    ] : []),
  ];
}
