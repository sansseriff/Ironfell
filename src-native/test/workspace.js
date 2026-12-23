(async () => {
  const core = window.__TAURI__.core;
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  const report = { checks: [], errors: [] };
  const mark = phase => core.invoke('native_test', {action:'phase', report:phase});
  await mark(sessionStorage.getItem('iron.native.protocol.reload') ? 'reloaded' : 'starting');
  window.addEventListener('error', e => report.errors.push(e.message));
  window.addEventListener('unhandledrejection', e => report.errors.push(String(e.reason)));
  const check = (name, condition, detail) => { report.checks.push({name, pass:!!condition, detail}); if (!condition) throw new Error(name + ': ' + JSON.stringify(detail)); };
  const timed = p => Promise.race([p, sleep(15000).then(() => { throw new Error('request timed out'); })]);
  // A real keypress carries its physical key: chords are read from `code`
  // (src-ui/runtime/chords.ts), so Cmd+Z is `KeyZ` with the meta modifier.
  const key = (key, opts={}) => {
    const code = /^[a-z]$/.test(key) ? `Key${key.toUpperCase()}` : key;
    window.dispatchEvent(new KeyboardEvent('keydown', {key, code, bubbles:true, ...opts}));
    window.dispatchEvent(new KeyboardEvent('keyup', {key, code, bubbles:true, ...opts}));
  };
  try {
    // The bridge exists before the demo and its views finish installing. A
    // fixed delay can race their edits, or sample pending reads during reload.
    const ready = () => window.__iron && globalThis.__documentOpened && !document.querySelector('.loading');
    for (let i=0; i<300 && !ready(); i++) await sleep(100);
    check('shared workspace ready', ready());
    const settledReads = async () => {
      // The timeline polls every 100 ms. Sampling on that same period
      // can catch the next request every time even when each one drains
      // within a frame. Require ten separate drains over at least a second.
      const end = performance.now() + 15000;
      let drains = 0;
      while (performance.now() < end) {
        const state = __iron.protocolState();
        if (state.pending === 0) {
          if (++drains === 10) return state;
          await sleep(115);
        } else {
          await sleep(10);
        }
      }
      throw new Error('workspace reads did not settle: ' + JSON.stringify(__iron.protocolState()));
    };
    await settledReads();
    await mark('reads settled');
    check('native canvas has no browser GPU context', document.getElementById('bevy-canvas').getContext('2d') != null);
    const reloaded = sessionStorage.getItem('iron.native.protocol.reload');
    if (reloaded) {
      sessionStorage.removeItem('iron.native.protocol.reload');
      const saved = JSON.parse(reloaded);
      report.checks = saved.report.checks;
      report.errors.push(...saved.report.errors);
      check('webview reload retains authored document', await timed(__iron.save()) === saved.authored);
      check('webview reload reports existing undo history', __iron.protocolState().canUndo === true, __iron.protocolState());
      const afterSave = await settledReads();
      check('webview reload settles its initial reads', afterSave.pending === 0, afterSave);
      await timed(__iron.load(saved.baseline));
    } else {
    const baseline = await timed(__iron.save());
    check('real document loaded', baseline.length > 1000, baseline.length);
    for (const [name, args, expected] of [
      ['not_a_document_command', [], 'unknown document operation'],
      ['netlists', [], 'expected 1 arguments'],
      ['netlists', ['wrong type'], 'argument 0'],
    ]) {
      let error = '';
      try { await timed(__iron.rawDocumentCall(name, args)); } catch (e) { error = String(e); }
      check('document dispatch rejects ' + name + ' ' + JSON.stringify(args), error.includes(expected), error);
    }
    check('invalid dispatch leaves authored state unchanged', await timed(__iron.save()) === baseline);
    const result = await timed(__iron.edit('<edit><rect in="#1" id="$native" name="native test" x="50" y="50" w="80" h="60" color="#ff2200"/></edit>', 'native parity fixture'));
    check('shared edit parser and transaction', result.ok, result);
    const authored = await timed(__iron.save());
    check('authored state changed', authored !== baseline && authored.includes('native test'));
    const invalid = await timed(__iron.edit('<edit><set id="#zz" x="4"/></edit>'));
    check('rejected edit is atomic', !invalid.ok && await timed(__iron.save()) === authored, invalid);
    document.getElementById('bevy-canvas').focus();
    key('z', {metaKey:true}); await sleep(400);
    const undone = JSON.parse(await timed(__iron.save())).nodes[result.aliases.$native];
    check('keyboard undo', undone?.tombstoned != null, undone);
    key('z', {metaKey:true, shiftKey:true}); await sleep(400);
    const redone = JSON.parse(await timed(__iron.save())).nodes[result.aliases.$native];
    check('keyboard redo', redone && redone.tombstoned == null, redone);
    await timed(__iron.load(authored)); await sleep(300);
    check('save reload canonical parity', await timed(__iron.save()) === authored);
    __probe(); await sleep(200); const before = window.__lastProbeStats;
    const start = performance.now(); while(performance.now()-start < 1500) {}
    __probe(); await sleep(200); const after = window.__lastProbeStats;
    check('native engine survives JS stall', after.frames-before.frames > 30, {beforeFrames:before.frames,afterFrames:after.frames});
    check('retained Metal renderer is active', after.engine==='iron_engine' && after.backend==='Metal' && after.renderedFrames>0 && 'surface' in document.documentElement.dataset, after);
    if (after.simulation) {
      const {spans,...summary}=after.simulation;
      check('runtime population and authored parameter', summary.entities===100000 && summary.documentSpeeds.includes(50), summary);
      check('parallel ECS execution', summary.ecsParallelIntervals>0, summary.ecsParallelIntervals);
      check('render/simulation overlap matches mode', after.renderThreadEnabled
        ? summary.renderSimulationOverlapIntervals>0 : summary.renderSimulationOverlapIntervals===0,
        summary.renderSimulationOverlapIntervals);
      await core.invoke('native_test', {action:'trace',report:after.simulation});
    } else {
      // Nothing in the default workspace is live (the Stats view, which was,
      // became each view's optional FPS readout), so an idle wait is enough.
      await sleep(2000); __probe(); await sleep(150); const idle=window.__lastProbeStats;
      await sleep(1200); __probe(); await sleep(150);
      check('idle submits no GPU frames', window.__lastProbeStats.renderedFrames===idle.renderedFrames, {before:idle.renderedFrames,after:window.__lastProbeStats.renderedFrames,work:(await __iron.command({op:'frame_stats'})).work});
    }
    await mark('resizing');
    await core.invoke('native_test', {action:'resize'}); await sleep(700);
    check('native resize updates DOM', innerWidth > 0 && innerHeight > 0, {innerWidth,innerHeight,dpr:devicePixelRatio});
    __probe(); await sleep(150);
    check('surface and DOM physical coordinates agree', JSON.stringify(__lastProbeStats.physicalSize)===JSON.stringify([Math.round(innerWidth*devicePixelRatio), Math.round(innerHeight*devicePixelRatio)]), {native:__lastProbeStats.physicalSize,dom:[innerWidth*devicePixelRatio,innerHeight*devicePixelRatio]});
    await core.invoke('native_test', {action:'minimize'}); await sleep(500);
    await core.invoke('native_test', {action:'restore'}); await sleep(700);
    check('restore remains queryable', (await timed(__iron.view({fidelity:'skeleton'}))).includes('<'));
    check('no page errors', report.errors.length===0, report.errors);
    await timed(__iron.load(baseline));
    await sleep(300);
    const reloadEdit = await timed(__iron.edit('<edit><rect in="#1" id="$reload" name="reload history fixture" x="30" y="30" w="20" h="20"/></edit>'));
    if (!reloadEdit.ok) throw new Error(JSON.stringify(reloadEdit));
    await sleep(200);
    sessionStorage.setItem('iron.native.protocol.reload', JSON.stringify({report, baseline, authored: await timed(__iron.save())}));
    await mark('reloading');
    location.reload();
    return;
    }

  } catch(e) { report.failure = String(e); }
  await core.invoke('native_test', {action:'report',report});
  await core.invoke('native_test', {action:'close'});
})();
