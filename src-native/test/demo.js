// Run this same script in the packaged webview and the Chrome worker shell.
(async () => {
  const invoke = window.__TAURI__?.core.invoke;
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
  async function until(test, label) {
    const end = performance.now() + 30000;
    do {
      const ready = await test();
      if (ready) return ready;
      await sleep(50);
    } while (performance.now() < end);
    throw Error("timeout waiting for " + label);
  }
  try {
    await until(() => window.__documentOpened && window.__dock?.panels.length, "demo");
    const trace = invoke && globalThis.__ironModelTrace;
    // Freeze both std:clock instances before reloading. This fixes the
    // Ising seed and coax pulse position regardless of display cadence.
    const pause = await __iron.edit('<edit><set id="#6H" value="false"/><set id="#9S" args.playing="false"/></edit>', "Freeze demo clocks");
    if (!pause.ok) throw Error(JSON.stringify(pause));
    const saved = await __iron.save();
    const doc = JSON.parse(saved);
    const theme = document.documentElement.dataset.theme ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    const pictures = {};
    const stats = async () => (await __iron.command({ op: "frame_stats" })).work;
    await sleep(800);
    const before = await stats();
    trace?.start();
    await __iron.load(saved);
    await until(async () => !(await __iron.command({ op: "scope_log", since: Number.MAX_SAFE_INTEGER })).pending, "reload");
    await until(() => __iron.protocolState().pending === 0, "shell reads");
    const tabs = __dock.panels.filter(p => p.params?.spec?.notation === "composition" && p.params.spec.source.startsWith("#"));
    if (tabs.length !== 7) throw Error("expected seven demo pages, got " + tabs.length);
    for (const tab of tabs) {
      const source = tab.params.spec.source, name = doc.facets.name[source].text;
      tab.api.setActive();
      await until(async () => {
        const r = await __iron.code.run("return (await iron.index()).codeModels");
        if (!r.ok) throw Error(JSON.stringify(r));
        const models = r.returned.filter(m => m.composition === source);
        for (const model of models) if (model.error) throw Error(name + ": " + model.error);
        return models.every(m => m.status === "ready");
      }, name);
      await sleep(700);
      const start = await __iron.command({ op: "picture", source, region: [0, 0, 1600, 1000], density: 0.9, panel: null });
      if (!start.ok) throw Error(start.error);
      const result = await until(async () => {
        const r = await __iron.command({ op: "picture_poll", ticket: start.ticket, cancel: false });
        return !r.pending && r;
      }, "readback " + name);
      if (!result.ok) throw Error(result.error);
      pictures[name] = result.image.data;
    }
    trace?.stop();
    const report = { pictures, theme, events: trace?.take(), before, after: await stats() };
    if (trace) {
      trace.start();
      const play = await __iron.edit('<edit><set id="#9S" args.playing="true"/></edit>', "Resume coax");
      if (!play.ok) throw Error(JSON.stringify(play));
      await sleep(1500);
      trace.stop();
      report.live = trace.take();
    }
    if (!invoke) return report;
    await invoke("native_test", { action: "dump", report });
  } catch (error) {
    if (!invoke) throw error;
    await invoke("native_test", { action: "report", report: { error: String(error), stack: error.stack } });
  } finally {
    if (invoke) await invoke("native_test", { action: "close" });
  }
})();
