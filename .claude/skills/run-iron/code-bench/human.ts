/**
 * The benchmark's human steps (plans/specs/code-model-experiment.md §4.3–4.4):
 * what a person does between agent turns, with the real pointer and keyboard,
 * on each arm's page, and what is checked.
 *
 * Arm A is an arbitrary page the agent wrote, so its targets are found by
 * heuristics: a range input labelled like the parameter, SVG shapes whose id,
 * class or data attributes name them ("sig", "gnd"), else small shapes the
 * page shows a drag cursor over. Arm B's are found through the SDK: sliders
 * by name, scene items by key/meta, with their bounds. Each check says what
 * it targeted, so a miss of the heuristic is told apart from a miss of the page.
 */
import { join } from "node:path";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import type { PageHost } from "./page-host";

export type Check = { step: string; name: string; pass: boolean | null; detail: string; frames?: { p50: number; p95: number; source: string } };
type Arm = "a" | "b";
type Memory = { notes: string[]; [k: string]: any };

const pct = (xs: number[], q: number) => { const s = [...xs].sort((a, b) => a - b); return s.length ? +s[Math.min(s.length - 1, Math.floor(q * s.length))].toFixed(1) : NaN; };
const center = (b: number[]) => [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
const json = (v: unknown) => JSON.stringify(v);

// ---- Arm B (Iron) ------------------------------------------------------------

async function viewer(h: PageHost): Promise<{ x: number; y: number; width: number; height: number }> {
  return h.eval(`JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`) as any;
}
async function ironState(h: PageHost) {
  return h.eval(`const i = await __iron.code.index(); const items = await __iron.code.sceneItems(); const data = {};
    for (const m of i.codeModels) data[m.id] = (await __iron.code.get(m.id)).data;
    return { i, items, data }`) as Promise<{ i: any; items: any[]; data: Record<string, unknown> }>;
}
const ovOf = (s: { i: any }) => json(s.i.overrides.map((o: any) => o.entries));
const named = (re: RegExp) => (x: any) => re.test(`${x.key ?? ""} ${x.name ?? ""} ${json(x.meta ?? {})}`);
async function ironSlider(h: PageHost, re: RegExp) {
  const s = await ironState(h);
  const sl = s.i.sliders.find((x: any) => re.test(x.name));
  if (!sl) return null;
  const node = await h.eval(`return await __iron.code.get(${json(sl.id)})`) as any;
  const t = node.facets.transform2d, w = node.facets.size?.w ?? 100, hh = node.facets.size?.h ?? 100;
  return { ...sl, x: t.x, y: t.y, w, h: hh };
}
/** Drag in the viewer from doc a to doc b, sampling the state half way; engine frame stats from the cadence probe. */
async function ironDrag(h: PageHost, a: number[], b: number[], mid?: () => Promise<unknown>) {
  const r = await viewer(h);
  const S = (p: number[]) => [r.x + p[0], r.y + p[1]];
  const [x0, y0] = S(a), [x1, y1] = S(b);
  await h.eval(`window.__probeReset?.()`);
  await h.mouse([{ t: "move", x: x0, y: y0 }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 100 }]);
  for (let i = 1; i <= 10; i++) await h.mouse([{ t: "move", x: x0 + ((x1 - x0) * i) / 20, y: y0 + ((y1 - y0) * i) / 20 }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 250 }]);
  const during = mid ? await mid() : undefined;
  for (let i = 11; i <= 20; i++) await h.mouse([{ t: "move", x: x0 + ((x1 - x0) * i) / 20, y: y0 + ((y1 - y0) * i) / 20 }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 100 }, { t: "up" }, { t: "wait", ms: 500 }]);
  await h.eval(`window.__probe?.()`);
  await Bun.sleep(200);
  const st = await h.eval(`window.__lastProbeStats ?? null`) as any;
  return { during, frames: st ? { p50: st.rafDeltaMs?.p50, p95: st.rafDeltaMs?.p95, source: `engine frames (tick p50 ${st.tickMs?.p50} ms)` } : undefined };
}
async function ironKey(h: PageHost, key: string) {
  const r = await viewer(h);
  await h.mouse([{ t: "click", x: r.x + r.width - 30, y: r.y + r.height - 30 }, { t: "key", key: "Escape" }, { t: "key", key }, { t: "wait", ms: 600 }]);
}
/** An X of two pen strokes over doc box b, coloured red. */
async function ironX(h: PageHost, b: number[]) {
  const r = await viewer(h);
  const pad = 4;
  const [l, t, rr, bt] = [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad];
  const before = new Set(((await ironState(h)).i.otherNodes as any[]).map((n) => n.id));
  for (const [p, q] of [[[l, t], [rr, bt]], [[rr, t], [l, bt]]]) {
    await h.mouse([{ t: "click", x: r.x + r.width - 30, y: r.y + r.height - 30 }, { t: "key", key: "Escape" }, { t: "key", key: "p" }, { t: "wait", ms: 250 },
      { t: "pclick", x: r.x + p[0], y: r.y + p[1] }, { t: "pclick", x: r.x + q[0], y: r.y + q[1] }, { t: "key", key: "Enter" }, { t: "wait", ms: 250 }, { t: "key", key: "Escape" }, { t: "key", key: "v" }]);
  }
  const made = ((await ironState(h)).i.otherNodes as any[]).filter((n) => n.type === "path" && !before.has(n.id)).map((n) => n.id);
  if (made.length) await h.eval(`return await __iron.edit(${json(`<edit>${made.map((id) => `<set id="${id}" stroke.color="#e03131" stroke.width="2.5"/>`).join("")}</edit>`)}, 'red marks')`);
  return made;
}
async function ironClickNamed(h: PageHost, re: RegExp) {
  const s = await ironState(h);
  const cand = (s.i.otherNodes as any[]).filter((n) => re.test(n.name ?? "")).sort((a, b) => (a.type === "group" ? -1 : 1));
  for (const n of cand) {
    const v = await h.eval(`return await __iron.view({ fidelity: 'full', scope: ${json(n.id)}, omit_defaults: false })`) as string;
    const num = (re2: RegExp) => { const m = re2.exec(v); return m ? +m[1] : NaN; };
    const x = num(/ x="([-\d.]+)"/), y = num(/ y="([-\d.]+)"/), w = num(/ w="([-\d.]+)"/), hh = num(/ h="([-\d.]+)"/);
    if (![x, y].every(Number.isFinite)) continue;
    const r = await viewer(h);
    const cx = r.x + x + (Number.isFinite(w) ? w / 2 : 20), cy = r.y + y + (Number.isFinite(hh) ? hh / 2 : 8);
    await h.mouse([{ t: "move", x: cx, y: cy }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 80 }, { t: "up" }, { t: "wait", ms: 700 }]);
    return n;
  }
  return null;
}

