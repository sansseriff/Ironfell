import { bind, definition, input, kernel, node, output, repeat } from "./component.ts";

// std:plot (plans/specs/plot.md §4): series against x, or a
// function sampled at the plot's width, in a box of its own that reflows
// when resized. The shell owns the view, animation and live overlays.
// Axes and series use separate code models with shared scale math.
export default definition("plot", [
  // Inputs: each declares its type, whether it is a pin, and its group
  // (plans/specs/types-and-units.md §6).
  input("xs", "0.0 0.25 0.5 0.75 1.0 1.25 1.5 1.75 2.0 2.25 2.5 2.75 3.0 3.25 3.5 3.75 4.0 4.25 4.5 4.75 5.0 5.25 5.5 5.75 6.0 6.25 6.5 6.75 7.0 7.25 7.5 7.75 8.0 8.25 8.5 8.75 9.0 9.25 9.5 9.75 10.0", { id: "$xs", datatype: "series", show: "pin", group: "Data" }),
  input("ys", "0.0 0.30373591260877675 0.5475953047966606 0.7124096172476398 0.788894718781072 0.7776569899337605 0.6881902831541621 0.5370620712754023 0.34555090329079907 0.13702829322499951 -0.06562366632424375 -0.24229903733410313 -0.3774540710718614 -0.46125806855163254 -0.49005215726951645 -0.4661350628109074 -0.396961765299273 -0.2938926258101869 -0.1706633139044982 -0.04175812844547702 0.07913822100255291 0.18045996544934179 0.2537380045860618 0.29416882164488245 0.300755475970278 0.2760470183514113 0.22554111629762041 0.15684285391136576 0.07868868735408886 -5.208380586692441e-05 -0.07129436884343508 -0.12848710257942791 -0.1671352816122037 -0.18506266374769423 -0.1824130220880661 -0.16141470571218977 -0.125955039264916 -0.0810260565358325 -0.032110331267410884 0.015424766915096326 0.05686342493562173", { id: "$ys", datatype: "series", show: "pin", group: "Data" }),
  input("f", "NaN", { id: "$f", datatype: "fn(1) | auto", show: "pin", group: "Data" }),
  input("style", "line", { id: "$style", datatype: "choice(line|smooth|dashed|scatter|area|bars|line+markers)", show: "auto", group: "Look" }),
  input("x_min", "NaN", { id: "$x_min", datatype: "like(xs) | auto", show: "auto", group: "Axes" }),
  input("x_max", "NaN", { id: "$x_max", datatype: "like(xs) | auto", show: "auto", group: "Axes" }),
  input("y_min", "NaN", { id: "$y_min", datatype: "like(ys) | auto", show: "auto", group: "Axes" }),
  input("y_max", "NaN", { id: "$y_max", datatype: "like(ys) | auto", show: "auto", group: "Axes" }),
  input("x_label", "", { id: "$x_label", datatype: "text", show: "settings", group: "Labels" }),
  input("y_label", "", { id: "$y_label", datatype: "text", show: "settings", group: "Labels" }),
  input("title", "", { id: "$title", datatype: "text", show: "settings", group: "Labels" }),
  // Scales (BL-3 follow-up 2): how each axis spaces its values. The
  // view pans and zooms in the scale's space; log draws positive values
  // only, symlog is linear within one (SI) unit of zero, time reads x as
  // seconds since 1970 (UTC), category puts xs at 0, 1, 2… and labels
  // them with `categories`.
  input("x_scale", "linear", { id: "$x_scale", datatype: "choice(linear|log|symlog|time|category)", show: "auto", group: "Axes" }),
  input("y_scale", "linear", { id: "$y_scale", datatype: "choice(linear|log|symlog)", show: "auto", group: "Axes" }),
  input("categories", "[]", { id: "$categories", datatype: "list(text)", show: "auto", group: "Axes" }),
  input("cursor", "NaN", { id: "$cursor", datatype: "like(xs) | auto", show: "pin", group: "Axes" }),
  input("grid", true, { id: "$grid", datatype: "bool", show: "settings", group: "Look" }),
  // Colours default to the theme's series tokens, a style per series to
  // the first's: NaN is `auto`.
  input("color", "NaN", { id: "$color", datatype: "color | auto", show: "settings", group: "Look" }),
  // More series on xs, more marks and reference lines: lists of records
  // (plans/bitter-lesson/plan-1.md, BL-2). A series' colour defaults to the
  // next theme series token, its style to the first's. Marks and lines are
  // in the data's coordinates: they pan, zoom and clip with the curve.
  input("series", "[]", { id: "$series", datatype: "list(record(ys: series, color: color | auto = auto, style: choice(line|smooth|dashed|scatter|area|bars|line+markers) | auto = auto, label: text = ''))", show: "auto", group: "Data" }),
  input("marks", "[]", { id: "$marks", datatype: "list(record(x: like(xs), y: like(ys), label: text = '', color: color | auto = auto))", show: "auto", group: "Marks" }),
  input("lines", "[]", { id: "$lines", datatype: "list(record(axis: choice(x|y), at: any, label: text = '', style: choice(dashed|solid) = 'dashed'))", show: "auto", group: "Marks" }),
  // Named columns for Recharts-style open children (`BL-21`: std:plot_line,
  // std:plot_area, std:plot_grid, std:plot_axis, std:plot_legend). When
  // `data` is given, `xKey` names the x column and `columns` names y columns
  // for auto-range; the default demo sine is suppressed.
  input("data", "NaN", { id: "$data", datatype: "any", show: "auto", group: "Data" }),
  input("xKey", "", { id: "$xKey", datatype: "text", show: "auto", group: "Data" }),
  input("columns", "[]", { id: "$columns", datatype: "list(text)", show: "auto", group: "Data" }),
  input("reveal", 1, { id: "$reveal", datatype: "number", show: "auto", group: "Motion" }),
  input("vis", "shown", { datatype: "choice(hidden|shown)", show: "auto", group: "Motion" }),
  // Every series' values, for the y range: a function sampled at a fixed
  // count (outputs do not see a picture's box).
  node("let", { id: "$is_fn", name: "is function", value: bind("kind($f) == 'function'") }),
  // The scales: a value's place along its axis (from its magnitude in
  // the axis's unit, plain), and back. The view's ends are kept in this
  // space too, so its pan and zoom are.
  node("let", { id: "$xk", name: "x scale kind", value: bind("iferror($x_scale, 'linear')") }),
  node("let", { id: "$yk", name: "y scale kind", value: bind("iferror($y_scale, 'linear')") }),
  node("let", { id: "$xT", name: "x to scale", value: bind("m => $xk == 'log' ? log10(m) : ($xk == 'symlog' ? (m < 0 ? -1 : 1) * log10(1 + abs(m)) : m)") }),
  node("let", { id: "$xTi", name: "x from scale", value: bind("t => $xk == 'log' ? pow(10, t) : ($xk == 'symlog' ? (t < 0 ? -1 : 1) * (pow(10, abs(t)) - 1) : t)") }),
  node("let", { id: "$yT", name: "y to scale", value: bind("m => $yk == 'log' ? log10(m) : ($yk == 'symlog' ? (m < 0 ? -1 : 1) * log10(1 + abs(m)) : m)") }),
  node("let", { id: "$yTi", name: "y from scale", value: bind("t => $yk == 'log' ? pow(10, t) : ($yk == 'symlog' ? (t < 0 ? -1 : 1) * (pow(10, abs(t)) - 1) : t)") }),
  // Categories with no xs stand at 0, 1, 2…; a log axis ranges over
  // positive values only.
  node("let", { id: "$has_data", name: "has data", value: bind("kind($data) == 'record'") }),
  node("let", { id: "$xv", name: "xs", value: bind("$has_data && $xKey != '' ? series(get($data, $xKey, series())) : ($xk == 'category' && len($xs) == 0 && len(iferror($categories, list())) > 0 ? range(0, len($categories) - 1, len($categories)) : $xs)") }),
  node("let", { id: "$xd", name: "ranged xs", value: bind("$xk == 'log' ? filter($xv, x => x > x * 0) : $xv") }),
  // The range before any panning or zooming: the inputs, or auto.
  node("let", { id: "$bx0", name: "base x lo", value: bind("isnan($x_min) ? ($is_fn ? ($xk == 'log' ? 1 : 0) : (len($xd) == 0 ? 0 : with(v = min($xd), $xk == 'category' ? v - 0.5 : v))) : $x_min") }),
  node("let", { id: "$bx1", name: "base x hi", value: bind("isnan($x_max) ? ($is_fn ? ($xk == 'log' ? 1000 : 10) : (len($xd) == 0 ? 1 : with(v = max($xd), $xk == 'category' ? v + 0.5 : v))) : $x_max") }),
  // x's unit, and one of it (to take a plain number back to a value);
  // a linear axis needs neither.
  node("let", { id: "$xlin", name: "x is linear", value: bind("$xk != 'log' && $xk != 'symlog'") }),
  node("let", { id: "$xu", name: "x unit", value: bind("unit_of(abs($bx1) > abs($bx0) ? $bx1 : $bx0)") }),
  node("let", { id: "$xone", name: "one x unit", value: bind("with(q = abs($bx1) > abs($bx0) ? $bx1 : $bx0, q / in_unit(q, $xu))") }),
  node("let", { id: "$tx0", name: "scaled x lo", value: bind("$xT(in_unit($bx0, $xu))") }),
  node("let", { id: "$tx1", name: "scaled x hi", value: bind("$xT(in_unit($bx1, $xu))") }),
  // Fixed linear bounds supply their own unit without reading any samples
  // or marks. Nonlinear axes use the data's unit to define scale space.
  node("let", { id: "$ys_own", name: "primary ys", value: bind("$has_data ? series() : $ys") }),
  node("let", { id: "$ys_raw", name: "all ys", value: bind("$yk == 'linear' && !isnan($y_min) && !isnan($y_max) ? list($y_min, $y_max) : concat($is_fn ? ($xk == 'linear' ? sample($f, $bx0, $bx1, 200) : map(range($tx0, $tx1, 200), t => $f($xTi(t) * $xone))) : $ys_own, flat_map($columns, c => series(get($data, c, series()))), flat_map($series, s => get(s, 'ys', series())), map($marks, m => get(m, 'y', 0)), map(filter($lines, l => get(l, 'axis', 'y') == 'y'), l => get(l, 'at', 0)))") }),
  node("let", { id: "$ys_all", name: "ranged ys", value: bind("$yk == 'log' ? filter($ys_raw, y => y > y * 0) : $ys_raw") }),
  node("let", { id: "$ylo", name: "least y", value: bind("len($ys_all) == 0 ? ($yk == 'log' ? 1 : 0) : min($ys_all)") }),
  node("let", { id: "$yhi", name: "most y", value: bind("len($ys_all) == 0 ? ($yk == 'log' ? 10 : 1) : max($ys_all)") }),
  node("let", { id: "$ylin", name: "y is linear", value: bind("$yk != 'log' && $yk != 'symlog'") }),
  node("let", { id: "$yu", name: "y unit", value: bind("unit_of(abs($yhi) > abs($ylo) ? $yhi : $ylo)") }),
  node("let", { id: "$yone", name: "one y unit", value: bind("with(q = abs($yhi) > abs($ylo) ? $yhi : $ylo, q / in_unit(q, $yu))") }),
  node("let", { id: "$tylo", name: "scaled least y", value: bind("$yT(in_unit($ylo, $yu))") }),
  node("let", { id: "$tyhi", name: "scaled most y", value: bind("$yT(in_unit($yhi, $yu))") }),
  node("let", { id: "$ypad", name: "y margin", value: bind("$tyhi > $tylo ? ($tyhi - $tylo) * 0.05 : (abs($tylo) > 0 ? abs($tylo) * 0.5 : 1)") }),
  // A linear axis's base range, as values (exact, in any unit).
  node("let", { id: "$byp", name: "y value margin", value: bind("$yhi > $ylo ? ($yhi - $ylo) * 0.05 : (abs($ylo) > 0 ? abs($ylo) * 0.5 : $ylo * 0 + 1)") }),
  node("let", { id: "$by0", name: "base y lo", value: bind("isnan($y_min) ? $ylo - $byp : $y_min") }),
  node("let", { id: "$by1", name: "base y hi", value: bind("isnan($y_max) ? $yhi + $byp : $y_max") }),
  node("let", { id: "$ty0", name: "scaled y lo", value: bind("isnan($y_min) ? $tylo - $ypad : $yT(in_unit($y_min, $yu))") }),
  node("let", { id: "$ty1", name: "scaled y hi", value: bind("isnan($y_max) ? $tyhi + $ypad : $yT(in_unit($y_max, $yu))") }),
  // The view (reactivity.md §13): state the picture's drag and wheel
  // actions write. `zoom` magnifies about the view's centre, which is a
  // fraction of the base range (0.5 is its middle). At 1, 0.5, 0.5 the
  // plot shows the base range.
  node("let", { id: "$vz", name: "zoom", value: 1 }),
  node("let", { id: "$vcx", name: "centre x", value: 0.5 }),
  node("let", { id: "$vcy", name: "centre y", value: 0.5 }),
  // What a person moved or restyled of what the kernel draws (BL-3
  // follow-up 4), by the part's key: `legend` (x, y in the plot area),
  // `m0`… (a mark's label offset dx, dy), `s0`… (a series' width). A drag
  // on a part writes here (Handle::Entry); only the corresponding graph bindings read it.
  node("let", { id: "$ov", name: "overrides", value: "{}" }),
  // The view's ends in the scale's space.
  node("let", { id: "$vx0", name: "view x lo", value: bind("$tx0 + ($tx1 - $tx0) * ($vcx - 0.5 / $vz)") }),
  node("let", { id: "$vx1", name: "view x hi", value: bind("$tx0 + ($tx1 - $tx0) * ($vcx + 0.5 / $vz)") }),
  node("let", { id: "$vy0", name: "view y lo", value: bind("$ty0 + ($ty1 - $ty0) * ($vcy - 0.5 / $vz)") }),
  node("let", { id: "$vy1", name: "view y hi", value: bind("$ty0 + ($ty1 - $ty0) * ($vcy + 0.5 / $vz)") }),
  // Outputs: the ranges in use, and the curve's value at the cursor.
  output("x_lo", bind("$xlin ? $bx0 + ($bx1 - $bx0) * ($vcx - 0.5 / $vz) : $xTi($vx0) * $xone"), { id: "$x_lo" }),
  output("x_hi", bind("$xlin ? $bx0 + ($bx1 - $bx0) * ($vcx + 0.5 / $vz) : $xTi($vx1) * $xone"), { id: "$x_hi" }),
  output("y_lo", bind("$ylin ? $by0 + ($by1 - $by0) * ($vcy - 0.5 / $vz) : $yTi($vy0) * $yone"), { id: "$y_lo" }),
  output("y_hi", bind("$ylin ? $by0 + ($by1 - $by0) * ($vcy + 0.5 / $vz) : $yTi($vy1) * $yone"), { id: "$y_hi" }),
  output("y_at_cursor", bind("isnan($cursor) ? 0 / 0 : ($is_fn ? $f($cursor) : interp($xv, $ys_own, $cursor))"), { id: "$y_at" }),
  output("frame", bind("record(data: iferror($data, record()), xs: $xv, x_lo: $x_lo, x_hi: $x_hi, y_lo: $y_lo, y_hi: $y_hi, vx0: $vx0, vx1: $vx1, vy0: $vy0, vy1: $vy1, x_scale: $xk, y_scale: $yk)"), { id: "$frame" }),
  // The vis machine (plans/specs/machines.md): appear draws the plot on
  // in order, frame, axes, ticks, then the curve; disappear takes it away
  // in reverse. Parts read its channels.
  node("channel", { id: "$ch_frame", name: "frame", value: 1 }),
  node("channel", { id: "$ch_axes", name: "axes", value: 1 }),
  node("channel", { id: "$ch_ticks", name: "ticks", value: 1 }),
  node("channel", { id: "$ch_series", name: "series", value: 1 }),
  node("machine", { name: "vis" }, [
    node("state", { name: "hidden" }),
    node("state", { name: "shown" }),
    node("patch", { states: "hidden", "args.frame": 0, "args.axes": 0, "args.ticks": 0, "args.series": 0 }),
    node("transition", { name: "appear", from: "hidden", to: "shown", ms: 1400, ease: "ease_in_out" }, [
      node("tween", { channel: "frame", start: 0, end: 0.21428571428571427, ease: "ease_out" }),
      node("tween", { channel: "axes", start: 0.10714285714285714, end: 0.4642857142857143, ease: "easy_ease" }),
      node("tween", { channel: "ticks", start: 0.32142857142857145, end: 0.6428571428571429, ease: "easy_ease" }),
      node("tween", { channel: "series", start: 0.4642857142857143, end: 1, ease: "easy_ease" }),
    ]),
    node("transition", { name: "disappear", from: "shown", to: "hidden", ms: 450, ease: "ease_in_out" }, [
      node("tween", { channel: "series", start: 0, end: 0.5555555555555556, ease: "ease_in" }),
      node("tween", { channel: "ticks", start: 0.2222222222222222, end: 0.7777777777777778, ease: "ease_in" }),
      node("tween", { channel: "axes", start: 0.3333333333333333, end: 0.8888888888888888, ease: "ease_in" }),
      node("tween", { channel: "frame", start: 0.4444444444444444, end: 1, ease: "ease_in" }),
    ]),
  ]),
  // The picture, 360 by 240 until resized: every part reads the box; the
  // kernel measures its tick labels and returns the margins and area (`BL-17`).
  node("template", { id: "$T", notation: "free", "size.w": 360, "size.h": 240 }, [
    node("let", { id: "$w", name: "w", value: bind("$T.size.w") }),
    node("let", { id: "$h", name: "h", value: bind("$T.size.h") }),
    node("let", { id: "$x_t", name: "x title text", value: bind("$x_label != '' ? $x_label : ($xk == 'time' || $xk == 'category' ? '' : $x_unit)") }),
    node("let", { id: "$y_t", name: "y title text", value: bind("$y_label != '' ? $y_label : $y_unit") }),
    // Series 1: the data, or the function sampled every 2 px across three
    // views' widths, so a pan has curve to show before the kernel answers.
    node("let", { id: "$samples", name: "samples", value: bind("clamp(floor($w / 2), 2, 2000)") }),
    node("let", { id: "$px1", name: "xs 1", value: bind("$is_fn ? ($xk == 'linear' ? range(2 * $x_lo - $x_hi, 2 * $x_hi - $x_lo, 3 * $samples - 2) : map(range(2 * $vx0 - $vx1, 2 * $vx1 - $vx0, 3 * $samples - 2), t => $xTi(t) * $xone)) : $xv") }),
    node("let", { id: "$py1", name: "ys 1", value: bind("$is_fn ? ($xk == 'linear' ? sample($f, 2 * $x_lo - $x_hi, 2 * $x_hi - $x_lo, 3 * $samples - 2) : map($px1, x => $f(x))) : $ys_own") }),
    node("let", { id: "$x_unit", name: "x unit", value: bind("unit_of($px1)") }),
    node("let", { id: "$y_unit", name: "y unit", value: bind("unit_of($py1)") }),
    node("let", { id: "$lx0", name: "shown x lo", value: bind("in_unit($x_lo, $x_unit)") }),
    node("let", { id: "$lx1", name: "shown x hi", value: bind("in_unit($x_hi, $x_unit)") }),
    node("let", { id: "$ly0", name: "shown y lo", value: bind("in_unit($y_lo, $y_unit)") }),
    node("let", { id: "$ly1", name: "shown y hi", value: bind("in_unit($y_hi, $y_unit)") }),
    node("let", { id: "$shown", name: "series shown", value: bind("min($reveal, $ch_series)") }),
    ...measuredLayout(),
    ...seriesGeometry(),
    // Margins and plot area sized by the kernel from measured tick labels.
    node("let", { id: "$pad_l", name: "left margin", value: bind("get($kd, 'ml', 0)") }),
    node("let", { id: "$pad_t", name: "top margin", value: bind("get($kd, 'mt', 0)") }),
    node("let", { id: "$aw", name: "area w", value: bind("max(1, get($kd, 'aw', $w))") }),
    node("let", { id: "$ah", name: "area h", value: bind("max(1, get($kd, 'ah', $h))") }),
    node("let", { id: "$yw", name: "y tick w", value: bind("get($kd, 'yw', 44)") }),
    node("let", { id: "$xw", name: "x tick w", value: bind("get($kd, 'xw', 56)") }),
    // What the kernel drew is for the view it was given; until it answers
    // for this one, a transform carries it to the live view (a pan moves at
    // once; a zoom re-densifies its ticks on the answer).
    node("let", { id: "$kv", name: "drawn view", value: bind("get($kd, 'view', record())") }),
    node("let", { id: "$dx0", name: "drawn x lo", value: bind("get($kv, 'x0', $vx0)") }),
    node("let", { id: "$dx1", name: "drawn x hi", value: bind("get($kv, 'x1', $vx1)") }),
    node("let", { id: "$dy0", name: "drawn y lo", value: bind("get($kv, 'y0', $vy0)") }),
    node("let", { id: "$dy1", name: "drawn y hi", value: bind("get($kv, 'y1', $vy1)") }),
    // A range of no width (one sample) has nothing to carry: no transform.
    node("let", { id: "$gsx", name: "drawn x scale", value: bind("with(v = ($dx1 - $dx0) / ($vx1 - $vx0) * $aw / get($kv, 'w', $aw), isnan(v) || abs(v) > 1e6 ? 1 : v)") }),
    node("let", { id: "$gtx", name: "drawn x shift", value: bind("with(v = ($dx0 - $vx0) / ($vx1 - $vx0) * $aw, isnan(v) || abs(v) > 1e6 ? 0 : v)") }),
    node("let", { id: "$gsy", name: "drawn y scale", value: bind("with(v = ($dy1 - $dy0) / ($vy1 - $vy0) * $ah / get($kv, 'h', $ah), isnan(v) || abs(v) > 1e6 ? 1 : v)") }),
    node("let", { id: "$gty", name: "drawn y shift", value: bind("with(v = $ah - ($dy0 - $vy0) / ($vy1 - $vy0) * $ah - get($kv, 'h', $ah) * $gsy, isnan(v) || abs(v) > 1e6 ? 0 : v)") }),
    node("let", { id: "$skv", name: "series view", value: bind("get($sd, 'view', record())") }),
    node("let", { id: "$sdx0", name: "series x lo", value: bind("get($skv, 'x0', $vx0)") }),
    node("let", { id: "$sdx1", name: "series x hi", value: bind("get($skv, 'x1', $vx1)") }),
    node("let", { id: "$sdy0", name: "series y lo", value: bind("get($skv, 'y0', $vy0)") }),
    node("let", { id: "$sdy1", name: "series y hi", value: bind("get($skv, 'y1', $vy1)") }),
    // A range of no width (one sample) has nothing to carry: no transform.
    node("let", { id: "$sgsx", name: "series x scale", value: bind("with(v = ($sdx1 - $sdx0) / ($vx1 - $vx0) * $aw / get($skv, 'w', $aw), isnan(v) || abs(v) > 1e6 ? 1 : v)") }),
    node("let", { id: "$sgtx", name: "series x shift", value: bind("with(v = ($sdx0 - $vx0) / ($vx1 - $vx0) * $aw, isnan(v) || abs(v) > 1e6 ? 0 : v)") }),
    node("let", { id: "$sgsy", name: "series y scale", value: bind("with(v = ($sdy1 - $sdy0) / ($vy1 - $vy0) * $ah / get($skv, 'h', $ah), isnan(v) || abs(v) > 1e6 ? 1 : v)") }),
    node("let", { id: "$sgty", name: "series y shift", value: bind("with(v = $ah - ($sdy0 - $vy0) / ($vy1 - $vy0) * $ah - get($skv, 'h', $ah) * $sgsy, isnan(v) || abs(v) > 1e6 ? 0 : v)") }),
    node("let", { id: "$c1", name: "colour 1", value: bind("kind($color) == 'color' ? $color : @series-1") }),
    node("let", { id: "$palette", name: "additional colours", value: bind("map(iferror($series, list()), s => get(s, 'color', 0))") }),
    node("let", { id: "$paint", name: "series paint", value: bind("s => with(i = get(s, 'index', 0), c = i > 0 && i <= len($palette) ? at($palette, i - 1) : 0, kind(c) == 'color' ? c : (i == 0 ? $c1 : at(list(@series-2, @series-3, @series-4, @series-5), get(s, 'tone', 1) - 1)))") }),
    node("rect", { name: "frame", x: 0, y: 0, w: bind("$w"), h: bind("$h"), "corners.tl": 6, "corners.tr": 6, "corners.br": 6, "corners.bl": 6, "fill.color": "@surface", "stroke.color": "@grid", "stroke.width": 1, "appearance.opacity": bind("$ch_frame") }),
    node("text", { name: "title", x: 14, y: 8, content: bind("$title"), "font.size": 13, "font.weight": 600, "fill.color": "@ink", "appearance.opacity": bind("$ch_frame") }),
    // The plot area, clipped: grid, series, marks, lines, cursor.
    node("group", { name: "area", x: bind("$pad_l"), y: bind("$pad_t"), "group_clip.w": bind("$aw"), "group_clip.h": bind("$ah") }, [
      // Dragging here pans the view and the wheel zooms it about the
      // pointer; the margins still move the plot.
      node("rect", { name: "plot area", x: 0, y: 0, w: bind("$aw"), h: bind("$ah"), "fill.color": "@surface", "appearance.opacity": bind("$ch_frame") }),
      node("on", { id: "$pan", name: "pan plot", event: "drag" }, [
        node("set", { target: "$vcx", to: bind("$vcx - $pan.on.dx / $aw / $vz") }),
        node("set", { target: "$vcy", to: bind("$vcy + $pan.on.dy / $ah / $vz") }),
      ]),
      node("let", { id: "$nz", name: "next zoom", value: bind("clamp($vz * exp(-$zoom.on.delta * 0.002), 0.25, 1000)") }),
      node("on", { id: "$zoom", name: "zoom plot", event: "wheel" }, [
        node("set", { target: "$vz", to: bind("$nz") }),
        node("set", { target: "$vcx", to: bind("$vcx + ($zoom.on.x / $aw - 0.5) * (1 / $vz - 1 / $nz)") }),
        node("set", { target: "$vcy", to: bind("$vcy + (0.5 - $zoom.on.y / $ah) * (1 / $vz - 1 / $nz)") }),
      ]),
      node("group", { name: "drawn", x: bind("$gtx"), y: bind("$gty"), sx: bind("$gsx"), sy: bind("$gsy") }, [
        node("path", { name: "grid", x: 0, y: 0, d: bind("iferror($grid, true) ? get($kd, 'grid', '') : ''"), "stroke.color": "@grid", "stroke.width": 1, "fill.opacity": 0, "appearance.opacity": bind("$ch_ticks") }),
      ]),
      ...seriesPaths(),
      ...liveProjection(),
      ...referenceLines(),
      ...marks(),
      ...cursor(),
      // Open Recharts-style children (`BL-21`: std:plot_area, std:plot_line,
      // std:plot_grid, std:plot_axis, std:plot_legend) project here and fill
      // the exact live plot area (aw × ah) via a 1×1 CSS grid.
      node("group", { name: "layers", x: 0, y: 0, "slot.name": "default", "layout.mode": "grid", "layout.columns": "1fr", "layout.rows": "1fr", "layout.sizing_w": "fixed", "layout.sizing_h": "fixed", "size.w": bind("$aw"), "size.h": bind("$ah"), "affords.style": "select: through" }),
      ...legend(),
    ]),
    ...axes(),
  ]),
]);

