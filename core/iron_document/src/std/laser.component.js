import { bind, definition, input, node, output } from "./component.ts";

// std:laser: a source of optical power; its beam glows with it. With
// pulse_hz above 0 it pulses, timed by an accumulator (step.rs), so the
// pulses are live, not on the timeline. Each period it turns on at the
// start, holds until `duty` of the period, then turns off. `rise_s` and
// `fall_s` shape those edges: the power eases up over rise_s from the
// start, and down over fall_s from `duty` (a smooth step, 3x² − 2x³);
// at 0, an edge is a switch. The signal itself is shaped, so a fiber
// draws it as it is and a meter reads it as it rises and falls.
export default definition("laser", [
  input("power", "10 mW", { id: "$power" }),
  input("pulse_hz", 0, { id: "$pulse" }),
  input("duty", 0.5, { id: "$duty" }),
  input("rise_s", 0, { id: "$rise" }),
  input("fall_s", 0, { id: "$fall" }),
  node("accumulate", { id: "$phase", name: "phase", initial: 0, next: bind("$pulse > 0 ? ($phase + $pulse * $phase.accumulate.dt) - floor($phase + $pulse * $phase.accumulate.dt) : 0") }),
  output("out", bind("$pulse > 0 ? $power * with(p = $phase, r = $rise * $pulse, f = $fall * $pulse, up = r > 0 ? clamp(p / r, 0, 1) : 1, down = f > 0 ? clamp((p - $duty) / f, 0, 1) : (p >= $duty ? 1 : 0), up * up * (3 - 2 * up) * (1 - down * down * (3 - 2 * down))) : $power"), { id: "$out", kind: "optical_power" }),
  node("template", { notation: "free" }, [
    node("rect", { name: "body", x: 0, y: 0, w: 130, h: 70, "fill.color": "#2e3342" }),
    node("rect", { name: "beam", x: 130, y: 28, w: 50, h: 14, "fill.color": "#f2261a", "fill.opacity": bind("clamp($out / 20 mW, 0.15, 1)") }),
    node("empty", { name: "out", x: 180, y: 35, "anchor.port": "$out", "anchor.follow": false }),
  ]),
]);