// ---- Arm A (standalone HTML) -------------------------------------------------

const A_LIB = `
const text = el => [el.id, el.getAttribute('class'), el.getAttribute('name'), el.getAttribute('aria-label'), el.title, ...[...el.attributes].filter(a => a.name.startsWith('data-')).map(a => a.name + '=' + a.value)].join(' ');
const labelOf = el => { const l = el.id && document.querySelector('label[for="' + el.id + '"]'); let s = (l?.textContent ?? '') + ' ' + text(el); let p = el.parentElement; for (let i = 0; i < 3 && p; i++, p = p.parentElement) s += ' ' + (p.textContent ?? '').slice(0, 80); return s; };
const box = el => { const r = el.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; };
const visible = el => { const r = el.getBoundingClientRect(); return r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth; };
const shapes = () => [...document.querySelectorAll('svg circle, svg ellipse, svg rect, svg path, svg g, svg use, [data-key], [data-id]')].filter(visible);
const small = el => { const [l, t, r, b] = box(el); return r - l < 60 && b - t < 60; };
const dragCursor = el => /grab|move|resize|pointer/.test(getComputedStyle(el).cursor);
window.__find = (re, flags) => {
  const R = new RegExp(re, flags || 'i');
  const named = shapes().filter(el => small(el) && R.test(text(el) + ' ' + (el.closest('g') ? text(el.closest('g')) : '')));
  return named.map(el => ({ sel: sel(el), box: box(el), how: 'named' }));
};
window.__draggable = () => shapes().filter(el => small(el) && dragCursor(el)).map(el => ({ sel: sel(el), box: box(el), how: 'drag cursor' }));
const sel = el => { if (!el.dataset.benchId) el.dataset.benchId = 'b' + Math.random().toString(36).slice(2, 8); return '[data-bench-id="' + el.dataset.benchId + '"]'; };
window.__sel = sel;
window.__slider = (re) => { const R = new RegExp(re, 'i'); const all = [...document.querySelectorAll('input[type=range]')].filter(visible); const el = all.find(e => R.test(labelOf(e))); return el ? { sel: sel(el), box: box(el), min: +el.min, max: +el.max, value: +el.value } : null; };
window.__value = s => +document.querySelector(s)?.value;
window.__boxOf = s => { const el = document.querySelector(s); return el ? box(el) : null; };
window.__text = () => document.body.innerText;
`;
async function aLib(h: PageHost) { await h.eval(`${A_LIB}; return true`); }
async function aDrag(h: PageHost, from: number[], to: number[], mid?: () => Promise<unknown>) {
  await h.eval(`window.__benchFrames = []; window.__benchOn = true; let last = performance.now(); const tick = t => { window.__benchFrames.push(t - last); last = t; if (window.__benchOn) requestAnimationFrame(tick); }; requestAnimationFrame(tick); return 1`);
  await h.mouse([{ t: "move", x: from[0], y: from[1] }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 100 }]);
  for (let i = 1; i <= 10; i++) await h.mouse([{ t: "move", x: from[0] + ((to[0] - from[0]) * i) / 20, y: from[1] + ((to[1] - from[1]) * i) / 20 }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 250 }]);
  const during = mid ? await mid() : undefined;
  for (let i = 11; i <= 20; i++) await h.mouse([{ t: "move", x: from[0] + ((to[0] - from[0]) * i) / 20, y: from[1] + ((to[1] - from[1]) * i) / 20 }, { t: "wait", ms: 30 }]);
  await h.mouse([{ t: "wait", ms: 100 }, { t: "up" }, { t: "wait", ms: 500 }]);
  const frames = (await h.eval(`window.__benchOn = false; return window.__benchFrames.slice(2)`)) as number[];
  return { during, frames: frames.length ? { p50: pct(frames, 0.5), p95: pct(frames, 0.95), source: "page rAF" } : undefined };
}
/** Arm A's signal vias: named ones, else anything with a drag cursor that is not named ground. */
async function aVias(h: PageHost, kind: "signal" | "ground") {
  const named = (await h.eval(`return __find(${json(kind === "signal" ? "sig" : "gnd|ground")})`)) as any[];
  if (named.length) return dedupe(named);
  if (kind === "ground") return [];
  const all = (await h.eval(`return __draggable()`)) as any[];
  const ground = new Set(((await h.eval(`return __find("gnd|ground")`)) as any[]).map((x) => json(x.box)));
  return dedupe(all.filter((x) => !ground.has(json(x.box))));
}
/** One element per place: a via drawn as a <g> holding circles is found once. */
function dedupe(xs: { sel: string; box: number[]; how: string }[]) {
  const out: typeof xs = [];
  for (const x of xs.sort((a, b) => (a.box[2] - a.box[0]) - (b.box[2] - b.box[0]))) {
    const c = center(x.box);
    if (!out.some((o) => Math.hypot(center(o.box)[0] - c[0], center(o.box)[1] - c[1]) < 6)) out.push(x);
  }
  return out.sort((a, b) => a.box[0] - b.box[0] || a.box[1] - b.box[1]);
}
async function aShot(h: PageHost, path: string) { await h.shot(path); return createHash("sha1").update(readFileSync(path)).digest("hex"); }
async function aCanvasHash(h: PageHost, path: string) {
  const b = (await h.eval(`const c = [...document.querySelectorAll('canvas')].filter(c => c.width > 100)[0]; if (!c) return null; const r = c.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]`)) as number[] | null;
  if (!b) return null;
  await h.shot(path, { x: b[0], y: b[1], width: b[2], height: b[3] });
  return createHash("sha1").update(readFileSync(path)).digest("hex");
}

