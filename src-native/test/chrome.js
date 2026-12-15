// The window's own top row (IRON_NATIVE_CHROME_TEST, on the unsaved demo):
// no title bar, the traffic lights' corner kept clear by whatever reaches it,
// and the window commands the top row uses allowed by the capability
// (src-native/capabilities/default.json).
(async () => {
  const core = window.__TAURI__.core;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const report = { checks: [], errors: [] };
  const check = (name, pass, detail) => report.checks.push({ name, pass: !!pass, detail });
  const root = document.documentElement;
  try {
    for (let i = 0; i < 300 && !(window.__iron && document.querySelector('.view-strip')); i++) await sleep(100);
    await sleep(2500);
    check('platform is mac', root.dataset.chrome === 'mac', root.dataset.chrome);
    check('HTML starts at the window top (no title bar)', window.innerHeight >= 840, { innerHeight: window.innerHeight });
    const strip = document.querySelector('.view-strip');
    const firstIcon = strip?.querySelector('button')?.getBoundingClientRect();
    check('rail starts below the traffic lights', firstIcon && firstIcon.top >= 36, firstIcon && { top: firstIcon.top });
    // The left pane's header row: its first control clears the 80 px corner.
    const rows = [...document.querySelectorAll('.ui-panel-header, [data-top-row], .dv-tabs-and-actions-container')]
      .map(e => ({ e, r: e.getBoundingClientRect() })).filter(x => x.r.height > 0 && x.r.top < 1);
    const cornerRows = rows.filter(x => x.r.left < 80);
    const clears = cornerRows.map(({ e }) => {
      const first = [...e.querySelectorAll('button, [role="button"], span, strong')].map(c => c.getBoundingClientRect()).filter(b => b.width > 0)[0];
      return { cls: e.className.toString().slice(0, 40), inset: e.style.getPropertyValue('--corner-inset-left'), firstLeft: first?.left };
    });
    check('top rows in the corner clear it', clears.length > 0 && clears.every(c => c.firstLeft >= 80), clears);
    const away = rows.filter(x => x.r.left >= 80).map(({ e }) => e.style.getPropertyValue('--corner-inset-left'));
    check('top rows away from the corner keep their padding', away.every(v => !v), away);
    const win = window.__TAURI__.window.getCurrentWindow();
    const was = await win.isMaximized();
    await win.toggleMaximize(); await sleep(800);
    const now = await win.isMaximized();
    await win.toggleMaximize(); await sleep(800);
    check('zoom allowed and works', now !== was && (await win.isMaximized()) === was, { was, now });
    let drag = 'ok';
    try { await win.startDragging(); } catch (e) { drag = String(e); }
    check('start dragging allowed', !/not allowed|denied|permission/i.test(drag), drag);
  } catch (e) {
    report.errors.push(String(e));
  }
  await core.invoke('native_test', { action: 'report', report });
  await core.invoke('native_test', { action: 'close' });
})();
