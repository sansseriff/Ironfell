// The cryogenic coax drag baseline (bitter-lesson mission M2, "See what
// recomputed during a drag"). Loads a disposable copy of the coax document
// (`IRON_NATIVE_COAX_FIXTURE`, injected as `__coaxFixture`) into the unsaved
// demo page, then for each condition (cutaway shown/hidden x clock
// playing/paused) drags the "Cable length" slider with webview pointer
// events (`IRON_NATIVE_JS_POINTER`), and records the webview model trace
// (`model_trace.ts`), the native tick trace (`drag_trace.rs`), the engine's
// `query_lags` and `timings`. Raw records go to `IRON_NATIVE_DRAG_TRACE_OUT`;
// `benchmarks/coax-drag/analyze.ts` summarises them. Nothing here is saved.
(async () => {
  const core = window.__TAURI__.core;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const frame = () => new Promise(r => requestAnimationFrame(() => r()));
  const now = () => performance.timeOrigin + performance.now();
  const config = Object.assign({ slider: '#2L', param: '#5', clock: '#P', embed: '#d', moves: 120, idleMs: 1000, quietMs: 2000, maxSettleMs: 20000,
    conditions: ['shown-playing', 'shown-paused', 'hidden-paused', 'hidden-playing'] }, window.__coaxConfig || {});
  const report = { checks: [], errors: [], warnings: [] };
  window.addEventListener('error', e => report.errors.push(e.message));
  window.addEventListener('unhandledrejection', e => report.errors.push(String(e.reason)));
  const warn = console.warn.bind(console);
  console.warn = (...a) => { report.warnings.push(a.map(String).join(' ').slice(0, 300)); warn(...a); };
  const check = (name, condition, detail) => { report.checks.push({ name, pass: !!condition, detail }); if (!condition) throw new Error(name + ': ' + JSON.stringify(detail)); };
  const timed = (p, ms = 30000) => Promise.race([p, sleep(ms).then(() => { throw new Error('request timed out'); })]);
  const trace = cmd => core.invoke('native_test', { action: 'drag_trace', report: { cmd } });
  const code = async src => { const r = await timed(__iron.code.run(src)); if (!r?.ok) throw new Error(JSON.stringify(r)); return r.returned; };
  const out = { config, startedAt: new Date().toISOString(), userAgent: navigator.userAgent, dpr: devicePixelRatio, conditions: [] };
  try {
    const ready = () => window.__iron && globalThis.__documentOpened && !document.querySelector('.loading');
    for (let i = 0; i < 300 && !ready(); i++) await sleep(100);
    check('shared workspace ready', ready());
    check('fixture injected', typeof window.__coaxFixture === 'string' && window.__coaxFixture.length > 1000, (window.__coaxFixture || '').length);
    check('model trace available', !!window.__ironModelTrace);
    await trace('stop');
    const loaded = await timed(__iron.load(window.__coaxFixture));
    out.load = loaded;
    await sleep(1500);
    const saved = JSON.parse(await timed(__iron.save()));
    check('coax document loaded', saved.facets?.query?.['#B'] && saved.facets?.name?.[config.slider]?.text?.includes('Cable length'), { loaded, schema: saved.schema });
    // The demo's dock: bring its Main view (the loaded document's first page) to the front.
    await core.invoke('native_test', { action: 'size', report: { w: 1600, h: 1000 } });
    await sleep(500);
    window.__dock?.getPanel('viewer')?.api.setActive();
    let camera = { ok: false };
    for (let i = 0; i < 100 && !(camera.ok && document.querySelector('[data-panel-id="viewer"]')); i++) {
      await sleep(100);
      camera = await timed(__iron.rawDocumentCall('view_camera', ['viewer']));
    }
    out.panels = [...document.querySelectorAll('[data-panel-id]')].map(e => ({ id: e.dataset.panelId, rect: e.getBoundingClientRect().toJSON() }));
    out.tabs = (window.__dock?.panels ?? []).map(p => ({ id: p.id, title: p.title, active: p.api.isActive, visible: p.api.isVisible }));
    check('viewer shows the main page', camera.ok && camera.composition === '#1', { camera, panels: out.panels, tabs: out.tabs });
    const panel = document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect();
    const canvas = document.getElementById('engine-canvas');
    canvas.setPointerCapture = () => {}; // synthetic pointers have no capture to take
    const pointerAt = (type, p, button, buttons) => canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, pointerType: 'mouse', isPrimary: true, button, buttons, clientX: p.x, clientY: p.y }));
    const toClient = (x, y) => ({ x: panel.x + panel.width / 2 + (x - camera.x) * camera.zoom, y: panel.y + panel.height / 2 + (y - camera.y) * camera.zoom });
    const slider = saved.facets.transform2d[config.slider], size = saved.facets.size[config.slider];
    // Pan (middle drag) so the slider's track sits in the middle of the view.
    const centre = { x: panel.x + panel.width / 2, y: panel.y + panel.height / 2 };
    const target = toClient(slider.x + size.w / 2, slider.y + size.h / 2);
    const inside = p => p.x > panel.x + 20 && p.x < panel.right - 20 && p.y > panel.y + 20 && p.y < panel.bottom - 20;
    if (!inside(toClient(slider.x, slider.y)) || !inside(toClient(slider.x + size.w, slider.y + size.h))) {
      const dx = centre.x - target.x, dy = centre.y - target.y;
      pointerAt('pointermove', centre, 0, 0); await frame();
      pointerAt('pointerdown', centre, 1, 4); await frame();
      for (let i = 1; i <= 20; i++) { pointerAt('pointermove', { x: centre.x + dx * i / 20, y: centre.y + dy * i / 20 }, 1, 4); await frame(); }
      pointerAt('pointerup', { x: centre.x + dx, y: centre.y + dy }, 1, 0); await sleep(300);
      camera = await timed(__iron.rawDocumentCall('view_camera', ['viewer']));
    }
    out.camera = camera;
    out.viewerRect = panel.toJSON();
    check('slider track in the view', inside(toClient(slider.x, slider.y)) && inside(toClient(slider.x + size.w, slider.y + size.h)), { camera, panel: out.viewerRect, slider, size });
    const initial = saved.facets.let[config.param].value;
    const valueOf = async () => JSON.parse(await timed(__iron.save())).facets.let[config.param].value;
    const pointer = (type, p, buttons) => canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, pointerType: 'mouse', isPrimary: true, button: 0, buttons, clientX: p.x, clientY: p.y }));
    const clockSync = async () => {
      let best = null;
      for (let i = 0; i < 9; i++) {
        const t0 = now(); const { now: native } = await trace('clock'); const t1 = now();
        if (!best || t1 - t0 < best.rttMs) best = { rttMs: t1 - t0, offsetMs: native - (t0 + t1) / 2 };
      }
      return best;
    };
    const setCondition = async (name) => {
      const [cut, clock] = name.split('-');
      const doc = JSON.parse(await timed(__iron.save()));
      const embedAlive = doc.nodes[config.embed] && doc.nodes[config.embed].tombstoned == null;
      const playing = doc.facets.let[config.clock].value === true;
      const steps = [];
      if (cut === 'hidden' && embedAlive) steps.push(`tx.delete(${JSON.stringify(config.embed)});`);
      if (cut === 'shown' && !embedAlive) throw new Error('cutaway already hidden: order shown conditions first');
      if ((clock === 'playing') !== playing) steps.push(`tx.setParam(${JSON.stringify(config.clock)}, ${clock === 'playing'});`);
      if (steps.length) await code(`const tx = await iron.tx(); ${steps.join(' ')} const r = await tx.commit('coax baseline: ${name}'); if (!r.ok) throw new Error(JSON.stringify(r.errors)); return true;`);
      const after = JSON.parse(await timed(__iron.save()));
      const state = { embedAlive: !!after.nodes[config.embed] && after.nodes[config.embed].tombstoned == null, playing: after.facets.let[config.clock].value };
      check(`${name}: condition applied`, state.embedAlive === (cut === 'shown') && state.playing === (clock === 'playing'), state);
      return state;
    };
    for (const name of config.conditions) {
      const state = await setCondition(name);
      out.initial = initial;
      await sleep(2500);
      // A fixed start: the slider back at its fixture value, then settle.
      await code(`const tx = await iron.tx(); tx.setParam(${JSON.stringify(config.param)}, ${initial}); await tx.commit('coax baseline: reset'); return true;`);
      await sleep(2500);
      await __iron.command({ op: 'timings', reset: true });
      await __iron.command({ op: 'query_lags' });
      const sync = await clockSync();
      await trace('start');
      __ironModelTrace.start();
      const marks = { idleStart: now() };
      await sleep(config.idleMs);
      const before = await valueOf();
      const y = slider.y + size.h / 2, x0 = slider.x + size.w * 0.2, x1 = slider.x + size.w * 0.8;
      const moves = [];
      pointer('pointermove', toClient(x0, y), 0); await frame();
      marks.down = now(); pointer('pointerdown', toClient(x0, y), 1); await frame();
      for (let i = 1; i <= config.moves; i++) {
        const p = toClient(x0 + (x1 - x0) * i / config.moves, y);
        moves.push({ t: now(), i, docX: x0 + (x1 - x0) * i / config.moves });
        pointer('pointermove', p, 1);
        await frame();
      }
      await frame();
      marks.up = now(); pointer('pointerup', toClient(x1, y), 0);
      // Settle: no answer from a physics-driven model for quietMs (the clock's
      // signal model answers every frame while playing, so it is not counted).
      const events = [];
      let lastAnswer = now();
      const deadline = now() + config.maxSettleMs;
      while (now() < deadline) {
        await sleep(100);
        for (const e of __ironModelTrace.take()) {
          events.push(e);
          if ((e.k === 'answer' || e.k === 'request') && e.node !== '#Q') lastAnswer = e.t;
        }
        if (now() - lastAnswer > config.quietMs) break;
      }
      marks.settled = now();
      marks.settledByQuiet = now() < deadline;
      __ironModelTrace.stop();
      events.push(...__ironModelTrace.take());
      await sleep(300); // glass times arrive a few frames late
      await trace('stop');
      const native = await trace('take');
      const after = await valueOf();
      const lags = await __iron.command({ op: 'query_lags' });
      const timings = await __iron.command({ op: 'timings', reset: true });
      const live = await __iron.rawDocumentCall('settled', [[]]);
      out.conditions.push({ name, state, live, sync, marks, moves, before, after, events, native: native.ticks, lags, timings });
      check(`${name}: drag moved the slider`, after !== before, { before, after });
    }
    check('no page errors', report.errors.length === 0, report.errors);
  } catch (e) { report.failure = String(e && e.stack || e); }
  out.report = report;
  try { await core.invoke('native_test', { action: 'dump', report: out }); } catch (e) { report.failure = (report.failure || '') + ' dump: ' + e; }
  await core.invoke('native_test', { action: 'report', report: { checks: report.checks, failure: report.failure, errors: report.errors, warnings: report.warnings.slice(0, 20) } });
  await core.invoke('native_test', { action: 'close' });
})();