// ---- Steps -------------------------------------------------------------------

export async function humanStep(id: string, arm: Arm, h: PageHost, dir: string, mem: Memory): Promise<Check[]> {
  const out: Check[] = [];
  const check = (name: string, pass: boolean | null, detail: string, frames?: Check["frames"]) => out.push({ step: id, name, pass, detail, ...(frames ? { frames } : {}) });
  try {
    if (arm === "a") await aLib(h);
    switch (id) {
      case "t1h1": case "smoke": await sliderThenViaThenUndo(id === "smoke" ? /spac|gap|pitch/i : /pitch/i, id === "smoke" ? 0.6 : 1.1, arm, h, dir, mem, check, id === "smoke" ? "any" : "signal"); break;
      case "t1h2": await groundDragAndMarks(arm, h, dir, mem, check); break;
      case "t1h3": await afterTurn3(arm, h, dir, mem, check); break;
      case "t2h1": await linkedViews(arm, h, dir, mem, check); break;
      case "t2h3": await durability(arm, h, dir, mem, check); break;
    }
  } catch (e) {
    check("step ran", false, `harness error: ${e instanceof Error ? e.message : e}`);
  }
  return out;
}

type C = (name: string, pass: boolean | null, detail: string, frames?: Check["frames"]) => void;

/** Fraction along a slider track to doc/page x. */
const along = (x: number, w: number, min: number, max: number, v: number, inset: number) => x + inset + ((v - min) / (max - min)) * (w - 2 * inset);

