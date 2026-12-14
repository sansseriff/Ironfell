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
import { locate, type Candidate } from "./locate";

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
  // 3D items' full poses (bounds hold only x, y): their scene records' p3/r3/s3.
  return h.eval(`const i = await __iron.code.index(); const items = await __iron.code.sceneItems(); const data = {};
    for (const m of i.codeModels) data[m.id] = (await __iron.code.get(m.id)).data;
    const v = await __iron.command({ op: 'leaf_json', nodes: i.codeModels.map(m => m.id), leaf: 'query.value' });
    const poses = {}; for (const [m, val] of Object.entries(v)) for (const r of (val?.scene ?? [])) if (r.p3) poses[m + ':' + r.key] = [r.p3, r.r3, r.s3];
    for (const it of items) if (it.kind === 'mesh3d') it.bounds = poses[it.model + ':' + it.key] ?? it.bounds;
    return { i, items, data }`) as Promise<{ i: any; items: any[]; data: Record<string, unknown> }>;
}
// The study's overrides: lets on a page (a library part's own record-valued lets have no page).
const pageOverrides = (s: { i: any }) => (s.i.overrides as any[]).filter((o) => o.composition);
const ovOf = (s: { i: any }) => json(pageOverrides(s).map((o: any) => o.entries));
const named = (re: RegExp) => (x: any) => re.test(`${x.key ?? ""} ${x.name ?? ""} ${json(x.meta ?? {})}`);
async function ironSlider(h: PageHost, re: RegExp) {
  const s = await ironState(h);
  const sl = s.i.sliders.find((x: any) => re.test(`${x.name} ${x.label ?? ""}`));
  if (!sl) return null;
  // Where it is drawn (a stack or grid places it, so its own transform says little).
  const b = await h.eval(`return (await __iron.code.tree(${json(sl.id)}, { depth: 0, includeBounds: true })).bounds`) as number[] | null;
  if (!b) return null;
  // The bounds also hold the label above and the value to the right: the track is its size, at the bottom left.
  const node = await h.eval(`return await __iron.code.get(${json(sl.id)})`) as any;
  const leaf = (k: string, d: number) => (node.leaves?.[k]?.resolved as number | undefined) ?? d;
  const w = leaf("size.w", b[2] - b[0]), hh = leaf("size.h", 24);
  return { ...sl, x: b[0], y: b[3] - hh, w, h: hh };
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
    // The wait keeps the focus click out of the pen's frame: a click and the
    // tool key landing in one frame made the click the stroke's first point.
    await h.mouse([{ t: "click", x: r.x + r.width - 30, y: r.y + r.height - 30 }, { t: "wait", ms: 200 }, { t: "key", key: "Escape" }, { t: "key", key: "p" }, { t: "wait", ms: 250 },
      { t: "pclick", x: r.x + p[0], y: r.y + p[1] }, { t: "pclick", x: r.x + q[0], y: r.y + q[1] }, { t: "key", key: "Enter" }, { t: "wait", ms: 250 }, { t: "key", key: "Escape" }, { t: "key", key: "v" }]);
  }
  const made = ((await ironState(h)).i.otherNodes as any[]).filter((n) => n.type === "path" && !before.has(n.id)).map((n) => n.id);
  if (made.length) await h.eval(`return await __iron.edit(${json(`<edit>${made.map((id) => `<set id="${id}" stroke.color="#e03131" stroke.width="2.5"/>`).join("")}</edit>`)}, 'red marks')`);
  return made;
}
async function ironClickNamed(h: PageHost, re: RegExp) {
  const s = await ironState(h);
  // Placed parts (std:button, std:clock) and other named nodes; the copy drawn
  // on top (the last made) is the one a person clicks.
  const cand = [...((s.i.placed ?? []) as any[]), ...(s.i.otherNodes as any[])].filter((n) => re.test(`${n.name ?? ""} ${n.inputs?.label ?? ""} ${n.inputs?.text ?? ""}`)).reverse()
    .sort((a, b) => (a.def ? 0 : a.type === "group" ? 1 : 2) - (b.def ? 0 : b.type === "group" ? 1 : 2));
  for (const n of cand) {
    const b = await h.eval(`return (await __iron.code.tree(${json(n.id)}, { depth: 0, includeBounds: true })).bounds`) as number[] | null;
    if (!b) continue;
    const r = await viewer(h);
    const cx = r.x + (b[0] + b[2]) / 2, cy = r.y + (b[1] + b[3]) / 2;
    await h.mouse([{ t: "move", x: cx, y: cy }, { t: "wait", ms: 150 }, { t: "down" }, { t: "wait", ms: 80 }, { t: "up" }, { t: "wait", ms: 700 }]);
    return n;
  }
  return null;
}

// ---- Arm A (standalone HTML) -------------------------------------------------