// Each line uses the same live projection as the marks. Long endpoints keep
// the original dash origin and clipping during pan.
function referenceLines() {
  return [
    node("let", { id: "$lineAt", name: "line position", value: bind("l => get(l, 'axis', 'y') == 'x' ? $X(get(l, 'at', 0)) : $Y(get(l, 'at', 0))") }),
    repeat("$rl", "filter(iferror($lines, list()), l => $finite($lineAt(l)))", { name: "reference lines" }, [
      node("let", { id: "$li", name: "line item", value: bind("kind($rl.repeat.item) == 'record' ? $rl.repeat.item : record()") }),
      node("let", { id: "$vertical", name: "vertical", value: bind("get($li, 'axis', 'y') == 'x'") }),
      node("let", { id: "$pos", name: "position", value: bind("$lineAt($li)") }),
      node("path", { name: "line", x: bind("$vertical ? $pos : 0"), y: bind("$vertical ? 0 : $pos"), d: bind("$vertical ? 'M 0 ' + str(-$ah) + ' L 0 ' + str(2 * $ah) : 'M ' + str(-$aw) + ' 0 L ' + str(2 * $aw) + ' 0'"), "stroke.color": "@muted", "stroke.width": 1, "stroke.dash": bind("get($li, 'style', '') == 'solid' ? '' : '6 4'"), "fill.opacity": 0, "appearance.opacity": bind("$ch_series") }),
      node("text", { name: "line label", x: bind("$vertical ? $pos + 4 : $aw - 124"), y: bind("$vertical ? 4 : $pos - 16"), "size.w": 120, "size.h": 14, "text.sizing": "fixed", content: bind("get($li, 'label', '')"), "font.size": 10, "font.align": bind("$vertical ? 'left' : 'right'"), "fill.color": "@muted", "appearance.opacity": bind("$ch_series") }),
    ]),
  ];
}

