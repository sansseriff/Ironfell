// The demo's live models in the native app (IRON_NATIVE_SCRIPT=src-native/test/live.js, IRON_NATIVE_JS_POINTER=1, IRON_NATIVE_DRAG_TRACE=1): a drag on each page
// leaves what a freshly loaded document shows, and undo what was there before; the models answer within the frame that
// asked; a hidden page rests; the simulation has its clock; one model that never ends is stopped and the rest go on.
(async () => {
  const core = window.__TAURI__.core, sleep = (ms) => new Promise((r) => setTimeout(r, ms)), frame = () => new Promise((r) => requestAnimationFrame(() => r()));
  const report = { checks: [], pages: {}, errors: [] };
  const check = (name, pass, detail) => { report.checks.push({ name, pass: !!pass, ...(pass ? {} : { detail }) }); tell('phase', { name, pass: !!pass, at: Math.round(performance.now()) }); };
  const tell = (action, r) => core.invoke('native_test', { action, report: r });
  window.addEventListener('error', (e) => report.errors.push(e.message));
  window.addEventListener('unhandledrejection', (e) => report.errors.push(String(e.reason)));
  // As live-models.mjs drags them.
  const PAGES = [['achromatic doublet', [364, 232], [376, 232]], ['heatsink', [1197, 236], [1330, 236]], ['cantilever beam', [1405, 360], [1250, 360]], ['low-pass filter', [568, 150], [650, 150]], ['solar + battery', [648, 402], [648, 340]]];
  const finish = async () => {
    report.passed = report.checks.filter((c) => c.pass).length;
    report.checks = report.checks.filter((c) => !c.pass);
    await tell('report', report);
    await tell('close');
  };
  setTimeout(() => { report.failure = 'it did not end in 50 s'; finish(); }, 50_000);
  // macOS draws no covered window, and a real press is not this script's.
  document.addEventListener('visibilitychange', () => { if (document.hidden) { report.failure = 'the window was covered: run it again'; finish(); } });
  window.addEventListener('pointerdown', (e) => { if (e.isTrusted) report.failure = 'somebody pressed in the window: run it again'; }, true);
  try {
    for (let i = 0; i < 200 && !(globalThis.__documentOpened && window.__dock?.panels.length); i++) await sleep(50);
    await tell('size', { w: 1600, h: 1000 });
    await sleep(1200);
    __dock.getPanel('tour')?.api.close();
    const doc = JSON.parse(await __iron.save()), canvas = document.getElementById('engine-canvas');
    canvas.setPointerCapture = () => {};
    const source = (name) => Object.keys(doc.nodes).find((k) => doc.nodes[k].ty === 'composition' && doc.facets.name[k]?.text === name);
    const tab = (name) => __dock.panels.find((p) => p.params?.spec?.source === source(name));
    const settled = async () => { for (let i = 0; i < 60; i++) { await sleep(60); if ((await __iron.command({ op: 'frame_stats' })).settled) return; } };
    // The simulation never settles.
    const SIM = 'ising model', show = async (name) => { tab(name).api.setActive(); await sleep(400); if (name !== SIM) await settled(); };
    const picture = async (name) => {
      const s = await __iron.command({ op: 'picture', source: source(name), region: [0, 0, 1600, 1000], density: 0.9, panel: null });
      if (!s.ok) throw Error(`${name}: ${s.error}`);
      for (;;) { const r = await __iron.command({ op: 'picture_poll', ticket: s.ticket, cancel: false }); if (!r.pending) return r.image?.data ?? String(r.error); await sleep(20); }
    };
    const pointer = (type, [x, y], buttons, more) => canvas.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, pointerType: 'mouse', isPrimary: true, button: 0, buttons, clientX: x, clientY: y, ...more }));
    const place = async (name) => {
      const id = tab(name).id, b = document.querySelector(`[data-panel-id="${id}"]`).getBoundingClientRect(), c = await __iron.command({ op: 'view_camera', panel: id });
      return ([x, y]) => [b.x + b.width / 2 + (x - c.x) * c.zoom, b.y + b.height / 2 + (y - c.y) * c.zoom];
    };
    const press = async (at, p) => { pointer('pointermove', at(p), 0); await frame(); pointer('pointerdown', at(p), 1); await frame(); pointer('pointerup', at(p), 0); await sleep(60); };
    const undo = async (more) => { for (const t of ['keydown', 'keyup']) window.dispatchEvent(new KeyboardEvent(t, { key: 'z', code: 'KeyZ', metaKey: true, bubbles: true, ...more })); await sleep(100); await settled(); };
    const work = async () => (await __iron.command({ op: 'frame_stats' })).work;

    for (const [name, from, to] of PAGES) {
      await show(name);
      const at = await place(name), rest = await picture(name), steps = 90;
      pointer('pointermove', at(from), 0); await frame();
      pointer('pointerdown', at(from), 1); await frame();
      const was = await work(), answers = await tell('models');
      await tell('drag_trace', { cmd: 'start' });
      for (let i = 1; i <= steps; i++) {
        const u = (1 - Math.cos((i / steps) * 3 * Math.PI)) / 2;
        pointer('pointermove', at([from[0] + (to[0] - from[0]) * u, from[1] + (to[1] - from[1]) * u]), 1);
        await frame();
      }
      const now = await work(), then = await tell('models');
      await tell('drag_trace', { cmd: 'stop' });
      const ms = (await tell('drag_trace', { cmd: 'take' })).ticks.filter((t) => t.rendered).map((t) => t.frameEnd - t.start).sort((a, b) => a - b), frames = now.presents - was.presents;
      report.pages[name] = { frames, tick: +ms[ms.length >> 1]?.toFixed(2), slow: +ms[Math.floor(ms.length * 0.95)]?.toFixed(2), models: +((now.model_collect_ms - was.model_collect_ms) / frames).toFixed(2), inTime: then.inTime - answers.inTime, late: then.late - answers.late };
      pointer('pointerup', at(to), 0); pointer('pointermove', at([8, 8]), 0);
      await settled();
      const dropped = await picture(name);
      check(`${name}: the drag did something`, dropped !== rest);
      check(`${name}: undone, it is as it was`, (await undo(), await picture(name)) === rest);
      await undo({ shiftKey: true });
      check(`${name}: redone, as it was let go`, (await picture(name)) === dropped);
      await __iron.load(await __iron.save()); await sleep(300); await settled();
      check(`${name}: and a fresh document shows the same`, (await picture(name)) === dropped);
    }

    await show(SIM);
    const at = await place(SIM), one = await picture(SIM);
    await sleep(300);
    check('the simulation runs by itself', one !== (await picture(SIM)));
    await press(at, [861, 292]); await settled();
    const paused = await picture(SIM);
    await sleep(300);
    check('and pauses', paused === (await picture(SIM)));
    await press(at, [1348, 292]); await settled();
    check('a button works while it is paused', (await picture(SIM)) !== paused);
    await press(at, [861, 292]); await sleep(200);
    await show('heatsink');
    const asks = (await work()).asks;
    await sleep(700);
    check('hidden, it is given no time', (await work()).asks === asks);

    await show(PAGES[0][0]);
    const before = await picture(PAGES[0][0]), d = JSON.parse(await __iron.save()), q = d.facets.query['#84'], begins = 'const s = [], [x, y, w, h]';
    if (!q.source.includes(begins)) throw new Error('#84 begins otherwise');
    q.source = q.source.replace(begins, "const spin = ui.derived(() => { while (rx().efl > 105); return ''; });\n  const s = [ui.text({ key: 'spin', x: 800, y: 500, content: spin })], [x, y, w, h]");
    const R1 = d.facets.let['#7Q'].value;
    await __iron.load(JSON.stringify(d)); await sleep(300); await settled();
    check('a model with a loop in it draws while the loop ends', (await picture(PAGES[0][0])) === before);
    await __iron.edit('<edit><set id="#7Q" value="90"/></edit>'); await sleep(1500);
    const models = (await __iron.code.run('return (await iron.index()).codeModels')).returned.filter((m) => m.composition === source(PAGES[0][0]) && m.error);
    check('one that never ends is stopped, and says so', models.length === 1 && /ran longer than/.test(models[0].error), models);
    check('and the rest go on', (await picture(PAGES[0][0])) !== before);
    await __iron.edit(`<edit><set id="#7Q" value="${R1}"/></edit>`); await sleep(500); await settled();
    check('and it comes back', (await picture(PAGES[0][0])) === before);
    check('no page errors', !report.errors.length, report.errors);
  } catch (e) { report.failure = `${e} ${e?.stack}`; }
  await finish();
})();