const A_LIB = `
const text = el => [el.id, el.getAttribute('class'), el.getAttribute('name'), el.getAttribute('aria-label'), el.title, ...[...el.attributes].filter(a => a.name.startsWith('data-')).map(a => a.name + '=' + a.value)].join(' ');
// Text nodes joined by spaces: <label>R</label><span>kΩ</span> reads "R kΩ", not "RkΩ".
const words = el => { const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT); const out = []; while (w.nextNode()) out.push(w.currentNode.nodeValue.trim()); return out.filter(Boolean).join(' '); };
const labelOf = el => { const l = el.id && document.querySelector('label[for="' + el.id + '"]'); let s = (l?.textContent ?? '') + ' ' + text(el); let p = el.parentElement; for (let i = 0; i < 3 && p; i++, p = p.parentElement) s += ' ' + words(p).slice(0, 80); return s; };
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
// The visible control a person would click, labelled re: on screen and on top at its centre (a stale copy underneath loses).
window.__button = (re) => { const R = new RegExp(re, 'i'); const all = [...document.querySelectorAll('button, [role=button], input[type=button], input[type=checkbox], label, a')].filter(visible).filter(e => R.test(e.textContent + ' ' + (e.value ?? '') + ' ' + (e.getAttribute('aria-label') ?? '') + ' ' + (e.title ?? ''))); const top = e => { const r = e.getBoundingClientRect(); const at = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return !!at && (e === at || e.contains(at) || at.contains(e)); }; const el = all.find(top) ?? all[0]; if (!el) return null; const r = el.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; };
window.__boxOf = s => { const el = document.querySelector(s); return el ? box(el) : null; };
// The main diagram: the largest visible SVG; its small shapes are the candidates a person could grab.
const diagram = () => [...document.querySelectorAll('svg')].filter(visible).map(s => [s, s.getBoundingClientRect()]).sort((a, b) => b[1].width * b[1].height - a[1].width * a[1].height)[0]?.[0];
const smallIn = (root, max = 60) => root ? [...root.querySelectorAll('circle, ellipse, rect, path, use, polygon')].filter(visible).filter(el => { const [l, t, r, b] = box(el); return r - l >= 4 && b - t >= 4 && r - l <= max && b - t <= max; }) : [];
// Where a press reaches the shape itself (not something drawn over it): its centre, else along its middle.
const grabPoint = (el, l, t, r, b) => { for (const fy of [0.5, 0.35, 0.65, 0.2, 0.8, 0.1, 0.9]) for (const fx of [0.5, 0.3, 0.7]) { const x = l + (r - l) * fx, y = t + (b - t) * fy; const hit = document.elementFromPoint(x, y); if (hit && (hit === el || el.contains(hit))) return [x, y]; } return [(l + r) / 2, (t + b) / 2]; };
window.__cands = (max) => { const out = []; for (const el of smallIn(diagram(), max)) { const [l, t, r, b] = box(el); const c = grabPoint(el, l, t, r, b); if (out.some(o => Math.hypot(o.x - c[0], o.y - c[1]) < 4)) { const o = out.find(o => Math.hypot(o.x - c[0], o.y - c[1]) < 4); if (r - l > o.w) Object.assign(o, { w: r - l, h: b - t }); continue; } const cs = getComputedStyle(el); out.push({ i: out.length, x: c[0], y: c[1], w: r - l, h: b - t, fill: cs.fill, stroke: cs.stroke, hint: (text(el) + ' ' + (el.closest('g') ? text(el.closest('g')) : '')).replace(/data-bench-id=\S+/g, '').trim().slice(0, 80) }); } return out; };
window.__cursorAt = (x, y) => { for (let el = document.elementFromPoint(x, y); el; el = el.parentElement) { const c = getComputedStyle(el).cursor; if (c && c !== 'auto') return c; } return 'auto'; };
// Small shapes of about size w centred within r px of (x, y).
window.__near = (x, y, r, w) => smallIn(document.body).map(box).filter(([l, t, rr, b]) => Math.hypot((l + rr) / 2 - x, (t + b) / 2 - y) <= r && (!w || Math.abs((rr - l) - w) <= Math.max(3, w * 0.35))).map(([l, t, rr, b]) => [(l + rr) / 2, (t + b) / 2]);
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
/** Arm A's vias: the diagram's small shapes the page shows a drag cursor over,
 *  then by name, else by a look at the page (locate.ts). */
async function aDraggables(h: PageHost, max = 60) {
  const cands = ((await h.eval(`return __cands(${max})`)) as Candidate[]).slice(0, 150);
  const out: Candidate[] = [];
  for (const c of cands) {
    await h.mouse([{ t: "move", x: c.x, y: c.y }, { t: "wait", ms: 25 }]);
    const cur = (await h.eval(`return __cursorAt(${c.x}, ${c.y})`)) as string;
    if (/grab|move|resize|all-scroll/.test(cur)) out.push(Object.assign(c, { cursor: cur }));
  }
  await h.mouse([{ t: "move", x: 5, y: 5 }]);
  // A diagram that pans shows "grab" everywhere: where shapes show their own resize/move cursor, those are the handles.
  const own = out.filter((c: any) => /resize|move/.test(c.cursor));
  return own.length ? own : out;
}
async function aVias(h: PageHost, kind: "signal" | "ground" | "any", dir: string, mem: Memory) {
  const drag = await aDraggables(h);
  if (kind === "any") return { vias: drag, how: "drag cursor" };
  const re = kind === "signal" ? /sig/i : /gnd|ground/i;
  const named = drag.filter((c) => re.test(c.hint ?? ""));
  if (named.length) return { vias: named, how: "drag cursor + name" };
  if (!drag.length) return { vias: [], how: "no shape shows a drag cursor" };
  const shot = join(dir, `locate-${kind}.png`);
  await h.shot(shot);
  const ids = await locate(`Which of these candidates are ${kind} vias (not pads, not ${kind === "signal" ? "ground" : "signal"} vias)?`, shot, drag);
  (mem.locator ??= []).push({ kind, arm: "a", ids });
  return { vias: drag.filter((c) => ids.includes(c.i)), how: "drag cursor + located by eye" };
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
/** Pixels whose colour moved by more than 40 levels between two PNG screenshots, decoded in the page. */
async function pixelsChanged(h: PageHost, a: string, b: string) {
  return (await h.eval(`const img = async (s) => createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob());
    const [x, y] = [await img(${json(a)}), await img(${json(b)})];
    const px = (bm) => { const c = new OffscreenCanvas(bm.width, bm.height), g = c.getContext('2d'); g.drawImage(bm, 0, 0); return g.getImageData(0, 0, bm.width, bm.height).data; };
    const [p, q] = [px(x), px(y)]; let n = 0;
    for (let i = 0; i < p.length; i += 4) if (Math.max(Math.abs(p[i] - q[i]), Math.abs(p[i + 1] - q[i + 1]), Math.abs(p[i + 2] - q[i + 2])) > 40) n++;
    return n`)) as number;
}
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
      case "t3h1": await lensDrag(arm, h, dir, mem, check, true); break;
      case "t3h2": await clickAndUndo(/optimi[sz]e/i, "Optimize", arm, h, dir, mem, check); break;
      case "t3h3": await animation(arm, h, dir, mem, check); break;
      case "t3h4": await lensDrag(arm, h, dir, mem, check, false); break;
      case "t4h1": await animation(arm, h, dir, mem, check); await frameRate(arm, h, check); await sliderNudge(/temp|^T$|\bT\b/i, arm, h, dir, check, "temperature slider"); break;
      case "t4h2": await clickOnly(/quench/i, "Quench", arm, h, dir, check); await paint(arm, h, dir, check); break;
      case "t5h1": case "t5h2": await sliderNudge(/\bR\b|resist/i, arm, h, dir, check, "R slider", true); break;
      case "t5h3": await clickAndUndo(/resample|re-?run|monte/i, "Resample", arm, h, dir, mem, check); break;
      case "t4h3": await clickOnly(/^(?!.*stop).*sweep/i, "Sweep", arm, h, dir, check); await Bun.sleep(3000); await h.shot(join(dir, "human-sweep-3s.png")); await Bun.sleep(5000); await h.shot(join(dir, "human-sweep-8s.png")); check("sweep fills its plots", null, "see human-sweep-3s.png and -8s.png"); break;
    }
  } catch (e) {
    check("step ran", false, `harness error: ${e instanceof Error ? e.message : e}`);
  }
  return out;
}

const id = (label: string) => label.toLowerCase().replace(/\W+/g, "-");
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
    const found = await aVias(h, kind === "any" ? "any" : "signal", dir, mem);
    const vias = found.vias.sort((a, b) => a.x - b.x || a.y - b.y);
    const via = vias[Math.min(1, vias.length - 1)];
    if (!via) { check("via drags vertically", false, `no signal via found (${found.how})`); return; }
    const t0 = (await h.eval(`return __text()`)) as string;
    const c = [via.x, via.y];
    const r = await aDrag(h, c, [c[0], c[1] + 40], () => h.eval(`return __text()`));
    const at = (y: number, rad: number) => h.eval(`return __near(${c[0]}, ${y}, ${rad}, ${via.w})`) as Promise<number[][]>;
    const moved = await at(c[1] + 40, 16);
    const dy = moved.length ? moved[0][1] - c[1] : NaN;
    check("via drags vertically", moved.length > 0, `${found.how}, via at (${Math.round(c[0])}, ${Math.round(c[1])}): ${moved.length ? `now ${dy.toFixed(1)} px lower` : "no via 25–55 px below after the drag"}`, r.frames);
    check("readout updates live during via drag", r.during !== t0, r.during !== t0 ? "page text changed mid-drag" : "page text unchanged mid-drag");
    await h.shot(join(dir, `human-via-drag.png`));
    await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 600 }]);
    const back = await at(c[1], 3), still = await at(c[1] + 40, 16);
    const t2 = (await h.eval(`return __text()`)) as string;
    check("Cmd+Z undoes the drag", back.length > 0 && !still.length, `${back.length ? "via back in place" : "no via at its old place"}${still.length ? ", one still below" : ""}; page text ${t2 === t0 ? "restored" : "differs (selection shown?)"}`);
  }
}

async function groundDragAndMarks(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  if (arm === "b") {
    const s0 = await ironState(h);
    let ground = s0.items.filter((x) => x.drag && named(/gnd|ground/i)(x));
    if (!ground.length) {
      // Keys and meta say nothing: look, as for Arm A.
      const r = await viewer(h);
      const drag = s0.items.filter((x) => x.drag && x.kind !== "mesh3d");
      const cands: Candidate[] = drag.map((x, i) => ({ i, x: r.x + center(x.bounds)[0], y: r.y + center(x.bounds)[1], w: x.bounds[2] - x.bounds[0], h: x.bounds[3] - x.bounds[1], hint: x.key }));
      const shot = join(dir, "locate-ground.png");
      await h.shot(shot);
      const ids = await locate("Which of these candidates are ground vias (not pads, not signal vias)?", shot, cands);
      ground = drag.filter((_, i) => ids.includes(i));
    }
    ground.sort((a, b) => a.bounds[0] - b.bounds[0] || a.bounds[1] - b.bounds[1]);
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
    const targets = new Set((delta.annotations as any[]).map((a) => a.target).filter(Boolean));
    check("red X marks drawn", strokes.length === 2 * marked.length, `${strokes.length} pen strokes over ${marked.map((m) => m.key).join(", ")}`);
    check("marks resolve to the vias (humanDelta)", marked.every((m) => targets.has(m.key)), `targets: ${[...targets].join(", ") || "none"}`);
    mem.marked = marked.map((m) => m.key);
    await h.shot(join(dir, `human-marks.png`));
  } else {
    const fg = await aVias(h, "ground", dir, mem);
    const ground = fg.vias.sort((a, b) => a.x - b.x || a.y - b.y);
    const g = ground[Math.min(1, ground.length - 1)];
    if (!g) check("ground via drags", false, `no ground via found (${fg.how})`);
    else {
      const c = [g.x, g.y];
      const r = await aDrag(h, c, [c[0], c[1] + 20]);
      const moved = (await h.eval(`return __near(${c[0]}, ${c[1] + 20}, 8, ${g.w})`)) as number[][];
      check("ground via drags", moved.length > 0, `${fg.how}, at (${Math.round(c[0])}, ${Math.round(c[1])}): ${moved.length ? "now 20 px lower" : "no via 12–28 px below after the drag"}`, r.frames);
      mem.ground = { at: c, y: c[1] + 20, w: g.w, hint: g.hint };
    }
    const fs = await aVias(h, "signal", dir, mem);
    const sig = fs.vias.sort((a, b) => a.y - b.y || a.x - b.x);
    const marked = [sig[0], sig[2]].filter(Boolean);
    const tools = (await h.eval(`return [...document.querySelectorAll('button, [role=button], input, label')].map(e => e.textContent + ' ' + (e.getAttribute('aria-label') ?? '') + ' ' + (e.id ?? '')).filter(t => /annot|draw|pen|redline|mark|sketch/i.test(t))`)) as string[];
    check("red X marks drawn", null, tools.length ? `the page offers ${json(tools)}, but nothing for drawing on arbitrary items was asked for; described in words instead` : "a standalone page has no way to draw on it unless the agent built one; described in words instead");
    mem.marked = marked.map((m) => ({ at: [m.x, m.y], w: m.w }));
    const where = (m: Candidate) => `at about (${Math.round(m.x)}, ${Math.round(m.y)}) px in the window${m.hint ? ` [${m.hint}]` : ""}`;
    mem.notes.push(`(I couldn't draw on the page, so in words: the two vias I marked with red X's are the signal vias ${marked.map(where).join(" and ")}. My manual ground-via drag was 20 px down on the ground via ${g ? where(g) : "(none found)"}. I reloaded the page after your last change.)`);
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
    const cleared = pageOverrides(s1).every((o: any) => Object.keys(o.entries ?? {}).length === 0);
    check("Reset Overrides clears drags", cleared && before !== ovOf(s1), `overrides ${before} → ${ovOf(s1)}`);
    await h.shot(join(dir, `human-reset.png`));
    await ironKey(h, "Meta+z");
    const s2 = await ironState(h);
    check("Cmd+Z undoes the reset", ovOf(s2) === before, `overrides after undo ${ovOf(s2)}`);
  } else {
    const gone = await Promise.all((mem.marked ?? []).map(async (m: any) => ((await h.eval(`return __near(${m.at[0]}, ${m.at[1]}, 5, ${m.w})`)) as number[][]).length === 0));
    check("marked vias removed", gone.length > 0 && gone.every(Boolean), `nothing small left at ${json((mem.marked ?? []).map((m: any) => m.at.map(Math.round)))}: ${json(gone)}`);
    if (mem.ground) {
      const at = mem.ground.at, y = mem.ground.y;
      const here = ((await h.eval(`return __near(${at[0]}, ${y}, 4, ${mem.ground.w})`)) as number[][]).length > 0;
      check("manual ground offset kept", here, here ? `a via is still at the dragged spot (${Math.round(at[0])}, ${Math.round(y)}) after reload` : `nothing at the dragged spot (${Math.round(at[0])}, ${Math.round(y)}) after reload`);
    }
    const t0 = (await h.eval(`return __text()`)) as string;
    const hash0 = await aShot(h, join(dir, "human-reset-before.png"));
    const box = (await h.eval(`return __button('reset')`)) as number[] | null;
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
    const vias = (await aVias(h, "any", dir, mem)).vias;
    const via = vias[0];
    if (!via) { check("2D via handle drags", false, "nothing in the 2D diagram shows a drag cursor"); return; }
    const c = [via.x, via.y];
    const r = await aDrag(h, c, [c[0], c[1] + 30]);
    const c2 = await canvas(), a2 = await shotAll();
    check("2D via handle drags", a2 !== a1, `handle at (${Math.round(c[0])}, ${Math.round(c[1])})`, r.frames);
    check("3D follows the 2D drag", c2 !== c1, c2 !== c1 ? "canvas changed" : "canvas unchanged");
    await h.shot(join(dir, "human-via.png"));
    const t1 = (await h.eval(`return __text()`)) as string;
    await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 600 }]);
    const c3 = await canvas(), t3 = (await h.eval(`return __text()`)) as string;
    const back = ((await h.eval(`return __near(${c[0]}, ${c[1]}, 3, ${via.w})`)) as number[][]).length > 0;
    // Pixels are too strict (hover state, WebGL noise): the handle back in place, the text as before, and the 3D view changed again.
    const t0b = a1 && (await Promise.resolve(t1));
    check("Cmd+Z reverts 2D and 3D together", back && c3 !== c2, `handle ${back ? "back in place" : "not back"}; 3D ${c3 !== c2 ? "changed back" : "unchanged by Cmd+Z"}; text ${t3 !== t1 ? "changed" : "unchanged"}`);
    void t0b;
    await aDrag(h, c, [c[0], c[1] + 30]);
    mem.durable = { at: c, y: c[1] + 30, w: via.w, slider: sl ? await h.eval(`return __value(${json(sl.sel)})`) : null, sel: sl?.sel };
    void t0;
  }
}

async function durability(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  if (!mem.durable) { check("durable", false, "nothing recorded at t2h1"); return; }
  if (arm === "b") {
    const s = await ironState(h);
    const kept = ovOf(s) === mem.durable.overrides && mem.durable.overrides !== json([{}]);
    check("manual override kept", kept, `overrides now ${ovOf(s)} (was ${mem.durable.overrides})`);
    const sl = json(s.i.sliders.map((x: any) => [x.name, x.value]));
    check("slider positions kept", sl === mem.durable.sliders || /pitch/.test(sl) && JSON.parse(sl).find((x: any) => /pitch/i.test(x[0]))?.[1] === JSON.parse(mem.durable.sliders).find((x: any) => /pitch/i.test(x[0]))?.[1], `sliders ${sl} (were ${mem.durable.sliders}; boardThickness was set by the agent)`);
  } else {
    const here = ((await h.eval(`return __near(${mem.durable.at[0]}, ${mem.durable.y}, 5, ${mem.durable.w})`)) as number[][]).length > 0;
    check("manual override kept", here, here ? "the dragged handle is still where it was left" : "the dragged handle is back at its default after reload");
    const v = mem.durable.sel ? await h.eval(`return __slider("pitch")?.value ?? null`) : null;
    check("slider positions kept", v !== null && Math.abs((v as number) - mem.durable.slider) < 1e-6, `pitch ${v} (was ${mem.durable.slider})`);
  }
  await h.shot(join(dir, "human-durability.png"));
}

// ---- Task 3: the optical bench ---------------------------------------------------

/** What the study shows, to compare before and after: B its models' data and drawing, A its text and pixels. */
async function look(arm: Arm, h: PageHost, dir: string) {
  if (arm === "b") {
    const s = await ironState(h);
    // Code models' data, placed parts' resolved inputs (readouts, kernels) and slider values.
    const state = json([s.data, (s.i.placed ?? []).map((p: any) => p.inputs), s.i.sliders.map((x: any) => x.value)]);
    return { all: json([state, s.items.map((x) => x.bounds)]), state, d3: json(s.items.filter((x) => x.kind === "mesh3d").map((x) => x.bounds)), s }; }
  const text = (await h.eval(`return __text()`)) as string;
  const shot = await aShot(h, join(dir, "tmp.png"));
  // state: what undo must restore (the readouts); pixels also carry hover and selection.
  return { all: text + shot, state: text, d3: (await aCanvasHash(h, join(dir, "tmp-canvas.png"))) ?? "", s: null as any };
}

/** Drag lens 2 (t3h1, then Cmd+Z) or lens 1 (t3h4, with 3D following) 30 px along the axis. */
async function lensDrag(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C, undo: boolean) {
  const which = undo ? "lens 2" : "lens 1";
  const question = `Which ONE candidate is the handle that moves ${which} (the ${undo ? "second" : "first"} lens from the light source) along the optical axis? Not a curvature handle.`;
  let from: number[] | null = null, how = "";
  if (arm === "b") {
    const s0 = await ironState(h);
    const r = await viewer(h);
    const drag = s0.items.filter((x) => x.drag && x.kind !== "mesh3d");
    const named2 = drag.filter((x) => new RegExp(`lens.?${undo ? 2 : 1}|l${undo ? 2 : 1}\\b`, "i").test(`${x.key} ${json(x.meta ?? {})}`) && !/curv|radius|r[12]\b|surf|s\d/i.test(x.key));
    let pick = named2[0];
    how = pick ? `by key ${pick.key}` : "";
    if (!pick && drag.length) {
      const cands: Candidate[] = drag.map((x, i) => ({ i, x: r.x + center(x.bounds)[0], y: r.y + center(x.bounds)[1], w: x.bounds[2] - x.bounds[0], h: x.bounds[3] - x.bounds[1], hint: x.key }));
      const shot = join(dir, `locate-${which.replace(" ", "")}.png`);
      await h.shot(shot);
      const ids = await locate(question, shot, cands);
      pick = drag[ids[0]];
      how = pick ? `by eye: ${pick.key}` : "";
    }
    if (pick) from = center(pick.bounds);
  } else {
    // Lens bodies are large: consider shapes up to 300 px.
    const drag = await aDraggables(h, 300);
    const shot = join(dir, `locate-${which.replace(" ", "")}.png`);
    await h.shot(shot);
    const ids = await locate(question, shot, drag);
    const c = drag.find((x) => x.i === ids[0]);
    if (c) { from = [c.x, c.y]; how = `by eye at (${Math.round(c.x)}, ${Math.round(c.y)})`; }
  }
  if (!from) { check(`${which} drags along the axis`, false, "no handle for it found"); return; }
  const before = await look(arm, h, dir);
  const r = arm === "b" ? await ironDrag(h, from, [from[0] + 30, from[1]], async () => (await look(arm, h, dir)).all) : await aDrag(h, from, [from[0] + 30, from[1]], async () => (await look(arm, h, dir)).all);
  const after = await look(arm, h, dir);
  check(`${which} drags along the axis`, after.all !== before.all, `${how}: ${after.all !== before.all ? "the study changed" : "nothing changed"}`, r.frames);
  check(`spot and readouts update live (${which})`, r.during !== before.all, r.during !== before.all ? "changed mid-drag" : "unchanged mid-drag");
  await h.shot(join(dir, `human-${which.replace(" ", "")}.png`));
  if (undo) {
    arm === "b" ? await ironKey(h, "Meta+z") : await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 3000 }]); // transient status messages clear
    const back = await look(arm, h, dir);
    check("Cmd+Z undoes the lens drag", back.state === before.state, back.state === before.state ? "readouts back to before" : "readouts differ from before");
  } else {
    check("3D follows the 2D lens drag", after.d3 !== "" && after.d3 !== before.d3, after.d3 === "" ? "no 3D view" : after.d3 !== before.d3 ? "3D changed" : "3D unchanged");
  }
}

async function clickAndUndo(re: RegExp, label: string, arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  const before = await look(arm, h, dir);
  let clicked = false;
  if (arm === "b") clicked = !!(await ironClickNamed(h, re));
  else {
    const at = (await h.eval(`return __button(${json(re.source)})`)) as number[] | null;
    if (at) { await h.mouse([{ t: "click", x: at[0], y: at[1] }, { t: "wait", ms: 1500 }]); clicked = true; }
  }
  if (!clicked) { check(`${label} button`, false, `nothing labelled ${re}`); return; }
  await Bun.sleep(800);
  const after = await look(arm, h, dir);
  check(`${label} changes the design`, after.all !== before.all, after.all !== before.all ? "changed" : "nothing changed");
  await h.shot(join(dir, `human-${label.toLowerCase()}.png`));
  arm === "b" ? await ironKey(h, "Meta+z") : await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 3000 }]); // transient status messages clear
  const back = await look(arm, h, dir);
  check(`Cmd+Z undoes ${label}`, back.state === before.state, back.state === before.state ? "readouts back to before" : "readouts differ from before");
}

async function animation(arm: Arm, h: PageHost, dir: string, mem: Memory, check: C) {
  const twice = async () => {
    if (arm === "b") { const a = await look(arm, h, dir); await Bun.sleep(700); const b = await look(arm, h, dir); return a.all !== b.all; }
    // Arm A: page text, or pixels beyond compositor noise (button borders flicker by a few levels).
    const t0 = await h.eval(`return __text()`), p0 = readFileSync(await h.shot(join(dir, "tmp-a.png"))).toString("base64");
    await Bun.sleep(700);
    const t1 = await h.eval(`return __text()`), p1 = readFileSync(await h.shot(join(dir, "tmp-b.png"))).toString("base64");
    return t0 !== t1 || (await pixelsChanged(h, p0, p1)) > 50;
  };
  let moving = await twice();
  const toggle = async () => arm === "b" ? !!((await ironClickNamed(h, /play|pause|▶|clock/i)) ?? (await ironClickNamed(h, /animat|sweep/i)))
    : await (async () => { const at = (await h.eval(`return __button(${json(String.raw`\b(play|pause)\b|▶|⏸|❚❚|\banimat|\bsweep`)})`)) as number[] | null; if (at) await h.mouse([{ t: "click", x: at[0], y: at[1] }]); return !!at; })();
  if (!moving) { if (await toggle()) { await Bun.sleep(500); moving = await twice(); } }
  check("animation plays", moving, moving ? "the study changes over time" : "nothing moves, with or without its play control");
  await h.shot(join(dir, "human-animation.png"));
  if (!moving) return;
  const paused = (await toggle()) && (await Bun.sleep(400), !(await twice()));
  check("pause holds it still", paused, paused ? "still after pause" : "no pause control, or it keeps moving");
}

// ---- Task 4: the Ising model -------------------------------------------------------

/** Frame times over 2 s while the study animates. */
async function frameRate(arm: Arm, h: PageHost, check: C) {
  if (arm === "b") {
    await h.eval(`window.__probeReset?.()`); await Bun.sleep(2000); await h.eval(`window.__probe?.()`); await Bun.sleep(200);
    const st = (await h.eval(`window.__lastProbeStats ?? null`)) as any;
    const ok = !!st && st.rafDeltaMs?.p50 <= 20;
    check("animates at 60 fps", ok, st ? `engine fps ${Number(st.effectiveFps).toFixed(1)}` : "no probe", st ? { p50: st.rafDeltaMs?.p50, p95: st.rafDeltaMs?.p95, source: `engine frames (tick p50 ${st.tickMs?.p50} ms)` } : undefined);
  } else {
    const f = (await h.eval(`return await new Promise(res => { const out = []; let last = performance.now(); const t0 = last; const tick = t => { out.push(t - last); last = t; if (t - t0 < 2000) requestAnimationFrame(tick); else res(out.slice(2)); }; requestAnimationFrame(tick); })`)) as number[];
    check("animates at 60 fps", pct(f, 0.5) <= 20, `page fps ${(1000 / pct(f, 0.5)).toFixed(1)}`, { p50: pct(f, 0.5), p95: pct(f, 0.95), source: "page rAF" });
  }
}

/** Move a slider by a fifth of its range; the study should respond (and with undo, Cmd+Z put it back). */
async function sliderNudge(re: RegExp, arm: Arm, h: PageHost, dir: string, check: C, label: string, undo = false) {
  const before = await look(arm, h, dir);
  if (arm === "b") {
    const sl = await ironSlider(h, re);
    if (!sl) { check(label, false, `no slider named ${re}`); return; }
    const v = Math.min(sl.max, sl.value + (sl.max - sl.min) * 0.2);
    await ironDrag(h, [along(sl.x, sl.w, sl.min, sl.max, sl.value, 0), sl.y + sl.h / 2], [along(sl.x, sl.w, sl.min, sl.max, v, 0), sl.y + sl.h / 2]);
    const got = (await ironState(h)).i.sliders.find((x: any) => x.id === sl.id)?.value;
    check(label, Math.abs(got - v) < (sl.max - sl.min) * 0.05, `${sl.value} → ${got}`);
  } else {
    const sl = (await h.eval(`return __slider(${json(re.source)})`)) as any;
    if (!sl) { check(label, false, `no <input type=range> labelled ${re}`); return; }
    const v = Math.min(sl.max, sl.value + (sl.max - sl.min) * 0.2);
    const y = (sl.box[1] + sl.box[3]) / 2, w = sl.box[2] - sl.box[0];
    await aDrag(h, [along(sl.box[0], w, sl.min, sl.max, sl.value, 8), y], [along(sl.box[0], w, sl.min, sl.max, v, 8), y]);
    const got = (await h.eval(`return __value(${json(sl.sel)})`)) as number;
    check(label, Math.abs(got - v) < (sl.max - sl.min) * 0.05, `${sl.value} → ${got}`);
  }
  const after = await look(arm, h, dir);
  check(`${label} changes the study`, after.all !== before.all, after.all !== before.all ? "changed" : "nothing changed");
  await h.shot(join(dir, `human-${id(label)}.png`));
  if (!undo) return;
  arm === "b" ? await ironKey(h, "Meta+z") : await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 3000 }]);
  const back = await look(arm, h, dir);
  check(`Cmd+Z undoes the ${label} move`, back.state === before.state, back.state === before.state ? "back to before" : "differs from before");
}

async function clickOnly(re: RegExp, label: string, arm: Arm, h: PageHost, dir: string, check: C) {
  const before = await look(arm, h, dir);
  let clicked = false;
  if (arm === "b") clicked = !!(await ironClickNamed(h, re));
  else {
    const at = (await h.eval(`return __button(${json(re.source)})`)) as number[] | null;
    if (at) { await h.mouse([{ t: "click", x: at[0], y: at[1] }, { t: "wait", ms: 800 }]); clicked = true; }
  }
  const after = await look(arm, h, dir);
  check(`${label} button`, clicked && after.all !== before.all, !clicked ? `nothing labelled ${re}` : after.all !== before.all ? "the study changed" : "nothing changed");
  await h.shot(join(dir, `human-${label.toLowerCase()}.png`));
}

/** Pause, then drag across the middle of the lattice: the painted band should change. */
async function paint(arm: Arm, h: PageHost, dir: string, check: C) {
  let box: number[] | null = null;
  if (arm === "b") {
    const s = await ironState(h);
    const r = await viewer(h);
    // The lattice: the code model drawing the most area.
    const byModel: Record<string, number[]> = {};
    for (const it of s.items) { const b = byModel[it.model] ?? [Infinity, Infinity, -Infinity, -Infinity]; byModel[it.model] = [Math.min(b[0], it.bounds[0]), Math.min(b[1], it.bounds[1]), Math.max(b[2], it.bounds[2]), Math.max(b[3], it.bounds[3])]; }
    const counts = Object.entries(byModel).map(([m, b]) => [m, s.items.filter((x) => x.model === m).length, b] as const).sort((a, b) => b[1] - a[1]);
    const b = counts[0]?.[2];
    if (b) box = [r.x + b[0], r.y + b[1], r.x + b[2], r.y + b[3]];
  } else {
    box = (await h.eval(`const els = [...document.querySelectorAll('canvas, svg')].map(e => [e, e.getBoundingClientRect()]).filter(([, r]) => r.width > 150 && Math.abs(r.width - r.height) < r.width * 0.3).sort((a, b) => b[1].width * b[1].height - a[1].width * a[1].height); if (!els.length) return null; const r = els[0][1]; return [r.left, r.top, r.right, r.bottom]`)) as number[] | null;
  }
  if (!box) { check("paint spins by dragging", false, "no lattice found"); return; }
  const cy = (box[1] + box[3]) / 2, x0 = box[0] + (box[2] - box[0]) * 0.2, x1 = box[0] + (box[2] - box[0]) * 0.8;
  const clip = { x: box[0], y: cy - 12, width: box[2] - box[0], height: 24 };
  const shot = async (p: string) => { await h.shot(p, clip); return createHash("sha1").update(readFileSync(p)).digest("hex"); };
  const a = await shot(join(dir, "paint-before.png"));
  await h.mouse([{ t: "move", x: x0, y: cy }, { t: "wait", ms: 100 }, { t: "down" }]);
  for (let i = 1; i <= 20; i++) await h.mouse([{ t: "move", x: x0 + ((x1 - x0) * i) / 20, y: cy }, { t: "wait", ms: 20 }]);
  await h.mouse([{ t: "up" }, { t: "wait", ms: 600 }]); // let a worker-run model settle
  const b = await shot(join(dir, "paint-after.png"));
  await h.shot(join(dir, "human-paint.png"));
  check("paint spins by dragging", null, `band ${a !== b ? "changed" : "unchanged"} under the drag (the lattice may also evolve on its own: see paint-before/after.png)`);
}