function axes() {
  return [
    // Axes, tick marks and labels, unclipped, in the same space.
    node("group", { name: "axes", x: bind("$pad_l"), y: bind("$pad_t") }, [
      node("path", { name: "axis lines", x: 0, y: 0, d: bind("'M 0 0 L 0 ' + str($ah) + ' L ' + str($aw) + ' ' + str($ah)"), "stroke.color": "@axis", "stroke.width": 1, "fill.opacity": 0, "trim.end": bind("$ch_axes") }),
      // The x ticks follow the view across, the y ticks up and down.
      node("group", { name: "x ticks", x: bind("$gtx"), sx: bind("$gsx") }, [
        node("path", { name: "x tick marks", x: 0, y: 0, d: bind("get($kd, 'xMarks', '')"), "stroke.color": "@axis", "stroke.width": 1, "fill.opacity": 0, "trim.end": bind("$ch_ticks") }),
        repeat("$xl", "get($kd, 'xTicks', list())", { name: "x tick labels" }, [
          node("let", { id: "$xi", name: "x tick item", value: bind("kind($xl.repeat.item) == 'record' ? $xl.repeat.item : record(x: 0, text: '')") }),
          node("text", { name: "x tick", x: bind("get($xi, 'x', 0) - $xw / 2"), y: bind("$ah + 7"), content: bind("get($xi, 'text', '')"), "size.w": bind("$xw"), "size.h": 15, "text.sizing": "fixed", "font.size": 10, "font.weight": 400, "font.align": "center", "fill.color": "@muted", "appearance.opacity": bind("$ch_ticks") }),
        ]),
      ]),
      node("group", { name: "y ticks", y: bind("$gty"), sy: bind("$gsy") }, [
        node("path", { name: "y tick marks", x: 0, y: 0, d: bind("get($kd, 'yMarks', '')"), "stroke.color": "@axis", "stroke.width": 1, "fill.opacity": 0, "trim.end": bind("$ch_ticks") }),
        repeat("$yl", "get($kd, 'yTicks', list())", { name: "y tick labels" }, [
          node("let", { id: "$yi", name: "y tick item", value: bind("kind($yl.repeat.item) == 'record' ? $yl.repeat.item : record(y: 0, text: '')") }),
          node("text", { name: "y tick", x: bind("-($yw + 6)"), y: bind("get($yi, 'y', 0) - 7"), content: bind("get($yi, 'text', '')"), "size.w": bind("$yw"), "size.h": 15, "text.sizing": "fixed", "font.size": 10, "font.weight": 400, "font.align": "right", "fill.color": "@muted", "appearance.opacity": bind("$ch_ticks") }),
        ]),
      ]),
    ]),
    // Axis titles: the label given, else the data's unit, as long as the
    // area (no wider than the frame, so a layout sees the frame).
    node("text", { name: "x title", x: bind("$pad_l"), y: bind("$h - 18"), content: bind("$x_t"), "size.w": bind("$aw"), "size.h": 16.5, "text.sizing": "fixed", "font.size": 11, "font.weight": 500, "font.align": "center", "fill.color": "@muted", "appearance.opacity": bind("$ch_frame") }),
    node("text", { name: "y title", x: 4, y: bind("$pad_t + $ah"), rot: -1.570796327, content: bind("$y_t"), "size.w": bind("$ah"), "size.h": 16.5, "text.sizing": "fixed", "font.size": 11, "font.weight": 500, "font.align": "center", "fill.color": "@muted", "appearance.opacity": bind("$ch_frame") }),
  ];
}