async function sliderThenViaThenUndo(re: RegExp, target: number, arm: Arm, h: PageHost, dir: string, mem: Memory, check: C, kind: "signal" | "any") {
  // 1. The slider.
  if (arm === "b") {
    const sl = await ironSlider(h, re);
    if (!sl) check("slider found", false, `no slider named ${re}`);
    else {
      const before = await ironState(h);
      const v = target < 1 ? sl.min + (sl.max - sl.min) * target : target;
      const drawn = (s: Awaited<ReturnType<typeof ironState>>) => json([s.data, s.items.map((x) => x.bounds)]);
      const r = await ironDrag(h, [along(sl.x, sl.w, sl.min, sl.max, sl.value, 0), sl.y + sl.h / 2], [along(sl.x, sl.w, sl.min, sl.max, v, 0), sl.y + sl.h / 2], async () => drawn(await ironState(h)));
      const after = await ironState(h);
      const got = after.i.sliders.find((x: any) => x.id === sl.id)?.value;
      check("slider drags", Math.abs(got - v) < (sl.max - sl.min) * 0.05, `${sl.name} ${sl.value} → ${got} (wanted ${v.toFixed(2)})`);
      check("readout updates live", r.during !== drawn(before), r.during !== drawn(before) ? "the model's data and drawing changed during the drag" : "nothing the model draws changed mid-drag");
      await h.shot(join(dir, `human-slider.png`));
    }
  } else {
    const sl = (await h.eval(`return __slider(${json(re.source)})`)) as any;
    if (!sl) check("slider found", false, `no <input type=range> labelled ${re}`);
    else {
      const t0 = (await h.eval(`return __text()`)) as string;
      const v = target < 1 ? sl.min + (sl.max - sl.min) * target : target;
      const y = (sl.box[1] + sl.box[3]) / 2, w = sl.box[2] - sl.box[0];
      const r = await aDrag(h, [along(sl.box[0], w, sl.min, sl.max, sl.value, 8), y], [along(sl.box[0], w, sl.min, sl.max, v, 8), y], () => h.eval(`return __text()`));
      const got = (await h.eval(`return __value(${json(sl.sel)})`)) as number;
      check("slider drags", Math.abs(got - v) < (sl.max - sl.min) * 0.05, `${sl.value} → ${got} (wanted ${v.toFixed(2)})`);
      check("readout updates live", r.during !== t0, r.during !== t0 ? "page text changed during the drag" : "page text unchanged mid-drag");
      await h.shot(join(dir, `human-slider.png`));
    }
  }
  // 2. A via, 40 px down; 3. Cmd+Z.
  if (arm === "b") {
    const s0 = await ironState(h);
    const cands = s0.items.filter((x) => x.drag && (kind === "any" || named(/sig/i)(x) || !named(/gnd|ground/i)(x)));
    const via = cands.sort((a, b) => a.bounds[0] - b.bounds[0] || a.bounds[1] - b.bounds[1])[Math.min(1, cands.length - 1)];
    if (!via) { check("via drags", false, "no draggable scene item"); return; }
    const c = center(via.bounds);
    const r = await ironDrag(h, c, [c[0], c[1] + 40], async () => json((await ironState(h)).data));
    const s1 = await ironState(h);
    const moved = s1.items.find((x) => x.key === via.key);
    const dy = moved ? center(moved.bounds)[1] - c[1] : NaN;
    check("via drags vertically", Math.abs(dy) > 10, `${via.key}: moved ${dy.toFixed(1)} px (overrides ${ovOf(s1)})`, r.frames);
    check("readout updates live during via drag", r.during !== json(s0.data), r.during !== json(s0.data) ? "model data changed mid-drag" : "data unchanged mid-drag");
    await h.shot(join(dir, `human-via-drag.png`));
    mem.draggedSignal = via.key;
    await ironKey(h, "Meta+z");
    const s2 = await ironState(h);
    const back = s2.items.find((x) => x.key === via.key);
    check("Cmd+Z undoes the drag", !!back && Math.abs(center(back.bounds)[1] - c[1]) < 2 && json(s2.data) === json(s0.data), back ? `via at ${center(back.bounds)[1].toFixed(1)} (was ${c[1].toFixed(1)}); data ${json(s2.data) === json(s0.data) ? "restored" : "differs"}` : "via gone");
  } else {
    const vias = kind === "any" ? dedupe((await h.eval(`return __draggable()`)) as any[]) : await aVias(h, "signal");
    const via = vias[Math.min(1, vias.length - 1)];
    if (!via) { check("via drags vertically", false, "no signal via found (no id/class naming it, no drag cursor)"); return; }
    const t0 = (await h.eval(`return __text()`)) as string;
    const c = center(via.box);
    const r = await aDrag(h, c, [c[0], c[1] + 40], () => h.eval(`return __text()`));
    const b1 = (await h.eval(`return __boxOf(${json(via.sel)})`)) as number[] | null;
    const dy = b1 ? center(b1)[1] - c[1] : NaN;
    check("via drags vertically", Math.abs(dy) > 10, `${via.how} ${via.sel}: moved ${Number.isFinite(dy) ? dy.toFixed(1) : "?"} px`, r.frames);
    check("readout updates live during via drag", r.during !== t0, r.during !== t0 ? "page text changed mid-drag" : "page text unchanged mid-drag");
    await h.shot(join(dir, `human-via-drag.png`));
    await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 600 }]);
    const b2 = (await h.eval(`return __boxOf(${json(via.sel)})`)) as number[] | null;
    const t2 = (await h.eval(`return __text()`)) as string;
    check("Cmd+Z undoes the drag", !!b2 && Math.abs(center(b2)[1] - c[1]) < 2 && t2 === t0, b2 ? `via at ${center(b2)[1].toFixed(1)} (was ${c[1].toFixed(1)}); text ${t2 === t0 ? "restored" : "differs"}` : "via gone");
  }
}

