import { readFileSync } from "node:fs";
import { PageHost } from "./page-host";
const h = await PageHost.launch({ size: "2240x1100@1" });
await h.goto("http://localhost:5173/Ironfell/?gfx=webgl2&new=empty&showcase=0", "window.__iron && window.__iron.code");
for (let i = 0; i < 60; i++) { if (await h.eval(`(await __iron.view({fidelity:'summary'})).includes('composition')`).catch(() => false)) break; await Bun.sleep(1000); }
await h.eval(`return await __iron.load(${JSON.stringify(readFileSync(process.argv[2], "utf8"))})`);
await Bun.sleep(1500);
const ov = async () => JSON.stringify((await h.eval(`return await __iron.code.get('#5')`) as any).leaves['let.value']);
console.log("before", await ov());
const b = await h.eval(`return (await __iron.code.tree('#1o', { depth: 0, includeBounds: true })).bounds`);
const r = await h.eval(`JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`) as any;
console.log("button bounds", b, "viewer", r.x, r.y);
const n = await h.eval(`return await __iron.code.get('#1o')`) as any;
console.log("button leaves", JSON.stringify(Object.fromEntries(Object.entries(n.leaves).filter(([k]) => /target|to|verb|prop/.test(k)))).slice(0, 600));
const cx = r.x + ((b as number[])[0] + (b as number[])[2]) / 2, cy = r.y + ((b as number[])[1] + (b as number[])[3]) / 2;
await h.mouse([{ t: "move", x: cx, y: cy }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 80 }, { t: "up" }, { t: "wait", ms: 900 }]);
console.log("after click", await ov());
console.log("errors", JSON.stringify(await h.eval(`return (window.__errors ?? []).slice(-5)`).catch(() => null)));
await h.close();
