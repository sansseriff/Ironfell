// Native agent host self-test (NA-1 / NA-2): IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_AGENT_HOST_TEST=1.
// The app starts the sidecar; the Model view's agent panel connects to it,
// Claude Code uses `iron_run` to create a composition with a coloured rectangle
// and `iron_capture` to render it, we verify real pixels and single-step undo.
(async () => {
  const core = window.__TAURI__.core;
  const params = new URLSearchParams(location.search);
  if (!params.has('demo')) return;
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
    // Wait for the document to be open (as the browser driver's `ready` does): until then the
    // demo's showcase and the layout's narrative tab are still arriving.
    check('the editor loads', await waitUntil(() => !!window.__iron && !document.querySelector('.loading') && !!globalThis.__documentOpened, 30000));
    const rail = [...document.querySelectorAll('button')].find(b => b.getAttribute('aria-label') === 'Model (the agent)' || b.title === 'Model (the agent)');
    const showModel = () => {
      if (document.querySelector('.model-view .agent-panel')) return;
      const tab = [...document.querySelectorAll('.dv-tab')].find(t => t.textContent.trim().startsWith('Model'));
      if (tab) { tab.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); tab.click(); }
      else rail?.click();
    };
    showModel();
    check('the Model view is the agent panel', await waitUntil(() => !!document.querySelector('.model-view .agent-panel')));
    check('the panel connects to the host', await waitUntil(() => document.querySelector('.model-view .agent-panel')?.dataset.connection === 'connected'));

    const before = await window.__iron.code.index();
    const beforeCount = before.compositions.length;

    const ensureModel = async () => {
      showModel();
      await waitUntil(() => !!document.querySelector('.model-view .agent-panel [aria-label="New chat"]'), 5000);
    };
    await ensureModel();
    document.querySelector('.model-view .agent-panel [aria-label="New chat"]').click();
    await pause();
    await ensureModel();
    const field = document.querySelector('.model-view .agent-panel [aria-label="Message the agent"]');
    const prompt = [
      'Use the iron_run tool once to run this exact script:',
      '```ts',
      'const tx = await iron.tx();',
      'const c = tx.createComposition("NA2Box", "2d");',
      'tx.createNode(c, "rect", { name: "box", x: 40, y: 40, width: 200, height: 120, fill: "#e0483e" });',
      'return await tx.commit("add NA2Box");',
      '```',
      'Then call iron_capture with composition "NA2Box". Then reply with exactly: NA2_DONE',
    ].join('\n');
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value').set.call(field, prompt);
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await pause();
    document.querySelector('.model-view .agent-panel [aria-label="Send message"]').click();

    check(
      'Claude builds NA2Box with iron_run and captures it',
      await waitUntil(() => (showModel(), true) && /\bNA2_DONE\b/i.test([...document.querySelectorAll('.model-view .agent-panel .assistant')].map(n => n.textContent).join(' ')), 120000),
    );
    // Finished steps are folded, so their names are on the group.
    const toolNames = [...document.querySelectorAll('.model-view .agent-panel [data-tools]')].flatMap(n => n.dataset.tools.split(' '));
    report.toolNames = toolNames;
    check('iron_run and iron_capture tools ran', toolNames.some(n => n.includes('iron_run')) && toolNames.some(n => n.includes('iron_capture')));

    // The native engine answers asynchronously: give the committed change a moment to reach the index.
    let after = await window.__iron.code.index();
    for (let i = 0; i < 40 && !after.compositions.some(c => c.name === 'NA2Box'); i++) {
      await new Promise(resolve => setTimeout(resolve, 200));
      after = await window.__iron.code.index();
    }
    report.index = { before: { version: before.version, count: beforeCount }, after: { version: after.version, names: after.compositions.map(c => c.name) } };
    const built = after.compositions.find(c => c.name === 'NA2Box');
    check('NA2Box composition exists in the native document', !!built && after.compositions.length === beforeCount + 1);

    const shot = await window.__iron.code.capture(built.id);
    report.pixels = shot.pixels;
    check('iron_capture returns non-uniform PNG pixels', typeof shot.data === 'string' && shot.data.length > 200 && shot.pixels && shot.pixels.uniform === false);

    await window.__iron.undo();
    const undone = await window.__iron.code.index();
    check('single undo removes NA2Box', !undone.compositions.some(c => c.name === 'NA2Box') && undone.compositions.length === beforeCount);
  } catch (error) {
    report.errors.push(String(error));
    report.tauri = !!window.__TAURI__?.core;
    report.url = location.href;
    const panel = document.querySelector('.model-view .agent-panel');
    report.connection = panel?.dataset.connection ?? 'no panel';
    report.panel = (panel?.textContent ?? '').slice(0, 600);
  }
  await core.invoke('native_test', { action: 'report', report });
  await core.invoke('native_test', { action: 'close' });
})();