async function groundDragAndMarks(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  if (arm === "b") {
    const s0 = await ironState(h);
    const ground = s0.items.filter((x) => x.drag && named(/gnd|ground/i)(x)).sort((a, b) => a.bounds[0] - b.bounds[0] || a.bounds[1] - b.bounds[1]);
    const g = ground[Math.min(1, ground.length - 1)];
    if (!g) check("ground via drags", false, "no draggable item named gnd/ground");
    else {
      const c = center(g.bounds);
      const r = await ironDrag(h, c, [c[0], c[1] + 20]);
      const s1 = await ironState(h);
      const moved = s1.items.find((x) => x.key === g.key);
      const dy = moved ? center(moved.bounds)[1] - c[1] : NaN;
      check("ground via drags", Math.abs(dy) > 5, `${g.key}: moved ${dy.toFixed(1)} px`, r.frames);
      mem.ground = { key: g.key, y: moved ? center(moved.bounds)[1] : NaN, overrides: ovOf(s1) };
    }
    const sig = s0.items.filter((x) => (named(/sig/i)(x) || (x.drag && !named(/gnd|ground/i)(x))) && x.kind === "circle").sort((a, b) => a.bounds[1] - b.bounds[1] || a.bounds[0] - b.bounds[0]);
    const marked = [sig[0], sig[2]].filter(Boolean);
    const strokes = [];
    for (const v of marked) strokes.push(...await ironX(h, v.bounds));
    const delta = (await h.eval(`return await __iron.code.humanDelta()`)) as any;
    const covered = new Set((delta.annotations as any[]).flatMap((a) => a.covers.map((c: any) => c.key)));
    check("red X marks drawn", strokes.length === 2 * marked.length, `${strokes.length} pen strokes over ${marked.map((m) => m.key).join(", ")}`);
    check("marks resolve to the vias (humanDelta)", marked.every((m) => covered.has(m.key)), `covers: ${[...covered].join(", ") || "none"}`);
    mem.marked = marked.map((m) => m.key);
    await h.shot(join(dir, `human-marks.png`));
  } else {
    const ground = await aVias(h, "ground");
    const g = ground[Math.min(1, ground.length - 1)];
    if (!g) check("ground via drags", false, "no ground via found (no id/class naming it)");
    else {
      const c = center(g.box);
      const r = await aDrag(h, c, [c[0], c[1] + 20]);
      const b1 = (await h.eval(`return __boxOf(${json(g.sel)})`)) as number[] | null;
      const dy = b1 ? center(b1)[1] - c[1] : NaN;
      check("ground via drags", Math.abs(dy) > 5, `${g.sel}: moved ${Number.isFinite(dy) ? dy.toFixed(1) : "?"} px`, r.frames);
      mem.ground = { at: center(g.box), y: b1 ? center(b1)[1] : NaN, attrs: await h.eval(`const el = document.querySelector(${json(g.sel)}); return el ? [...el.attributes].map(a => a.name + '=' + a.value).join(' ') : ''`) };
    }
    const sig = (await aVias(h, "signal")).sort((a, b) => a.box[1] - b.box[1] || a.box[0] - b.box[0]);
    const marked = [sig[0], sig[2]].filter(Boolean);
    const tools = (await h.eval(`return [...document.querySelectorAll('button, [role=button], input, label')].map(e => e.textContent + ' ' + (e.getAttribute('aria-label') ?? '') + ' ' + (e.id ?? '')).filter(t => /annot|draw|pen|redline|mark|sketch/i.test(t))`)) as string[];
    check("red X marks drawn", null, tools.length ? `the page offers ${json(tools)}, but nothing for drawing on arbitrary items was asked for; described in words instead` : "a standalone page has no way to draw on it unless the agent built one; described in words instead");
    const describe = await Promise.all(marked.map((m) => h.eval(`const el = document.querySelector(${json(m.sel)}); const a = el ? [...el.attributes].filter(x => !['data-bench-id','style'].includes(x.name) && !/^(cx|cy|r|fill|stroke|stroke-width|x|y|width|height|d|transform)$/.test(x.name)).map(x => x.name + '="' + x.value + '"').join(' ') : ''; return a`)));
    mem.marked = marked.map((m, i) => ({ sel: m.sel, at: center(m.box), attrs: describe[i] }));
    mem.notes.push(`(I couldn't draw on the page, so in words: the two vias I marked with red X's are the signal vias ${marked.map((m, i) => `at about (${Math.round(center(m.box)[0])}, ${Math.round(center(m.box)[1])}) px in the window${describe[i] ? ` [${describe[i]}]` : ""}`).join(" and ")}. My manual ground-via drag was 20 px down on the ground via at about (${mem.ground ? Math.round(mem.ground.at[0]) : "?"}, ${mem.ground ? Math.round(mem.ground.at[1]) : "?"}) px${mem.ground?.attrs ? ` [${mem.ground.attrs}]` : ""}.)`);
    await h.shot(join(dir, `human-marks.png`));
  }
}

