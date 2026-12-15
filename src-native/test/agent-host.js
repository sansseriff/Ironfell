// Native agent host self-test (NA-1): IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_AGENT_HOST_TEST=1.
// The app starts the sidecar; the Model view's agent panel connects to it,
// sends one message to Claude Code and shows the reply. Paid inference (one short turn).
(async () => {
  const core = window.__TAURI__.core;
  const params = new URLSearchParams(location.search);
  if (!params.has('demo')) return;
  // Start from the default layout, not whatever earlier runs saved in this
  // app's web storage (a Lesson tab in front of the Model view).
  if (!params.has('layout')) { params.set('layout', 'default'); location.search = params.toString(); return; }
  const report = { phase: 'agent-host', checks: [], errors: [] };
  const pause = () => new Promise(resolve => setTimeout(resolve, 100));
  const waitUntil = async (condition, timeout = 20000) => {
    const deadline = Date.now() + timeout;
    while (!condition() && Date.now() < deadline) await pause();
    return condition();
  };
  const check = (name, pass) => { report.checks.push({ name, pass: !!pass }); if (!pass) throw new Error(name); };
  window.addEventListener('error', event => report.errors.push(event.message));
  try {
    const connection = await core.invoke('agent_host');
    check('the app started the agent host', /^ws:\/\/127\.0\.0\.1:\d+\/ws$/.test(connection.endpoint) && connection.token.length >= 32);
    check('the editor loads', await waitUntil(() => !!window.__iron && !document.querySelector('.loading')));
    const rail = [...document.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === 'Model (the agent)' || b.title === 'Model (the agent)');
    // A saved layout may already show it; the rail button toggles, so click only to open.
    // A saved layout may hold the Model view behind another tab: bring that
    // tab forward; with no Model tab, the rail button opens one.
    // In the packaged demo the Lesson tab can come back in front mid-turn
    // (open issue, NA-1 notes); showModel brings the Model view forward again.
    const showModel = () => {
      if (document.querySelector('.agent-panel')) return;
      const tab = [...document.querySelectorAll('.dv-tab')].find(t => t.textContent.trim().startsWith('Model'));
      if (tab) { tab.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); tab.click(); }
      else rail?.click();
    };
    showModel();
    check('the Model view is the agent panel', await waitUntil(() => !!document.querySelector('.agent-panel')));
    check('the panel connects to the host', await waitUntil(() => document.querySelector('.agent-panel')?.dataset.connection === 'connected'));
    // A fresh chat, whatever threads earlier runs left in the app's data folder.
    document.querySelector('.agent-panel [aria-label="New chat"]').click();
    await pause();
    const field = document.querySelector('.agent-panel [aria-label="Message the agent"]');
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(field, 'Reply with exactly the word: pong');
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await pause();
    document.querySelector('.agent-panel [aria-label="Send message"]').click();
    check('Claude Code replies in the panel', await waitUntil(() => (showModel(), true) && /\bpong\b/i.test([...document.querySelectorAll('.agent-panel .assistant')].map(n => n.textContent).join(' ')), 120000));
  } catch (error) {
    report.errors.push(String(error));
    report.tauri = !!window.__TAURI__?.core;
    report.url = location.href;
    report.rail = [...document.querySelectorAll('button')].map(b => b.getAttribute('aria-label') || b.title).filter(Boolean).slice(0, 40);
    report.sections = [...document.querySelectorAll('section[aria-label]')].map(n => `${n.getAttribute('aria-label')}:${n.className}`);
    const panel = document.querySelector('.agent-panel');
    report.connection = panel?.dataset.connection ?? 'no panel';
    report.panel = (panel?.textContent ?? '').slice(0, 400);
  }
  await core.invoke('native_test', { action: 'report', report });
  await core.invoke('native_test', { action: 'close' });
})();
