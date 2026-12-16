// Window resize (IRON_NATIVE_RESIZE_TEST, on the unsaved demo): sweep the
// window through a size per frame for ~1.5 s, as a person's drag does. The
// runner counts, between the 'sweep start' and 'sweep end' marks, the
// IRON_PANEL_VIEWPORT lines (view positions the engine received) and the
// IRON_SURFACE_RESIZE lines (the surface resizing itself).
(async () => {
  const core = window.__TAURI__.core;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const frame = () => new Promise(r => requestAnimationFrame(r));
  const report = { checks: [], errors: [], metrics: {} };
  const check = (name, pass, detail) => report.checks.push({ name, pass: !!pass, detail });
  try {
    for (let i = 0; i < 300 && !(window.__iron && document.querySelector('.view-strip')); i++) await sleep(100);
    await sleep(2500);
    // The host prints IRON_PANEL_VIEWPORT per view position it receives;
    // the runner counts those between the two IRON_NATIVE_TEST marks.
    const invoke = core.invoke;
    await invoke('native_test', { action: 'report', report: { mark: 'sweep start' } });
    const steps = 90;
    const t0 = performance.now();
    for (let i = 0; i <= steps; i++) {
      const t = i / steps, k = Math.sin(t * Math.PI);
      await invoke('native_test', { action: 'size', report: { w: Math.round(1280 - 320 * k), h: Math.round(850 - 160 * k) } });
      await frame();
    }
    const seconds = (performance.now() - t0) / 1000;
    await sleep(500);
    await invoke('native_test', { action: 'report', report: { mark: 'sweep end', seconds: +seconds.toFixed(2), steps } });
  } catch (e) {
    report.errors.push(String(e));
  }
  if (report.errors.length) await core.invoke('native_test', { action: 'report', report });
  await core.invoke('native_test', { action: 'close' });
})();
