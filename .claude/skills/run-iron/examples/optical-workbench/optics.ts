/**
 * The optical workbench's physics, as plain JavaScript source: code models take no
 * imports, so each model's source starts with this library (models.ts), and the tests
 * evaluate the very same text (`loadOptics`). Nothing here draws.
 *
 * Conventions: lengths in mm along a 1 m rail; the object's foot sits on the axis at
 * rail 0, the lens at `lens`, the screen at `screen`. Real-is-positive Gaussian thin
 * lens: u > 0 is the object distance, v > 0 a real image right of the lens, v < 0 a
 * virtual one on the object side; 1/u + 1/v = 1/f, m = -v/u. Heights are mm above the
 * axis. Wavelengths in nm.
 */

export const OPTICS_LIB = String.raw`// ---- optics: paraxial thin lens on a 1 m rail (mm, nm) ----------------------
var RAIL_MM = 1000;
var LAMBDA_D_NM = 587.56;          // helium d-line: catalogue focal lengths are quoted here
var PARAXIAL_LIMIT_RAD = 0.1;      // marginal-ray angle past which a singlet's aberrations dominate

function num(x, d) { return typeof x === 'number' && Number.isFinite(x) ? x : d; }
function round(x, digits) { if (!Number.isFinite(x)) return null; var k = Math.pow(10, digits); return Math.round(x * k) / k; }

// N-BK7 refractive index, SCHOTT Sellmeier coefficients (lambda in um inside).
function nBK7(lambda_nm) {
  var L2 = Math.pow(lambda_nm / 1000, 2);
  return Math.sqrt(1 + 1.03961212 * L2 / (L2 - 0.00600069867) + 0.231792344 * L2 / (L2 - 0.0200179144) + 1.01046945 * L2 / (L2 - 103.560653));
}
// A thin lens's power scales with (n - 1): the focal length at lambda of a lens sold as f_d.
function focalAt(f_d, lambda_nm) { return f_d * (nBK7(LAMBDA_D_NM) - 1) / (nBK7(lambda_nm) - 1); }

// 1/u + 1/v = 1/f. Infinity when the object sits at the front focal point.
function imageDistance(u, f) { var p = 1 / f - 1 / u; return Math.abs(p) < 1e-12 ? Infinity : 1 / p; }
// The same law read the other way: the object distance that images at v.
function objectDistance(v, f) { var p = 1 / f - 1 / v; return Math.abs(p) < 1e-12 ? Infinity : 1 / p; }
function magnification(u, v) { return Number.isFinite(v) ? -v / u : Infinity; }

// A meridional ray from the object point at height h, through the lens plane at height yL:
// its slope after the lens, and its height a distance s past the lens.
function slopeAfter(h, u, yL, f) { return (yL - h) / u - yL / f; }
function traceY(h, u, yL, f, s) { return yL + slopeAfter(h, u, yL, f) * s; }

// Geometric blur: the cone from a clear aperture D toward the image at v, cut s past the
// lens. Covers real (v > 0), virtual (v < 0: a diverging cone) and v = Infinity (D).
function geometricBlur(D, v, s) { return Number.isFinite(v) ? D * Math.abs(1 - s / v) : D; }
// Airy disc diameter to the first dark ring: 2.44 lambda N for a cone of length s.
function airyDiameter(lambda_nm, s, D) { return 2.44 * lambda_nm * 1e-6 * Math.abs(s) / D; }
// Sharp means the blur is within the screen's circle of confusion, or within sqrt(2) Airy
// discs when diffraction is the larger (geometric part no bigger than the Airy disc, close to
// Rayleigh's quarter-wave depth of focus, +-2 lambda N^2).
function sharpThreshold(coc, airy) { return Math.max(coc, Math.SQRT2 * airy); }
// Half-width of the screen positions around v where hypot(geometric, airy) stays sharp.
function depthOfFocus(D, v, coc, airy) {
  var T = sharpThreshold(coc, airy);
  return (Math.abs(v) / D) * Math.sqrt(Math.max(T * T - airy * airy, 0));
}
// Bessel's method: for an object-to-screen separation L >= 4f, the two lens positions
// (distances from the object) that focus the object on the screen; u1 * u2 = L f.
function besselPositions(L, f) {
  if (!(L > 0) || !(f > 0) || L < 4 * f) return [];
  var r = Math.sqrt(L * L - 4 * L * f);
  return [(L - r) / 2, (L + r) / 2];
}
// Depth of field: the object distances whose geometric blur on a screen s past the lens
// stays within allow. near <= far; far is Infinity past the hyperfocal case.
function objectRange(f, D, s, allow) {
  if (!(s > 0) || !(allow > 0)) return { near: null, far: null };
  var k = allow / D;
  var vIn = s / (1 + k), vOut = k < 1 ? s / (1 - k) : Infinity;
  var far = vIn > f ? objectDistance(vIn, f) : Infinity;
  var near = Number.isFinite(vOut) ? (vOut > f ? objectDistance(vOut, f) : Infinity) : f;
  return { near: near, far: far };
}

// Everything the views and readouts show, from the bench's settings.
// i: { lens, screen, f (mm at 587.6 nm), D (mm), h (mm), lambda (nm), coc (um) }.
function analyse(i) {
  var lens = num(i.lens, 300), screen = num(i.screen, 480), fd = Math.max(num(i.f, 100), 1);
  var D = Math.max(num(i.D, 25.4), 0.5), h = num(i.h, 12), lam = num(i.lambda, 550);
  var coc = Math.max(num(i.coc, 20), 0.1) / 1000;
  var n = nBK7(lam), f = focalAt(fd, lam);
  var u = lens, s = screen - lens;
  var v = imageDistance(u, f);
  var kind = !Number.isFinite(v) ? 'infinity' : v > 0 ? 'real' : 'virtual';
  var m = magnification(u, v);
  var best = kind === 'real' ? lens + v : null;
  var onRail = best !== null && best <= RAIL_MM;
  var past = s > 0.5;                                     // the screen is past the lens
  var geo = past ? geometricBlur(D, v, s) : null;
  // Diffraction of the converging cone, set by the working f-number v / D (s / D otherwise).
  var airy = airyDiameter(lam, kind === 'real' ? v : s, D);
  var blur = past ? Math.hypot(geo, airy) : null;
  var T = sharpThreshold(coc, airy);
  var dof = kind === 'real' ? depthOfFocus(D, v, coc, airy) : null;
  var err = best !== null && past ? screen - best : null;
  var inFocus = kind === 'real' && past && blur <= T * (1 + 1e-9);
  var N = f / D, Nw = kind === 'real' ? v / D : N;
  var bessel = besselPositions(screen, f);
  var dofObj = past ? objectRange(f, D, s, Math.sqrt(Math.max(T * T - airy * airy, 0))) : { near: null, far: null };
  var marginal = Math.max(Math.atan(D / 2 / u), kind === 'real' ? Math.atan(D / 2 / v) : 0);
  var paraxial = marginal <= PARAXIAL_LIMIT_RAD;
  var fmt = function (x, d) { return Number.isFinite(x) ? x.toFixed(d) : '-'; };

  var level, status, advice;
  if (!past) {
    level = 'error'; status = 'Screen is not past the lens';
    advice = 'Slide the screen beyond the lens at ' + fmt(lens, 1) + ' mm.';
  } else if (kind === 'infinity') {
    level = 'error'; status = 'Image at infinity';
    advice = 'The object sits at the front focal point: move the lens away from it.';
  } else if (kind === 'virtual') {
    level = 'error'; status = 'Virtual image: no image on a screen';
    advice = 'Object inside the focal length (u ' + fmt(u, 0) + ' < f ' + fmt(f, 0) + ' mm): move the lens past ' + fmt(f, 0) + ' mm.';
  } else if (!onRail) {
    level = 'error'; status = 'Image past the rail end at ' + fmt(best, 0) + ' mm';
    advice = bessel.length ? 'Try the lens at ' + fmt(bessel[0], 1) + ' or ' + fmt(bessel[1], 1) + ' mm.' : 'Move the lens further from the object, or use a shorter focal length.';
  } else if (inFocus) {
    level = 'ok'; status = 'In focus';
    advice = 'Spot ' + fmt(blur * 1000, 1) + ' µm; the screen may move ±' + fmt(dof, 2) + ' mm and stay sharp.';
  } else {
    level = 'adjust'; status = 'Out of focus by ' + fmt(Math.abs(err), 2) + ' mm';
    advice = 'Move the screen ' + fmt(Math.abs(err), 2) + ' mm ' + (err > 0 ? 'toward' : 'away from') + ' the lens (to ' + fmt(best, 1) + ' mm).';
  }
  var notes = [];
  if (!paraxial) notes.push('Fast cone (' + fmt(marginal * 180 / Math.PI, 1) + '°): a real singlet\'s spherical aberration will exceed this paraxial blur.');
  if (kind === 'real' && T > coc * (1 + 1e-9)) notes.push('Diffraction-limited: the Airy disc (' + fmt(airy * 1000, 1) + ' µm) is larger than the ' + fmt(coc * 1000, 0) + ' µm circle of confusion.');

  // Through-focus: blur against screen position, around best focus (or along the rail).
  var lo, hi;
  if (kind === 'real') {
    var pad = Math.max(3 * dof, 0.25 * Math.abs(screen - best), 1);
    lo = Math.min(best, past ? screen : best) - pad; hi = Math.max(best, past ? screen : best) + pad;
  } else { lo = lens + 1; hi = RAIL_MM; }
  lo = Math.max(lo, lens + 0.5);
  if (hi <= lo) hi = lo + 1;
  var zs = [], blurs = [], airys = [];
  for (var k = 0; k <= 120; k++) {
    var z = lo + (hi - lo) * k / 120, sz = z - lens;
    var az = airyDiameter(lam, kind === 'real' ? v : sz, D);
    zs.push(round(z, 3)); airys.push(round(az * 1000, 3)); blurs.push(round(Math.hypot(geometricBlur(D, v, sz), az) * 1000, 3));
  }

  return {
    inputs: { lens: lens, screen: screen, f: fd, D: D, h: h, lambda: lam, coc: coc * 1000 },
    n: round(n, 5), f_mm: round(f, 3), chromatic_shift_mm: round(f - fd, 3),
    u_mm: round(u, 2), s_mm: round(s, 2), v_mm: round(v, 1), image: kind,
    m: round(m, 3), image_h_mm: round(m * h, 2),
    best_screen_mm: round(best, 2), focus_error_mm: round(err, 2),
    N: round(N, 1), N_working: round(Nw, 1),
    spot_um: round(blur === null ? NaN : blur * 1000, 1), geometric_um: round(geo === null ? NaN : geo * 1000, 1),
    airy_um: round(airy * 1000, 2), threshold_um: round(T * 1000, 1), coc_um: round(coc * 1000, 1),
    dof_mm: round(dof === null ? NaN : dof, 3),
    dof_objects_mm: [round(num(dofObj.near, NaN), 1), round(num(dofObj.far, NaN), 1)],
    bessel_mm: bessel.map(function (x) { return round(x, 2); }), min_separation_mm: round(4 * f, 1),
    marginal_deg: round(marginal * 180 / Math.PI, 2), paraxial: paraxial,
    in_focus: inFocus, level: level, status: status, advice: advice, notes: notes,
    curve: { z: zs, blur_um: blurs, airy_um: airys },
    // Unrounded geometry for the drawings.
    bench: { lens: lens, screen: screen, f: f, D: D, h: h, lambda: lam, v: Number.isFinite(v) ? v : null, kind: kind,
      m: Number.isFinite(m) ? m : null, best: best, blur: blur, threshold: T, inFocus: inFocus, bessel: bessel },
  };
}
// ---- end optics ---------------------------------------------------------------
`;

/** The library's functions, evaluated from the same text the models carry. */
export function loadOptics(): Record<string, any> {
  const names = ['RAIL_MM', 'LAMBDA_D_NM', 'PARAXIAL_LIMIT_RAD', 'nBK7', 'focalAt', 'imageDistance', 'objectDistance', 'magnification', 'slopeAfter', 'traceY',
    'geometricBlur', 'airyDiameter', 'sharpThreshold', 'depthOfFocus', 'besselPositions', 'objectRange', 'analyse'];
  return new Function(`"use strict";\n${OPTICS_LIB}\nreturn { ${names.join(', ')} };`)();
}
