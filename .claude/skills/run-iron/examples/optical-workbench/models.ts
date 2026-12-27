/**
 * The workbench's three code models, as the sources Iron runs:
 *
 *   optics       the analysis: thin-lens maths and focus diagnostics (no drawing), plus
 *                the focus actions the buttons call. Its data feeds every view.
 *   ray diagram  the 2D meridional ray diagram. Its lens and screen carriers drag the
 *                sliders themselves (ui.input on an input wired to slider.out('value'),
 *                which Iron inverts onto the slider's level), so the diagram, the
 *                sliders, the 3D bench, the plot and the readouts stay one state.
 *   bench 3d     the bench in 3D, true to scale: rail, carriers, lamp, lens, screen,
 *                the ray cones and the image the screen catches.
 *
 * Constants the views and the build script share (colours, layout, slider specs) live
 * here once and are injected into the sources as JSON.
 */
import { OPTICS_LIB } from './optics';

/** One colour per meaning, the same in the diagram, the 3D bench, the legends and the plot. */
export const COLORS = {
  tip: '#e8590c',        // rays from the object's tip, and the spot they make
  axis: '#1c7ed6',       // rays from the object's foot on the axis
  construct: '#868e96',  // principal (construction) rays
  image: '#2b8a3e',      // the image, and best focus
  lens: '#74c0fc',
  lensEdge: '#1971c2',
  screen: '#495057',
  ink: '#212529',
  muted: '#868e96',
  rule: '#dee2e6',
  ok: '#2b8a3e', okBg: '#ebfbee',
  adjust: '#e67700', adjustBg: '#fff9db',
  error: '#c92a2a', errorBg: '#fff5f5',
} as const;

/** Where everything sits on the 1600 × 1000 page. */
export const LAYOUT = {
  controls: { x: 40, y: 24, width: 320 },
  diagram: { x: 400, y: 24, width: 1160, height: 456 },
  bench: { x: 400, y: 500, width: 560, height: 420 },
  plot: { x: 980, y: 500, width: 580, height: 280 },
  readouts: { x: 980, y: 800, width: 580 },
} as const;

/** The bench's settings, one slider each; `key` is the analysis input it feeds. */
export const SLIDERS = [
  { key: 'lens', label: 'Lens position', level: 300, min: 20, max: 980, step: 0.1, suffix: ' mm', digits: 1 },
  { key: 'screen', label: 'Screen position', level: 480, min: 40, max: 1000, step: 0.1, suffix: ' mm', digits: 1 },
  { key: 'f', label: 'Focal length (at 587.6 nm)', level: 100, min: 25, max: 300, step: 1, suffix: ' mm', digits: 0 },
  { key: 'D', label: 'Clear aperture', level: 25.4, min: 3, max: 50.8, step: 0.1, suffix: ' mm', digits: 1 },
  { key: 'h', label: 'Object height', level: 12, min: 2, max: 30, step: 0.5, suffix: ' mm', digits: 1 },
  { key: 'lambda', label: 'Wavelength', level: 550, min: 400, max: 700, step: 1, suffix: ' nm', digits: 0 },
  { key: 'coc', label: 'Screen circle of confusion', level: 20, min: 2, max: 100, step: 1, suffix: ' µm', digits: 0 },
] as const;

/** The opening state, as the analysis reads it. */
export const DEFAULTS: Record<string, number> = Object.fromEntries(SLIDERS.map((s) => [s.key, s.level]));

/** The buttons: label and the analysis action each calls. */
export const ACTIONS = [
  { label: 'Focus the screen', action: 'focusScreen' },
  { label: '2f–2f (1:1)', action: 'twoF' },
  { label: 'Lens: near focus', action: 'lensNear' },
  { label: 'Lens: far focus', action: 'lensFar' },
] as const;

export const LEGEND = [
  { label: 'rays from the tip', color: COLORS.tip, style: 'line' },
  { label: 'rays from the foot', color: COLORS.axis, style: 'line' },
  { label: 'principal rays', color: COLORS.construct, style: 'dashed' },
  { label: 'image / best focus', color: COLORS.image, style: 'line' },
] as const;

const consts = (o: Record<string, unknown>) => Object.entries(o).map(([k, v]) => `var ${k} = ${JSON.stringify(v)};`).join('\n') + '\n';

