import { PageHost } from "./page-host";
const h = await PageHost.launch({ size: "2240x1100@1" });
await h.goto("http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0", "window.__iron && window.__iron.code");
for (let i = 0; i < 60; i++) { if (await h.eval(`(await __iron.view({fidelity:'summary'})).includes('composition')`).catch(() => false)) break; await Bun.sleep(1000); }
const made = await h.eval(`return await __iron.code.run(${JSON.stringify(`
const tx = await iron.tx();
const a = tx.createOverrides('#1', 'free ov');
const b = tx.createOverrides('#1', 'stack ov');
const free = tx.place('std:button', '#1', { x: 100, y: 100, w: 160, name: 'free', inputs: { label: 'Free', target: a, to: '{}' } });
const col = tx.stack('#1', { x: 100, y: 300, gap: 10, name: 'col' });
const st = tx.place('std:button', col, { w: 160, name: 'stacked', inputs: { label: 'Stacked', target: b, to: '{}' } });
const r = await tx.commit('probe');
return r;`)})`);
console.log(JSON.stringify(made).slice(0, 400));
await Bun.sleep(800);
const idx = await h.eval(`return await __iron.code.index()`) as any;
const ovs = idx.overrides.filter((o: any) => o.composition);
const btns = idx.placed.filter((p: any) => p.def === 'std:button');
// give both lets a value first
for (const o of ovs) await h.eval(`return await __iron.edit(${JSON.stringify(`<edit><set id="${o.id}" let.value="{= record(k: 1)}"/></edit>`)}, 'seed')`);
const r = await h.eval(`JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`) as any;
for (const b of btns) {
  const bb = await h.eval(`return (await __iron.code.tree(${JSON.stringify(b.id)}, { depth: 0, includeBounds: true })).bounds`) as number[];
  await h.mouse([{ t: "move", x: r.x + (bb[0] + bb[2]) / 2, y: r.y + (bb[1] + bb[3]) / 2 }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 80 }, { t: "up" }, { t: "wait", ms: 900 }]);
  console.log(b.name, bb);
}
const after = await h.eval(`return await __iron.code.index()`) as any;
console.log(JSON.stringify(after.overrides.filter((o: any) => o.composition).map((o: any) => [o.name, o.entries])));
await h.close();