function legend() {
  return [
    // The legend stays put while the view moves.
    repeat("$lg", "map(get($sd, 'legend', list()), e => with(o = kind($ov) == 'record' ? get($ov, 'legend', record()) : record(), x = get(o, 'x', get(e, 'x')), y = get(o, 'y', get(e, 'y')), merge(e, record(x: x, y: y + get(e, 'offset'), drag: record(target: $ov.node, key: 'legend', fx: 'x', fy: 'y', vx: x, vy: y, minx: 0, miny: 0, maxx: get(e, 'maxx'), maxy: get(e, 'maxy'))))))", { name: "legend" }, [
      node("let", { id: "$gi", name: "legend item", value: bind("kind($lg.repeat.item) == 'record' ? $lg.repeat.item : record(x: 0, y: 0, w: 0, text: '', tone: 0, color: '')") }),
      node("let", { id: "$gc", name: "legend colour", value: bind("$paint($gi)") }),
      node("rect", { name: "legend swatch", x: bind("get($gi, 'x', 0) + 6"), y: bind("get($gi, 'y', 0) + 5"), w: 14, h: 3, "fill.color": bind("$gc"), "appearance.opacity": bind("$ch_series") }),
      node("text", { name: "legend label", x: bind("get($gi, 'x', 0) + 24"), y: bind("get($gi, 'y', 0) - 1"), content: bind("get($gi, 'text', '')"), "font.size": 11, "fill.color": "@ink", "appearance.opacity": bind("$ch_series") }),
    ]),
  ];
}

