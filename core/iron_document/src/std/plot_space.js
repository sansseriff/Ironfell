// Both plot kernels project SI values through the same scale as plot.component.js.
// The plain endpoints account for prefixed units and offsets.
function plotSpace(i, ui) {
  const textW = (t, fontSize) => (ui?.measure ? ui.measure(String(t), { fontSize }).width : String(t).length * fontSize * 0.58);
  const [x0, x1] = i.x, [y0, y1] = i.y;
  const ok = (n) => typeof n === 'number' && Number.isFinite(n);
  const xk = i.x_scale ?? 'linear', yk = i.y_scale ?? 'linear';
  // A scale: a value's place along its axis, from its magnitude in the
  // axis's unit (`x_plain`: the view's ends in it), and back. The shell's
  // own formulas, `$xT`/`$xTi`, must agree; the view's ends come in it.
  const scale = (k) => k === 'log' ? [Math.log10, (t) => Math.pow(10, t)]
    : k === 'symlog' ? [(m) => Math.sign(m) * Math.log10(1 + Math.abs(m)), (t) => Math.sign(t) * (Math.pow(10, Math.abs(t)) - 1)]
    : [(m) => m, (t) => t];
  const [Tx] = scale(xk), [Ty] = scale(yk);
  const [p0, p1] = i.x_plain ?? [x0, x1], [q0, q1] = i.y_plain ?? [y0, y1];
  const Px = (x) => p0 + ((x - x0) / (x1 - x0 || 1)) * (p1 - p0), Pxi = (p) => x0 + ((p - p0) / (p1 - p0 || 1)) * (x1 - x0);
  const Py = (y) => q0 + ((y - y0) / (y1 - y0 || 1)) * (q1 - q0), Pyi = (q) => y0 + ((q - q0) / (q1 - q0 || 1)) * (y1 - y0);
  const [t0, t1] = i.x_view ?? [Tx(p0), Tx(p1)], [s0, s1] = i.y_view ?? [Ty(q0), Ty(q1)];
  const X = (x) => (Tx(Px(x)) - t0) / (t1 - t0 || 1);
  const Y = (y) => (Ty(Py(y)) - s0) / (s1 - s0 || 1);
  const okX = (x) => ok(x) && ok(X(x)), okY = (y) => ok(y) && ok(Y(y));
  const r1 = (n) => Math.round(n * 10) / 10;
  const clamp = (n, a, b) => Math.max(a, Math.min(b, n));

  const view = (w, h) => ({ x0: t0, x1: t1, y0: s0, y1: s1, w, h });
  return { textW, ok, xk, yk, Tx, Ty, Pxi, Pyi, X, Y, okX, okY, r1, clamp, view };
}
