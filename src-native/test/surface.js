// Native surface lifetime (IRON_NATIVE_SURFACE_TEST): the engine's surface
// shows only while a page holds a drawn engine session. Runs on each page load
// (phases in sessionStorage): the scopes page, the app on an unsaved demo, and
// back to the scopes page, which reloads it. The host prints
// IRON_SURFACE_SHOWN true|false as the native view changes; the runner checks
// that sequence too (shown once in the app, hidden again after going back).
(async () => {
  const core = window.__TAURI__.core;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const KEY = 'iron.native.surface.test';
  const state = JSON.parse(sessionStorage.getItem(KEY) || '{"phase":"scopes","checks":[]}');
  const root = document.documentElement;
  const alpha = () => {
    const c = getComputedStyle(root).backgroundColor;
    const m = c.match(/rgba?\(([^)]+)\)/);
    const parts = m ? m[1].split(',').map(Number) : [];
    return c === 'transparent' ? 0 : parts.length === 4 ? parts[3] : 1;
  };
  const check = (name, pass, detail) => state.checks.push({ name, pass: !!pass, detail });
  const finish = async () => {
    sessionStorage.removeItem(KEY);
    await core.invoke('native_test', { action: 'report', report: { checks: state.checks } });
    await core.invoke('native_test', { action: 'close' });
  };
  try {
    if (state.phase === 'scopes') {
      await sleep(1500);
      check('scopes page: no surface session', !('surface' in root.dataset), root.dataset);
      check('scopes page: opaque', alpha() === 1, getComputedStyle(root).backgroundColor);
      state.phase = 'app';
      sessionStorage.setItem(KEY, JSON.stringify(state));
      location.search = '?demo';
    } else if (state.phase === 'app') {
      for (let i = 0; i < 300 && !('surface' in root.dataset); i++) await sleep(100);
      check('app: surface shown after it drew', 'surface' in root.dataset, root.dataset);
      check('app: transparent over the surface', alpha() === 0, getComputedStyle(root).backgroundColor);
      state.phase = 'back';
      sessionStorage.setItem(KEY, JSON.stringify(state));
      history.back();
    } else {
      await sleep(1500);
      check('back on scopes page: no surface session', !('surface' in root.dataset), root.dataset);
      check('back on scopes page: opaque', alpha() === 1, getComputedStyle(root).backgroundColor);
      await finish();
    }
  } catch (e) {
    check('no error', false, String(e));
    await finish();
  }
})();
