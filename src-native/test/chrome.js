// The window's own top row (IRON_NATIVE_CHROME_TEST): on the unsaved demo,
// no title bar, the traffic lights' corner kept clear by whatever reaches it,
// the window commands the top row uses allowed by the capability
// (src-native/capabilities/default.json), and the window's appearance driving
// the page's theme; then on the scopes page, the whole top row beside its
// controls drags the window. Runs on each page load (phase in sessionStorage).
(async () => {
  const core = window.__TAURI__.core;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const KEY = 'iron.native.chrome.test';
  const saved = JSON.parse(sessionStorage.getItem(KEY) || 'null');
  const report = saved ?? { checks: [], errors: [] };
  const check = (name, pass, detail) => report.checks.push({ name, pass: !!pass, detail });
  const root = document.documentElement;
  const finish = async () => {
    sessionStorage.removeItem(KEY);
    await core.invoke('native_test', { action: 'report', report });
    await core.invoke('native_test', { action: 'close' });
  };
  if (saved) {
    // The scopes page.
    try {
      await sleep(1500);
      const W = window.innerWidth;
      const at = (x, y) => window.__windowChrome.dragsAt(x, y);
      check('scopes page: top row drags beside the column', at(150, 18) && at(W - 150, 18), { left: at(150, 18), right: at(W - 150, 18) });
      check('scopes page: top row drags over the column', at(W / 2, 12), at(W / 2, 12));
      check('scopes page: below the top row does not drag', !at(150, 80), at(150, 80));
    } catch (e) { report.errors.push(String(e)); }
    await finish();
    return;
  }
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
    // Controls in the top row keep their press: a tab, a header's buttons
    // (those showing: a tab the strip clips is hidden behind its edge).
    const controls = [...document.querySelectorAll('.dv-tab, [data-top-row] button, .dv-tabs-and-actions-container button')]
      .map(e => ({ e, r: e.getBoundingClientRect() })).filter(({ e, r }) => r.width > 0 && r.top < 30
        && e.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)));
    const dragging = controls.filter(({ r }) => window.__windowChrome.dragsAt(r.left + r.width / 2, r.top + r.height / 2))
      .map(({ e }) => e.outerHTML.slice(0, 120));
    check('top-row controls never drag the window', controls.length >= 3 && dragging.length === 0, { controls: controls.length, dragging });
    // Empty space: between the main strip's last tab and its actions.
    const bar = [...document.querySelectorAll('.dv-tabs-and-actions-container')].find(e => e.getBoundingClientRect().width > 300 && e.getBoundingClientRect().top < 1);
    const actions = bar && bar.querySelector('.dv-right-actions-container')?.getBoundingClientRect();
    const lastTab = bar && actions && [...bar.querySelectorAll('.dv-tab:not([data-iron-clipped])')].map(t => t.getBoundingClientRect())
      .filter(r => r.width > 0 && r.right <= actions.left).reduce((m, r) => Math.max(m, r.right), 0);
    const gap = bar && actions ? { x: (lastTab + actions.left) / 2, width: actions.left - lastTab } : null;
    check('empty tab-strip space drags the window', gap && gap.width > 8 && window.__windowChrome.dragsAt(gap.x, 18), gap);
    const win = window.__TAURI__.window.getCurrentWindow();
    const was = await win.isMaximized();
    await win.toggleMaximize(); await sleep(800);
    const now = await win.isMaximized();
    await win.toggleMaximize(); await sleep(800);
    check('zoom allowed and works', now !== was && (await win.isMaximized()) === was, { was, now });
    let drag = 'ok';
    try { await win.startDragging(); } catch (e) { drag = String(e); }
    check('start dragging allowed', !/not allowed|denied|permission/i.test(drag), drag);
    // The window's appearance is what the page's theme follows: macOS's,
    // unless one is set (as forcing light or dark in Settings does).
    const dark = () => matchMedia('(prefers-color-scheme: dark)').matches;
    await win.setTheme('dark'); await sleep(600);
    const inDark = dark();
    await win.setTheme('light'); await sleep(600);
    const inLight = dark();
    await win.setTheme(null); await sleep(300);
    check('window appearance drives the page theme', inDark && !inLight, { inDark, inLight });
  } catch (e) {
    report.errors.push(String(e));
  }
  sessionStorage.setItem(KEY, JSON.stringify(report));
  location.search = '';
})();