function cursor() {
  return [
    node("let", { id: "$cx", name: "cursor x", value: bind("iferror($X($cursor), 0 / 0)") }),
    node("let", { id: "$cy", name: "cursor y", value: bind("$finite($cx) ? iferror($Y($y_at), 0 / 0) : 0 / 0") }),
    node("path", { name: "cursor", x: bind("$finite($cx) ? $cx : 0"), y: 0, d: bind("$finite($cx) ? 'M 0 ' + str(-$ah) + ' L 0 ' + str(2 * $ah) : ''"), "stroke.color": "@muted", "stroke.width": 1, "stroke.dash": "4 3", "fill.opacity": 0, "appearance.opacity": bind("$ch_series") }),
    node("path", { name: "cursor dot", x: bind("$finite($cx) ? $cx : 0"), y: bind("$finite($cy) ? $cy : 0"), d: bind("$finite($cy) ? 'M -4 0 A 4 4 0 1 0 4 0 A 4 4 0 1 0 -4 0 Z' : ''"), "stroke.color": "@surface", "stroke.width": 1.5, "fill.color": bind("$c1"), "appearance.opacity": bind("$ch_series") }),
    node("text", { name: "cursor value", x: bind("$finite($cy) ? $cx + 6 : 0"), y: bind("$finite($cy) ? $cy - 20 : 0"), content: bind("$finite($cy) ? str(sig(in_unit($y_at, $y_unit), 3)) + ($y_unit == '' ? '' : ' ' + $y_unit) : ''"), "font.size": 11, "font.weight": 600, "fill.color": "@ink", "appearance.opacity": bind("$ch_series") }),
  ];
}