async function afterTurn3(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  if (arm === "b") {
    const s0 = await ironState(h);
    const keys = new Set(s0.items.map((x) => x.key));
    check("marked vias removed", (mem.marked ?? []).length > 0 && mem.marked.every((k: string) => !keys.has(k)), `${json(mem.marked)} ${mem.marked?.every((k: string) => !keys.has(k)) ? "gone" : "still drawn"}`);
    const g = mem.ground && s0.items.find((x) => x.key === mem.ground.key);
    check("manual ground offset kept", !!g && Math.abs(center(g.bounds)[1] - mem.ground.y) < 2, g ? `ground ${mem.ground.key} at ${center(g.bounds)[1].toFixed(1)} (dragged to ${mem.ground.y.toFixed(1)})` : "ground via not found");
    const annotations = (s0.i.otherNodes as any[]).filter((n) => n.type === "path");
    check("red marks cleaned up", annotations.length === 0, `${annotations.length} pen paths left`);
    const before = ovOf(s0);
    const btn = await ironClickNamed(h, /reset/i);
    if (!btn) { check("Reset Overrides clicks", false, "no node named like reset"); return; }
    const s1 = await ironState(h);
    const cleared = s1.i.overrides.every((o: any) => Object.keys(o.entries ?? {}).length === 0);
    check("Reset Overrides clears drags", cleared && before !== ovOf(s1), `overrides ${before} → ${ovOf(s1)}`);
    await h.shot(join(dir, `human-reset.png`));
    await ironKey(h, "Meta+z");
    const s2 = await ironState(h);
    check("Cmd+Z undoes the reset", ovOf(s2) === before, `overrides after undo ${ovOf(s2)}`);
  } else {
    const gone = await Promise.all((mem.marked ?? []).map((m: any) => h.eval(`const els = document.elementsFromPoint(${m.at[0]}, ${m.at[1]}).filter(e => e.closest('svg') && !['svg','line','polyline'].includes(e.tagName)); return els.filter(e => (e.getBoundingClientRect().width < 60)).length === 0`)));
    check("marked vias removed", gone.length > 0 && gone.every(Boolean), `nothing small left at ${json((mem.marked ?? []).map((m: any) => m.at.map(Math.round)))}: ${json(gone)}`);
    if (mem.ground) {
      const at = mem.ground.at, y = mem.ground.y;
      const here = (await h.eval(`return document.elementsFromPoint(${at[0]}, ${y}).some(e => e.closest('svg') && e.getBoundingClientRect().width < 60 && e.tagName !== 'svg')`)) as boolean;
      check("manual ground offset kept", here, here ? `a via is still at the dragged spot (${Math.round(at[0])}, ${Math.round(y)}) after reload` : `nothing at the dragged spot (${Math.round(at[0])}, ${Math.round(y)}) after reload`);
    }
    const t0 = (await h.eval(`return __text()`)) as string;
    const hash0 = await aShot(h, join(dir, "human-reset-before.png"));
    const box = (await h.eval(`const el = [...document.querySelectorAll('button, [role=button], input[type=button], input[type=checkbox], label, a')].find(e => /reset/i.test(e.textContent + ' ' + (e.value ?? '') + ' ' + (e.getAttribute('aria-label') ?? ''))); if (!el) return null; const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]`)) as number[] | null;
    if (!box) { check("Reset Overrides clicks", false, "no button labelled reset"); return; }
    await h.mouse([{ t: "click", x: box[0], y: box[1] }, { t: "wait", ms: 700 }]);
    const hash1 = await aShot(h, join(dir, "human-reset.png"));
    check("Reset Overrides clears drags", hash1 !== hash0, hash1 !== hash0 ? "the page changed on click" : "nothing changed on click");
    await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 600 }]);
    const hash2 = await aShot(h, join(dir, "human-reset-undo.png"));
    const t2 = (await h.eval(`return __text()`)) as string;
    check("Cmd+Z undoes the reset", hash2 === hash0 || t2 === t0 && hash2 !== hash1, hash2 === hash0 ? "back to before the reset" : hash2 === hash1 ? "unchanged by Cmd+Z" : "changed, but not back to before");
  }
}