/** The analysis: no scene; data for the views; actions that set sliders (one undo step each). */
export const ANALYSIS_SRC = OPTICS_LIB + String.raw`
// ---- the optics model: settings in, diagnostics out ---------------------------
defineModel((inputs, ui) => {
  const now = () => Object.fromEntries(Object.keys(inputs).map((k) => [k, inputs[k]()]));
  const a = ui.derived(() => analyse(now()));      // once, for every output below
  const names = ['inputs', 'n', 'f_mm', 'chromatic_shift_mm', 'u_mm', 's_mm', 'v_mm', 'image', 'm', 'image_h_mm', 'best_screen_mm', 'focus_error_mm', 'N', 'N_working',
    'spot_um', 'geometric_um', 'airy_um', 'threshold_um', 'coc_um', 'dof_mm', 'dof_objects_mm', 'bessel_mm', 'min_separation_mm', 'marginal_deg', 'paraxial', 'in_focus', 'level', 'status', 'advice', 'notes', 'curve', 'bench'];
  return {
    outputs: Object.fromEntries(names.map((k) => [k, () => a()[k]])),
    actions: {
      // Put the screen where the image forms.
      focusScreen() {
        const b = a().bench;
        if (b.kind === 'real' && b.best <= RAIL_MM) return { set: { screen: b.best } };
      },
      // Unit magnification: lens at 2f, screen at 4f (both on the rail).
      twoF() {
        const f = a().bench.f;
        if (4 * f <= RAIL_MM) return { set: { lens: 2 * f, screen: 4 * f } };
      },
      // Keep object and screen; move the lens to one of the two positions that focus (Bessel).
      lensNear() {
        const b = a().bench.bessel;
        if (b.length) return { set: { lens: b[0] } };
      },
      lensFar() {
        const b = a().bench.bessel;
        if (b.length) return { set: { lens: b[1] } };
      },
    },
  };
});
`;