function marks() {
  return [
    node("let", { id: "$points", name: "visible marks", value: bind("filter(enumerate(iferror($marks, list())), e => with(m = get(e, 'value', record()), $finite($xT(in_unit(get(m, 'x', 0), $xu))) && $finite($yT(in_unit(get(m, 'y', 0), $yu)))))") }),
    repeat("$mk", "$points", { name: "marks" }, [
      node("let", { id: "$mi", name: "mark item", value: bind("get(kind($mk.repeat.item) == 'record' ? $mk.repeat.item : record(), 'value', record())") }),
      node("path", { name: "mark", x: bind("iferror($X(get($mi, 'x')), 0)"), y: bind("iferror($Y(get($mi, 'y')), 0)"), d: "M -5 0 A 5 5 0 1 0 5 0 A 5 5 0 1 0 -5 0 Z", "stroke.color": bind("kind(get($mi, 'color', 0)) == 'color' ? get($mi, 'color', @ink) : @ink"), "stroke.width": 2, "fill.color": "@surface", "appearance.opacity": bind("$ch_series") }),
    ]),
    // Keep the original index through filtering. The drag descriptor
    // links these labels to the same editable input as the legend.
    node("let", { id: "$labels", name: "labelled marks", value: bind("filter($points, e => get(get(e, 'value', record()), 'label', '') != '')") }),
    repeat("$ml", "map($labels, e => with(key = 'm' + str(get(e, 'index', 0)), o = kind($ov) == 'record' ? get($ov, key, record()) : record(), record(key: key, mark: get(e, 'value', record()), drag: record(target: $ov.node, fx: 'dx', fy: 'dy', key: key, vx: get(o, 'dx', 8), vy: get(o, 'dy', -19)))))", { name: "mark labels" }, [
      node("let", { id: "$mli", name: "mark label item", value: bind("get(kind($ml.repeat.item) == 'record' ? $ml.repeat.item : record(), 'mark', record())") }),
      node("let", { id: "$offset", name: "label offset", value: bind("get(kind($ml.repeat.item) == 'record' ? $ml.repeat.item : record(), 'drag', record())") }),
      node("text", { name: "mark label", x: bind("iferror($X(get($mli, 'x')), 0) + get($offset, 'vx', 8)"), y: bind("iferror($Y(get($mli, 'y')), 0) + get($offset, 'vy', -19)"), content: bind("get($mli, 'label', '')"), "font.size": 11, "font.weight": 600, "fill.color": bind("kind(get($mli, 'color', 0)) == 'color' ? get($mli, 'color', @ink) : @ink"), "appearance.opacity": bind("$ch_series") }),
    ]),
  ];
}