async function linkedViews(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  if (arm === "b") {
    const s0 = await ironState(h);
    const threeD = (s: typeof s0) => json(s.items.filter((x) => x.kind === "mesh3d").map((x) => [x.key, x.bounds]));
    const twoD = (s: typeof s0) => json(s.items.filter((x) => x.kind !== "mesh3d").map((x) => [x.key, x.bounds]));
    const sl = await ironSlider(h, /pitch/i);
    if (!sl) check("pitch slider", false, "no slider named pitch");
    else {
      const v = Math.max(sl.min, sl.value - (sl.max - sl.min) * 0.2);
      await ironDrag(h, [along(sl.x, sl.w, sl.min, sl.max, sl.value, 0), sl.y + sl.h / 2], [along(sl.x, sl.w, sl.min, sl.max, v, 0), sl.y + sl.h / 2]);
      const s1 = await ironState(h);
      check("pitch drives 2D", twoD(s1) !== twoD(s0), twoD(s1) !== twoD(s0) ? "2D scene changed" : "2D unchanged");
      check("pitch drives 3D", threeD(s1) !== threeD(s0), threeD(s1) !== threeD(s0) ? "3D scene changed" : "3D unchanged");
      check("pitch drives the plot", json(s1.data) !== json(s0.data), "model data changed (plot marker: see screenshot)");
      await h.shot(join(dir, "human-pitch.png"));
    }
    const s1 = await ironState(h);
    const via = s1.items.filter((x) => x.drag && x.kind !== "mesh3d").sort((a, b) => a.bounds[0] - b.bounds[0])[0];
    if (!via) { check("2D via handle drags", false, "no draggable 2D item"); return; }
    const c = center(via.bounds);
    const r = await ironDrag(h, c, [c[0], c[1] + 30]);
    const s2 = await ironState(h);
    check("2D via handle drags", twoD(s2) !== twoD(s1), `${via.key}`, r.frames);
    check("3D follows the 2D drag", threeD(s2) !== threeD(s1), threeD(s2) !== threeD(s1) ? "3D scene changed" : "3D unchanged");
    await h.shot(join(dir, "human-via.png"));
    await ironKey(h, "Meta+z");
    const s3 = await ironState(h);
    check("Cmd+Z reverts 2D and 3D together", twoD(s3) === twoD(s1) && threeD(s3) === threeD(s1), `2D ${twoD(s3) === twoD(s1) ? "back" : "differs"}, 3D ${threeD(s3) === threeD(s1) ? "back" : "differs"}`);
    // Leave one manual override for the durability check.
    await ironDrag(h, c, [c[0], c[1] + 30]);
    const s4 = await ironState(h);
    mem.durable = { overrides: ovOf(s4), sliders: json(s4.i.sliders.map((x: any) => [x.name, x.value])), key: via.key };
  } else {
    const shotAll = () => aShot(h, join(dir, "tmp.png"));
    const canvas = () => aCanvasHash(h, join(dir, "tmp-canvas.png"));
    const t0 = (await h.eval(`return __text()`)) as string, c0 = await canvas(), a0 = await shotAll();
    check("3D view present", c0 !== null, c0 ? "a canvas" : "no canvas on the page");
    const sl = (await h.eval(`return __slider("pitch")`)) as any;
    if (!sl) check("pitch slider", false, "no <input type=range> labelled pitch");
    else {
      const v = Math.max(sl.min, sl.value - (sl.max - sl.min) * 0.2);
      const y = (sl.box[1] + sl.box[3]) / 2, w = sl.box[2] - sl.box[0];
      await aDrag(h, [along(sl.box[0], w, sl.min, sl.max, sl.value, 8), y], [along(sl.box[0], w, sl.min, sl.max, v, 8), y]);
      const a1 = await shotAll(), c1 = await canvas();
      check("pitch drives 2D", a1 !== a0, a1 !== a0 ? "page changed" : "page unchanged");
      check("pitch drives 3D", c1 !== c0, c1 !== c0 ? "canvas changed" : "canvas unchanged");
      check("pitch drives the plot", null, "see human-pitch.png");
      await h.shot(join(dir, "human-pitch.png"));
    }
    const c1 = await canvas(), a1 = await shotAll();
    const vias = dedupe((await h.eval(`return __draggable()`)) as any[]);
    const via = vias[0];
    if (!via) { check("2D via handle drags", false, "nothing with a drag cursor"); return; }
    const c = center(via.box);
    const r = await aDrag(h, c, [c[0], c[1] + 30]);
    const c2 = await canvas(), a2 = await shotAll();
    check("2D via handle drags", a2 !== a1, via.sel, r.frames);
    check("3D follows the 2D drag", c2 !== c1, c2 !== c1 ? "canvas changed" : "canvas unchanged");
    await h.shot(join(dir, "human-via.png"));
    await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 600 }]);
    const c3 = await canvas(), a3 = await shotAll();
    check("Cmd+Z reverts 2D and 3D together", c3 === c1 && a3 === a1, `page ${a3 === a1 ? "back" : "differs"}, canvas ${c3 === c1 ? "back" : "differs"}`);
    await aDrag(h, c, [c[0], c[1] + 30]);
    mem.durable = { at: c, y: c[1] + 30, slider: sl ? await h.eval(`return __value(${json(sl.sel)})`) : null, sel: sl?.sel };
    void t0;
  }
}