/** The 2D ray diagram: draws from the analysis, drags the lens and screen sliders. */
export const DIAGRAM_SRC = OPTICS_LIB + consts({ C: COLORS, VIEW: LAYOUT.diagram }) + String.raw`
// ---- the ray diagram -------------------------------------------------------------
// Clip a segment to a box [x0, y0, x1, y1] (Liang–Barsky); null when it misses.
function clip(x1, y1, x2, y2, b) {
  var t0 = 0, t1 = 1, dx = x2 - x1, dy = y2 - y1;
  var p = [-dx, dx, -dy, dy], q = [x1 - b[0], b[2] - x1, y1 - b[1], b[3] - y1];
  for (var k = 0; k < 4; k++) {
    if (p[k] === 0) { if (q[k] < 0) return null; continue; }
    var t = q[k] / p[k];
    if (p[k] < 0) { if (t > t1) return null; if (t > t0) t0 = t; } else { if (t < t0) return null; if (t < t1) t1 = t; }
  }
  return [x1 + t0 * dx, y1 + t0 * dy, x1 + t1 * dx, y1 + t1 * dy];
}

// Nearly all of it moves with the lens, so it is worked out in one piece; what stays the same is not drawn again.
defineModel((inputs, ui) => ({
  outputs: { px_per_mm: (VIEW.width - 100) / RAIL_MM, height_scale: 4 * RAIL_MM / (VIEW.width - 100) },
  scene: ui.items(() => draw({ a: inputs.a(), lens: inputs.lens(), screen: inputs.screen() }, ui)),
}));

function draw(inputs, ui) {
  var a = inputs.a, scene = [];
  var V = VIEW;
  scene.push(ui.rect({ key: 'panel', x: V.x, y: V.y, width: V.width, height: V.height, rx: 10, fill: '#ffffff', stroke: C.rule, strokeWidth: 1, inert: true }));
  if (!a || !a.bench) {
    scene.push(ui.text({ key: 'waiting', x: V.x + 20, y: V.y + 28, content: 'Waiting for the optics model…', fontSize: 14, fill: C.muted }));
    return scene;
  }
  var b = a.bench;
  var L = num(inputs.lens, b.lens), S = num(inputs.screen, b.screen), f = b.f, D = b.D, h = b.h;

  // Fixed scales, so a drag maps the same px to the same mm throughout: the rail spans the
  // panel; heights are exaggerated (said in the subtitle) or a 25 mm lens would be 27 px.
  var RX0 = V.x + 50, KX = (V.width - 100) / RAIL_MM, KY = 4;
  var AXIS = V.y + 255, TOP = V.y + 100, BOT = V.y + 404;
  var X = function (mm) { return RX0 + mm * KX; }, Y = function (mm) { return AXIS - mm * KY; };
  var BOX = [V.x + 8, TOP, V.x + V.width - 8, BOT];
  var fmt = ui.fmt;

  // Header: title, what is assumed, then the verdict and what to do about it.
  var title = 'Ray diagram';
  var tw = ui.measure(title, { fontSize: 16, fontWeight: 600 }).width;
  scene.push(ui.text({ key: 'title', x: V.x + 20, y: V.y + 26, content: title, fontSize: 16, fontWeight: 600, fill: C.ink }));
  scene.push(ui.text({ key: 'subtitle', x: V.x + 32 + tw, y: V.y + 26, fontSize: 12, fill: C.muted,
    content: 'paraxial thin lens · N-BK7 singlet · λ ' + fmt(b.lambda, 0) + ' nm (f ' + fmt(f, 2) + ' mm) · heights ×' + fmt(KY / KX, 1) }));
  var tone = a.level === 'ok' ? [C.ok, C.okBg] : a.level === 'adjust' ? [C.adjust, C.adjustBg] : [C.error, C.errorBg];
  scene.push(ui.rect({ key: 'banner', x: V.x + 16, y: V.y + 38, width: V.width - 32, height: 30, rx: 6, fill: tone[1], stroke: tone[0], strokeWidth: 1, inert: true }));
  var sw = ui.measure(a.status, { fontSize: 13, fontWeight: 600 }).width;
  scene.push(ui.text({ key: 'status', x: V.x + 28, y: V.y + 58, content: a.status, fontSize: 13, fontWeight: 600, fill: tone[0] }));
  scene.push(ui.text({ key: 'advice', x: V.x + 40 + sw, y: V.y + 58, content: a.advice, fontSize: 13, fill: C.ink }));

  // One line of numbers; the least important parts drop off if it would not fit.
  var parts = ['u ' + fmt(a.u_mm, 1) + ' mm', 'v ' + (a.v_mm === null ? '∞' : fmt(a.v_mm, 1) + ' mm'), 'm ' + (a.m === null ? '∞' : fmt(a.m, 2)),
    'f/' + fmt(a.N, 1) + (a.image === 'real' ? ' (working f/' + fmt(a.N_working, 1) + ')' : ''), 'Airy ' + fmt(a.airy_um, 1) + ' µm'];
  if (a.dof_mm !== null) parts.push('depth of focus ±' + fmt(a.dof_mm, 2) + ' mm');
  parts.push(a.bessel_mm.length ? 'lens focuses at ' + fmt(a.bessel_mm[0], 1) + ' / ' + fmt(a.bessel_mm[1], 1) + ' mm' : 'no lens position focuses (screen < 4f = ' + fmt(a.min_separation_mm, 0) + ' mm)');
  if (a.image === 'real' && a.dof_objects_mm[0] !== null) parts.push('sharp here: objects ' + fmt(a.dof_objects_mm[0], 1) + '–' + (a.dof_objects_mm[1] === null ? '∞' : fmt(a.dof_objects_mm[1], 1)) + ' mm');
  var line = parts.join('   ·   ');
  while (parts.length > 3 && ui.measure(line, { fontSize: 12 }).width > V.width - 40) { parts.pop(); line = parts.join('   ·   '); }
  scene.push(ui.text({ key: 'numbers', x: V.x + 20, y: V.y + 88, content: line, fontSize: 12, fill: C.ink }));

  // The bench: axis, rail and its ruler.
  scene.push(ui.line({ key: 'axis', x1: X(0) - 12, y1: AXIS, x2: X(RAIL_MM) + 12, y2: AXIS, stroke: C.rule, strokeWidth: 1, strokeDasharray: '8 4', inert: true }));
  scene.push(ui.rect({ key: 'rail', x: X(0) - 14, y: V.y + 410, width: (RAIL_MM * KX) + 28, height: 8, rx: 2, fill: C.rule, inert: true }));
  for (var t = 0; t <= RAIL_MM; t += 100) {
    scene.push(ui.line({ key: 'tick' + t, x1: X(t), y1: V.y + 418, x2: X(t), y2: V.y + 425, stroke: C.muted, strokeWidth: 1, inert: true }));
    scene.push(ui.text({ key: 'tickl' + t, x: X(t), y: V.y + 440, content: t === RAIL_MM ? t + ' mm' : String(t), fontSize: 11, fill: C.muted, textAnchor: 'middle' }));
  }

  // Focal points at this wavelength, and 2F (unit magnification).
  [['F', L - f, 1], ['F′', L + f, 1], ['2F', L - 2 * f, 0.55], ['2F′', L + 2 * f, 0.55]].forEach(function (p, k) {
    if (p[1] < 0 || p[1] > RAIL_MM) return;
    scene.push(ui.circle({ key: 'fp' + k, cx: X(p[1]), cy: AXIS, r: 3, fill: C.screen, opacity: p[2], inert: true }));
    scene.push(ui.text({ key: 'fpl' + k, x: X(p[1]), y: AXIS + 17, content: p[0], fontSize: 11, fill: C.screen, textAnchor: 'middle', opacity: p[2] }));
  });

  // Rays. A ray from (0, y0) meets the lens plane at yL, then travels to xEnd (or stops at
  // the screen). The screen is opaque: nothing is drawn past it.
  var seg = function (key, x1, y1, x2, y2, paint) {
    var c = clip(X(x1), Y(y1), X(x2), Y(y2), BOX);
    if (c) scene.push(ui.line(Object.assign({ key: key, x1: c[0], y1: c[1], x2: c[2], y2: c[3], inert: true }, paint)));
  };
  var past = S > L + 0.5;
  var stopAt = past ? S : RAIL_MM;
  var hits = { tip: [], axis: [] };
  var bundle = function (name, y0, ys, paint) {
    ys.forEach(function (yL, k) {
      if (!past) { seg(name + 'A' + k, 0, y0, S, y0 + (yL - y0) * S / L, paint); return; }   // the screen stops it first
      var yEnd = traceY(y0, L, yL, f, stopAt - L);
      seg(name + 'A' + k, 0, y0, L, yL, paint);
      seg(name + 'B' + k, L, yL, stopAt, yEnd, paint);
      hits[name].push(yEnd);
      if (b.kind === 'virtual' && name === 'tip') seg(name + 'V' + k, L, yL, L + b.v, b.m * h, { stroke: C.tip, strokeWidth: 1, strokeDasharray: '4 4', opacity: 0.45 });
    });
  };
  var fan = function (n) { var out = []; for (var k = 0; k < n; k++) out.push(-D / 2 + D * k / (n - 1)); return out; };
  bundle('axis', 0, fan(5).filter(function (y) { return Math.abs(y) > 1e-9; }), { stroke: C.axis, strokeWidth: 1.2, opacity: 0.55 });
  bundle('tip', h, fan(7), { stroke: C.tip, strokeWidth: 1.3, opacity: 0.85 });
  // Principal rays: parallel (through F′), chief (undeviated), focal (through F, then parallel).
  // Dashed: they are construction, and may pass outside the lens's rim.
  if (past) {
    var principal = [h, 0];
    if (Math.abs(L - f) > 1e-6) principal.push(-h * f / (L - f));
    principal.forEach(function (yL, k) {
      var paint = { stroke: C.construct, strokeWidth: 1, strokeDasharray: '6 4', opacity: 0.9 };
      seg('prA' + k, 0, h, L, yL, paint);
      seg('prB' + k, L, yL, S, traceY(h, L, yL, f, S - L), paint);
    });
  }

  // The lens plane (rim and beyond, for construction rays), the lens and its carrier.
  scene.push(ui.line({ key: 'lensPlane', x1: X(L), y1: TOP + 4, x2: X(L), y2: BOT - 4, stroke: C.lensEdge, strokeWidth: 1, strokeDasharray: '2 5', opacity: 0.45, inert: true }));
  var lensDrag = { axis: 'x', drives: ui.input('lens'), value: L, scale: 1 / KX, min: 20, max: 980,
    snap: b.bessel.concat(4 * f <= RAIL_MM ? [2 * f] : []) };
  var hh = (D / 2) * KY, w = 5, lx = X(L);
  scene.push(ui.path({ key: 'lens', x: lx, y: AXIS, d: 'M 0 ' + (-hh) + ' Q ' + (2 * w) + ' 0 0 ' + hh + ' Q ' + (-2 * w) + ' 0 0 ' + (-hh) + ' Z',
    fill: C.lens, opacity: 0.75, stroke: C.lensEdge, strokeWidth: 1.5, meta: { part: 'lens', mm: L }, drag: lensDrag }));
  scene.push(ui.rect({ key: 'lensCarrier', x: lx - 12, y: V.y + 402, width: 24, height: 24, rx: 5, fill: C.lens, stroke: C.lensEdge, strokeWidth: 1.5, meta: { part: 'lens', mm: L }, drag: lensDrag }));

  // The object: an upright arrow on a fixed carrier at rail 0.
  scene.push(ui.line({ key: 'objectStem', x1: X(0), y1: Y(0), x2: X(0), y2: Y(h) + 6, stroke: C.tip, strokeWidth: 3, inert: true }));
  scene.push(ui.polyline({ key: 'objectHead', points: [[X(0) - 6, Y(h) + 8], [X(0), Y(h)], [X(0) + 6, Y(h) + 8]], closed: true, fill: C.tip, inert: true }));
  scene.push(ui.rect({ key: 'objectCarrier', x: X(0) - 12, y: V.y + 402, width: 24, height: 24, rx: 5, fill: C.screen, inert: true }));

  // The screen card (60 mm tall) and its carrier, under the image and the spots.
  var screenDrag = { axis: 'x', drives: ui.input('screen'), value: S, scale: 1 / KX, min: 40, max: 1000,
    snap: b.kind === 'real' && b.best <= RAIL_MM ? [b.best] : [] };
  scene.push(ui.rect({ key: 'screen', x: X(S) - 3, y: Y(30), width: 6, height: 60 * KY, rx: 2, fill: '#f1f3f5', stroke: C.screen, strokeWidth: 1.5, meta: { part: 'screen', mm: S }, drag: screenDrag }));
  scene.push(ui.rect({ key: 'screenCarrier', x: X(S) - 12, y: V.y + 402, width: 24, height: 24, rx: 5, fill: '#f1f3f5', stroke: C.screen, strokeWidth: 1.5, meta: { part: 'screen', mm: S }, drag: screenDrag }));

  // The image: solid where light forms it (in the air before the card, or on it within the
  // depth of focus), dashed when the card stops the light first or when it is virtual.
  // Off the rail: a note at the edge it lies beyond.
  var labels = [{ key: 'objectLabel', x: X(0), y: Y(h) - 4, content: 'object ' + fmt(h, 1) + ' mm', fontSize: 12, fill: C.ink },
    { key: 'lensLabel', x: lx, y: AXIS - hh - 4, content: 'lens ' + fmt(b.D, 1) + ' mm', fontSize: 12, fill: C.lensEdge }];
  if (b.kind !== 'infinity' && b.m !== null) {
    var xi = L + b.v, yi = b.m * h;
    if (xi >= 0 && xi <= RAIL_MM) {
      var onScreen = b.inFocus, formed = b.kind === 'real' && past && (onScreen || xi <= S);
      var ip = { stroke: C.image, strokeWidth: 2.5, strokeDasharray: formed ? '' : '5 4' };
      seg('imageStem', xi, 0, xi, yi, ip);
      var stemBox = [X(xi) - 3, Math.max(Math.min(Y(0), Y(yi)), TOP), X(xi) + 3, Math.min(Math.max(Y(0), Y(yi)), BOT)];
      if (Y(yi) > TOP && Y(yi) < BOT) {
        var dir = yi < 0 ? -1 : 1;
        scene.push(ui.polyline({ key: 'imageHead', points: [[X(xi) - 6, Y(yi) + 8 * dir], [X(xi), Y(yi)], [X(xi) + 6, Y(yi) + 8 * dir]], closed: true, fill: C.image, inert: true }));
      }
      // Anchored at the arrow's tip, or where the field clips a tall image.
      labels.push({ key: 'imageLabel', x: X(xi), y: Math.min(Math.max(Y(yi) + (yi < 0 ? 14 : -4), TOP + 14), BOT - 4), fontSize: 12, fill: C.image,
        content: (b.kind === 'virtual' ? 'virtual image' : onScreen ? 'image on the screen' : formed ? 'image' : 'image (behind screen)') + ' ×' + fmt(b.m, 2) });
    } else if (xi < 0) {
      scene.push(ui.text({ key: 'imageNear', x: V.x + 20, y: TOP + 14, content: '← virtual image ' + fmt(-xi, 0) + ' mm behind the object (×' + fmt(b.m, 2) + ')', fontSize: 12, fill: C.image }));
    } else if (xi > RAIL_MM) {
      scene.push(ui.text({ key: 'imageFar', x: V.x + V.width - 20, y: AXIS - 10, content: 'image at ' + fmt(xi, 0) + ' mm →', fontSize: 12, fill: C.image, textAnchor: 'end' }));
    }
  }

  // The spots the two bundles make on the screen.
  ['tip', 'axis'].forEach(function (name) {
    var ys = hits[name];
    if (!ys.length) return;
    var y0 = Math.max(Math.min.apply(null, ys), -30), y1 = Math.min(Math.max.apply(null, ys), 30);
    if (y1 < y0) return;
    var mid = (y0 + y1) / 2, half = Math.max((y1 - y0) / 2, 0.5 / KY);   // at least 1 px, so a sharp spot shows
    scene.push(ui.line({ key: name + 'Spot', x1: X(S) + 6, y1: Y(mid + half), x2: X(S) + 6, y2: Y(mid - half), stroke: name === 'tip' ? C.tip : C.axis, strokeWidth: 4, inert: true }));
  });
  labels.push({ key: 'screenLabel', x: X(S), y: Y(30) - 4, content: 'screen', fontSize: 12, fill: C.screen });

  var avoid = [[X(S) - 4, Y(30), X(S) + 9, Y(-30)], [lx - 2 * w, AXIS - hh, lx + 2 * w, AXIS + hh], [X(0) - 7, Y(Math.max(h, 0)), X(0) + 7, Y(0)]];
  if (typeof stemBox !== 'undefined') avoid.push(stemBox);
  // Caveats, bottom right of the field; the labels keep clear of them too.
  (a.notes || []).forEach(function (note, k) {
    var nx = V.x + V.width - 20, ny = BOT - 8 - 16 * ((a.notes.length - 1) - k), nm = ui.measure(note, { fontSize: 11 });
    scene.push(ui.text({ key: 'note' + k, x: nx, y: ny, content: note, fontSize: 11, fill: C.error, textAnchor: 'end' }));
    avoid.push([nx - nm.width, ny - nm.ascent, nx, ny - nm.ascent + nm.height]);
  });
  scene.push.apply(scene, ui.labels(labels, { within: [V.x + 8, TOP, V.x + V.width - 8, BOT], avoid: avoid, gap: 4 }));

  return scene;
}
`;