function seriesPaths() {
  return [
    node("group", { name: "drawn series", x: bind("$sgtx"), y: bind("$sgty"), sx: bind("$sgsx"), sy: bind("$sgsy") }, [
      // One path per series, by its style; drawn on by trim.
      repeat("$sr", "get($sd, 'paths', list())", { name: "series" }, [
        // The template itself reads no item: an empty one stands in.
        node("let", { id: "$si", name: "series item", value: bind("kind($sr.repeat.item) == 'record' ? $sr.repeat.item : record(d: '', tone: 0, color: '', stroke: true, fill: 0, dash: '', width: 2)") }),
        node("let", { id: "$sc", name: "colour", value: bind("$paint($si)") }),
        node("path", { name: "series", x: 0, y: 0, d: bind("get($si, 'd', '')"), "stroke.color": bind("get($si, 'stroke', true) ? $sc : rgb(0, 0, 0, 0)"), "stroke.width": bind("iferror(get(get($ov, get($si, 'key', ''), record()), 'width', 2), 2)"), "stroke.dash": bind("get($si, 'dash', '')"), "fill.color": bind("$sc"), "fill.opacity": bind("get($si, 'fill', 0) * $shown"), "trim.end": bind("$shown"), "trim.mode": "individually" }),
      ]),
    ]),
  ];
}