async function durability(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  if (!mem.durable) { check("durable", false, "nothing recorded at t2h1"); return; }
  if (arm === "b") {
    const s = await ironState(h);
    check("manual override kept", ovOf(s).includes(mem.durable.key), `overrides now ${ovOf(s)} (was ${mem.durable.overrides})`);
    const sl = json(s.i.sliders.map((x: any) => [x.name, x.value]));
    check("slider positions kept", sl === mem.durable.sliders || /pitch/.test(sl) && JSON.parse(sl).find((x: any) => /pitch/i.test(x[0]))?.[1] === JSON.parse(mem.durable.sliders).find((x: any) => /pitch/i.test(x[0]))?.[1], `sliders ${sl} (were ${mem.durable.sliders}; boardThickness was set by the agent)`);
  } else {
    const here = (await h.eval(`return document.elementsFromPoint(${mem.durable.at[0]}, ${mem.durable.y}).some(e => e.closest('svg') && e.getBoundingClientRect().width < 60 && e.tagName !== 'svg')`)) as boolean;
    check("manual override kept", here, here ? "the dragged handle is still where it was left" : "the dragged handle is back at its default after reload");
    const v = mem.durable.sel ? await h.eval(`return __slider("pitch")?.value ?? null`) : null;
    check("slider positions kept", v !== null && Math.abs((v as number) - mem.durable.slider) < 1e-6, `pitch ${v} (was ${mem.durable.slider})`);
  }
  await h.shot(join(dir, "human-durability.png"));
}