/** The bench in 3D, true to scale (units: cm; y up; the optical axis along x, 10 cm above the rail). */
export const BENCH3D_SRC = OPTICS_LIB + consts({ C: COLORS }) + String.raw`
// ---- the bench in 3D -----------------------------------------------------------
defineModel((inputs, ui) => ({
  outputs: { units: 'cm', axis_height_cm: 10 },
  scene: ui.items(() => draw(inputs.b(), ui)),
}));

function draw(b, ui) {
  var scene = [];
  if (!b || typeof b.lens !== 'number') return scene;
  var cm = function (mm) { return mm / 10; };
  var AY = 10;                                  // optical axis height above the rail top (cm)
  var L = b.lens, S = b.screen, f = b.f, D = b.D, h = b.h;
  var P = function (x, y, z) { return [cm(x), AY + cm(y), cm(z)]; };
  var past = S > L + 0.5;

  // Rail and carriers.
  scene.push(ui.mesh3d({ key: 'rail', shape: 'box', pos: [cm(RAIL_MM) / 2, -0.75, 0], scale: [cm(RAIL_MM) + 4, 1.5, 4], color: '#adb5bd' }));
  [['obj', 0], ['lens', L], ['scr', S]].forEach(function (c) {
    scene.push(ui.mesh3d({ key: c[0] + 'Carrier', shape: 'box', pos: [cm(c[1]), 0.5, 0], scale: [4, 1, 5], color: '#495057' }));
  });
  // Lamp house and its diffuser, with the object arrow (the tip colour) printed on it.
  scene.push(ui.mesh3d({ key: 'lamp', shape: 'box', pos: [-2.6, AY, 0], scale: [4, 6, 6], color: '#343a40' }));
  scene.push(ui.mesh3d({ key: 'lampPost', shape: 'cylinder', pos: [-2.6, (AY - 3) / 2, 0], scale: [1.2, AY - 3, 1.2], color: '#868e96' }));
  scene.push(ui.mesh3d({ key: 'diffuser', shape: 'box', pos: [-0.5, AY, 0], scale: [0.2, 5, 5], color: '#fff3bf' }));
  scene.push(ui.mesh3d({ key: 'objectArrow', shape: 'box', pos: P(0, h / 2, 0), scale: [0.1, cm(h), 0.25], color: C.tip }));
  // The lens: N-BK7 glass, 5 mm thick, its axis turned onto the optical axis; post below the rim.
  scene.push(ui.mesh3d({ key: 'lens', shape: 'cylinder', pos: P(L, 0, 0), rot: [0, 0, Math.PI / 2], scale: [cm(D), 0.5, cm(D)], color: C.lens, glass: true }));
  var postTop = AY - cm(D) / 2 - 0.3;
  scene.push(ui.mesh3d({ key: 'lensPost', shape: 'cylinder', pos: [cm(L), (postTop + 1) / 2, 0], scale: [1.2, postTop - 1, 1.2], color: '#868e96' }));
  // The screen: an 80 mm white card.
  scene.push(ui.mesh3d({ key: 'screen', shape: 'box', pos: P(S, 0, 0), scale: [0.2, 8, 8], color: '#f8f9fa' }));
  scene.push(ui.mesh3d({ key: 'screenPost', shape: 'cylinder', pos: [cm(S), (AY - 4 + 1) / 2, 0], scale: [1.2, AY - 4 - 1, 1.2], color: '#868e96' }));

  // Ray cones: from the tip and from the foot, through a ring on the lens rim (and its
  // centre), to the screen (or the rail's end when the screen is not past the lens).
  var end = past ? S : RAIL_MM, ring = 12;
  var cone = function (name, y0, color) {
    for (var k = 0; k <= ring; k++) {
      var th = 2 * Math.PI * k / ring, r = k === ring ? 0 : D / 2;
      var yL = r * Math.sin(th), zL = r * Math.cos(th);
      if (!past) {                               // the card stops the light before the lens
        scene.push(ui.polyline3({ key: name + k, points: [P(0, y0, 0), P(S, y0 + (yL - y0) * S / L, zL * S / L)], color: color, opacity: 0.7 }));
        continue;
      }
      // y and z refract independently in a thin lens (paraxial): z's object height is 0.
      var s = end - L;
      scene.push(ui.polyline3({ key: name + k, points: [P(0, y0, 0), P(L, yL, zL), P(end, traceY(y0, L, yL, f, s), traceY(0, L, zL, f, s))], color: color, opacity: 0.7 }));
    }
  };
  cone('tipRay', h, C.tip);
  cone('axisRay', 0, C.axis);

  // What the screen catches: the image arrow, thick and faint when blurred, thin and solid
  // when sharp; and where best focus lies, if it is on the rail.
  if (past && b.kind !== 'infinity' && b.m !== null) {
    var s2 = S - L, yTip = traceY(h, L, 0, f, s2);                 // the chief ray's height: the blur's centre
    var blurCm = Math.max(cm(b.blur || 0), 0.03), sharp = Math.min(1, Math.max(0.2, b.threshold / Math.max(b.blur || 0, 1e-9)));
    var y0 = Math.max(Math.min(0, yTip), -40), y1 = Math.min(Math.max(0, yTip), 40);
    scene.push(ui.mesh3d({ key: 'caught', shape: 'box', pos: [cm(S) - 0.12, AY + cm((y0 + y1) / 2), 0], scale: [0.03, Math.max(cm(y1 - y0), 0.05) + blurCm, blurCm], color: C.tip, opacity: sharp }));
    scene.push(ui.mesh3d({ key: 'spot', shape: 'cylinder', pos: [cm(S) - 0.14, AY + cm(yTip), 0], rot: [0, 0, Math.PI / 2], scale: [blurCm, 0.02, blurCm], color: C.tip, opacity: sharp }));
  }
  if (b.kind === 'real' && b.best <= RAIL_MM) {
    scene.push(ui.mesh3d({ key: 'bestFocus', shape: 'sphere', pos: P(b.best, b.m * h, 0), scale: [0.3, 0.3, 0.3], color: C.image }));
  }
  return scene;
}
`;

export const SOURCES = { optics: ANALYSIS_SRC, diagram: DIAGRAM_SRC, bench3d: BENCH3D_SRC } as const;
/** The models' names in the document. */
export const MODEL_NAMES = { optics: 'optics', diagram: 'ray diagram', bench3d: 'bench 3d' } as const;
