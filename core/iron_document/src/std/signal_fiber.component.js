import { bind, definition, input, node, output } from "./component.ts";

// std:signal_fiber: a fiber that draws what travels in it, as it is:
// no smoothing, so a square pulse draws square and a shaped one (a
// laser's rise_s, fall_s) draws its shape. Its trace remembers the input
// for `delay_s`; the profile (step.rs) is that history laid along the
// fiber, newest at the input end, so a pulse enters at `in` and moves
// to `out`. The signal is drawn on the fiber's
// outer side along its normal (`along`), whatever the curve: a line, and
// under it a fill of twelve stacked bands, each from a little further out,
// so the fill is clearest at a crest and fades to the fiber; a layer blur
// melts the bands into one gradient. The line is masked by a blurred band
// reaching past the crest by as much again as the crest stands: where
// the signal is low the band is thin and the line fades out, at a crest
// it is wide and the line is whole.
export default definition("signal fiber", [
  input("loss_db_per_km", 0.5, { id: "$loss" }),
  input("length_km", 2, { id: "$length" }),
  input("in", "0 W", { id: "$in", kind: "optical_power" }),
  input("delay_s", 2, { id: "$delay" }),
  input("full_scale", "10 mW", { id: "$scale" }),
  input("height", 60, { id: "$height" }),
  node("trace", { id: "$travel", name: "travel", of: bind("$in"), delay: bind("$delay"), out: "0 W" }),
  output("out", bind("($delay > 0 ? $travel : $in) * pow(10, -$loss * $length / 10)"), { id: "$out", kind: "optical_power" }),
  node("template", { notation: "free" }, [
    node("empty", { id: "$a", name: "in", x: 0, y: 0, "anchor.port": "$in", "anchor.follow": true }),
    node("empty", { id: "$b", name: "out", x: 300, y: 0, "anchor.port": "$out", "anchor.follow": true }),
    node("let", { id: "$route", name: "route", value: bind("with(ax = $a.transform2d.x, ay = $a.transform2d.y, bx = $b.transform2d.x, by = $b.transform2d.y, bezier(ax, ay, ax + (bx - ax) / 2, ay, bx - (bx - ax) / 2, by, bx, by))") }),
    node("let", { id: "$h", name: "heights", value: bind("kind($travel.trace.profile) == 'series' ? 5 + $travel.trace.profile / $scale * $height : 5") }),
    node("path", { name: "fiber", d: bind("$route"), "stroke.color": "#d4ac5c", "stroke.width": 6, "stroke.cap": "butt" }),
    node("group", { name: "signal fill", "blur.radius": 4 }, [
      node("group", { id: "$fill", name: "bands", "repeat.count": 12 }, [
        node("path", { name: "band", d: bind("along_band($route, min(5 + $fill.repeat.index * $height / 12, $h), $h)"), "fill.color": "#f2261a", "fill.opacity": 0.05 }),
      ]),
    ]),
    node("group", { name: "signal line" }, [
      node("path", { name: "fade", d: bind("along_band($route, 5, 5 + ($h - 5) * 2)"), "fill.color": "#000000", "blur.radius": 6, "mask.enabled": true }),
      node("path", { name: "signal", d: bind("along($route, $h)"), "stroke.color": "#e8333a", "stroke.width": 2.5 }),
    ]),
  ]),
]);