function liveProjection() {
  return [
    // Live overlays use the same scale space as pan and zoom. A nonfinite
    // projection (including nonpositive log values) has no visible item.
    node("let", { id: "$X", name: "live x", value: bind("x => iferror(round(10 * $aw * ($xT(in_unit(x, $xu)) - $vx0) / ($vx1 == $vx0 ? 1 : ($vx1 - $vx0))) / 10, 0 / 0)") }),
    node("let", { id: "$Y", name: "live y", value: bind("y => iferror(round(10 * $ah * (1 - ($yT(in_unit(y, $yu)) - $vy0) / ($vy1 == $vy0 ? 1 : ($vy1 - $vy0)))) / 10, 0 / 0)") }),
    node("let", { id: "$finite", name: "finite", value: bind("v => !isnan(v - v)") }),
  ];
}

function measuredLayout() {
  return [
    // Layout measures titles and ticks. Only paths read samples.
    // The projection excludes labels and lines, so equal geometry rests.
    kernel("$axes", "kernel:plot_axes", { name: "plot axes", initial: bind("record(data: record())"), input: bind("record(kind: 'axes', x: list($x_lo, $x_hi), y: list($y_lo, $y_hi), x_view: list($vx0, $vx1), y_view: list($vy0, $vy1), x_plain: list(in_unit($x_lo, $xu), in_unit($x_hi, $xu)), y_plain: list(in_unit($y_lo, $yu), in_unit($y_hi, $yu)), x_scale: $xk, y_scale: $yk, categories: iferror($categories, list()), x_shown: list($lx0, $lx1), y_shown: list($ly0, $ly1), w: $w, h: $h, has_title: $title != '', x_title: $x_t, y_title: $y_t)") }),
    node("let", { id: "$kd", name: "drawn axes", value: bind("kind($axes) == 'record' ? get($axes, 'data', record()) : record()") }),
    node("let", { id: "$projection", name: "projection", value: bind("get($kd, 'projection', record())") }),
    node("let", { id: "$measured", name: "measured area", value: bind("get($projection, 'w', 0) > 0") }),
  ];
}

function seriesGeometry() {
  return [
    kernel("$k", "kernel:plot", { name: "kernel", initial: bind("record(data: record())"), input: bind("record(kind: 'series', projection: $projection, xs: $measured ? $px1 : series(), ys: $measured ? $py1 : series(), series: $measured ? map(iferror($series, list()), s => record(ys: get(s, 'ys', series()), style: get(s, 'style', 'auto'), label: get(s, 'label', ''))) : list(), style: iferror($style, 'line'))") }),
    node("let", { id: "$sd", name: "drawn series", value: bind("kind($k) == 'record' ? get($k, 'data', record()) : record()") }),
  ];
}
