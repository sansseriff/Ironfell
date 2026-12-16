/**
 * Opt-in human-step harness for creative visual-competition and
 * novel-interaction invention cases (`code-bench/creative/tasks.ts`).
 *
 * Uses the exact `Check` return type from `../human.ts` and `PageHost` /
 * `MouseStep` types from `../page-host.ts`. Captures paired
 * `human-<step>-before.png` and `human-<step>-after.png` shots so blind judges
 * can evaluate both visual craft and interaction clarity.
 */
import { createHash } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Check } from "../human";
import type { MouseStep, PageHost } from "../page-host";
import { visualQualityStep } from "./vq-human";

export type CreativeArm = "a" | "b";
export type CreativeMemory = { notes: string[]; [k: string]: unknown };

/** Structural subset of `PageHost` so live runs and offline local mocks share one contract. */
export type PageDriver = Pick<PageHost, "eval" | "shot" | "mouse">;

export const CREATIVE_HUMAN_STEP_IDS = [
  "vis1h1",
  "vis1h2",
  "vis2h1",
  "vis2h2",
  "ix1h1",
  "ix1h2",
  "ix2h1",
  "ix2h2",
] as const;

export type CreativeHumanStepId = (typeof CREATIVE_HUMAN_STEP_IDS)[number];

const json = (v: unknown) => JSON.stringify(v);
const center = (b: number[]): [number, number] => [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
const along = (x: number, w: number, min: number, max: number, v: number, inset: number) =>
  x + inset + ((v - min) / (max - min)) * (w - 2 * inset);
const pct = (xs: number[], q: number) => {
  const s = [...xs].sort((a, b) => a - b);
  return s.length ? +s[Math.min(s.length - 1, Math.floor(q * s.length))].toFixed(1) : NaN;
};

/** Generate intermediate points along a smooth quadratic arc for 2D gesture testing. */
export function sampleArcPoints(
  from: [number, number],
  to: [number, number],
  bowPx: number,
  segments = 20,
): [number, number][] {
  const mx = (from[0] + to[0]) / 2;
  const my = (from[1] + to[1]) / 2;
  const dx = to[0] - from[0];
  const dy = to[1] - from[1];
  const len = Math.hypot(dx, dy) || 1;
  const cx = mx - (dy / len) * bowPx;
  const cy = my + (dx / len) * bowPx;
  const pts: [number, number][] = [];
  for (let i = 1; i <= segments; i++) {
    const t = i / segments;
    const u = 1 - t;
    pts.push([
      u * u * from[0] + 2 * u * t * cx + t * t * to[0],
      u * u * from[1] + 2 * u * t * cy + t * t * to[1],
    ]);
  }
  return pts;
}

/** Build `MouseStep[]` for a paced multi-point drag using `page-host.ts` types. */
export function buildDragSteps(points: [number, number][], stepWaitMs = 25): MouseStep[] {
  const steps: MouseStep[] = [];
  for (const [x, y] of points) {
    steps.push({ t: "move", x, y }, { t: "wait", ms: stepWaitMs });
  }
  return steps;
}

// ---- Arm A browser probe helpers (syntax-checked offline in check-local.ts) --

export const CREATIVE_A_LIB = `
const __text = (el) => [
  el.id,
  el.getAttribute('class'),
  el.getAttribute('name'),
  el.getAttribute('aria-label'),
  el.title,
  ...[...el.attributes].filter((a) => a.name.startsWith('data-')).map((a) => a.name + '=' + a.value),
].join(' ');
const __words = (el) => {
  const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
  const out = [];
  while (w.nextNode()) out.push(w.currentNode.nodeValue.trim());
  return out.filter(Boolean).join(' ');
};
const __labelOf = (el) => {
  const l = el.id && document.querySelector('label[for="' + el.id + '"]');
  let s = (l?.textContent ?? '') + ' ' + __text(el);
  let p = el.parentElement;
  for (let i = 0; i < 3 && p; i++, p = p.parentElement) s += ' ' + __words(p).slice(0, 90);
  return s;
};
const __box = (el) => { const r = el.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; };
const __visible = (el) => {
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
};
const __sel = (el) => {
  if (!el.dataset.creativeBenchId) el.dataset.creativeBenchId = 'c' + Math.random().toString(36).slice(2, 8);
  return '[data-creative-bench-id="' + el.dataset.creativeBenchId + '"]';
};
window.__creativeSlider = (re) => {
  const R = new RegExp(re, 'i');
  const all = [...document.querySelectorAll('input[type=range]')].filter(__visible);
  const el = all.find((e) => R.test(__labelOf(e)));
  return el ? { sel: __sel(el), box: __box(el), min: +el.min, max: +el.max, value: +el.value } : null;
};
window.__creativeValue = (s) => +document.querySelector(s)?.value;
window.__creativeButton = (re) => {
  const R = new RegExp(re, 'i');
  const all = [...document.querySelectorAll('button, [role=button], input[type=button], input[type=checkbox], label')]
    .filter(__visible)
    .filter((e) => R.test((e.textContent ?? '') + ' ' + (e.value ?? '') + ' ' + (e.getAttribute('aria-label') ?? '') + ' ' + (e.title ?? '')));
  const el = all[0];
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
};
window.__creativeHandles = (re) => {
  const R = re ? new RegExp(re, 'i') : null;
  const shapes = [...document.querySelectorAll('svg circle, svg ellipse, svg rect, svg path, svg polygon, svg g, [data-handle], [data-key], [data-id]')]
    .filter(__visible)
    .filter((el) => {
      const [l, t, r, b] = __box(el);
      const w = r - l, h = b - t;
      return w >= 5 && h >= 5 && w <= 72 && h <= 72;
    });
  const out = [];
  for (const el of shapes) {
    const cs = getComputedStyle(el);
    const hint = (__text(el) + ' ' + (el.closest('g') ? __text(el.closest('g')) : '')).trim();
    const draggable = /grab|move|resize|pointer|crosshair|all-scroll/.test(cs.cursor) || el.hasAttribute('data-handle');
    if (!draggable) continue;
    const [l, t, r, b] = __box(el);
    const cx = (l + r) / 2, cy = (t + b) / 2;
    if (out.some((o) => Math.hypot(o.x - cx, o.y - cy) < 6)) continue;
    if (R && !R.test(hint)) continue;
    out.push({ sel: __sel(el), x: cx, y: cy, w: r - l, h: b - t, hint: hint.slice(0, 100) });
  }
  return out;
};
window.__creativeStateText = () => document.body.innerText.replace(/\\s+/g, ' ').trim();
`;

// ---- Arm B (Iron) & Arm A primitive operations ------------------------------

type IronState = { i: any; items: any[]; data: Record<string, unknown> };

async function ironViewer(h: PageDriver): Promise<{ x: number; y: number; width: number; height: number }> {
  return (await h.eval(
    `JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`,
  )) as { x: number; y: number; width: number; height: number };
}

async function ironState(h: PageDriver): Promise<IronState> {
  return (await h.eval(`const i = await __iron.code.index(); const items = await __iron.code.sceneItems(); const data = {};
    for (const m of i.codeModels) data[m.id] = (await __iron.code.get(m.id)).data;
    return { i, items, data }`)) as IronState;
}

async function ironSlider(h: PageDriver, re: RegExp) {
  const s = await ironState(h);
  const sl = (s.i.sliders ?? []).find((x: any) => re.test(`${x.name ?? ""} ${x.label ?? ""}`));
  if (!sl) return null;
  const b = (await h.eval(
    `return (await __iron.code.tree(${json(sl.id)}, { depth: 0, includeBounds: true })).bounds`,
  )) as number[] | null;
  if (!b) return null;
  const node = (await h.eval(`return await __iron.code.get(${json(sl.id)})`)) as any;
  const leaf = (k: string, d: number) => (node?.leaves?.[k]?.resolved as number | undefined) ?? d;
  const w = leaf("size.w", b[2] - b[0]);
  const hh = leaf("size.h", 24);
  return { ...sl, x: b[0], y: b[3] - hh, w, h: hh };
}

async function ironClickNamed(h: PageDriver, re: RegExp): Promise<boolean> {
  const s = await ironState(h);
  const cand = [...(s.i.placed ?? []), ...(s.i.otherNodes ?? [])]
    .filter((n: any) => re.test(`${n.name ?? ""} ${n.inputs?.label ?? ""} ${n.inputs?.text ?? ""}`))
    .reverse();
  for (const n of cand) {
    const b = (await h.eval(
      `return (await __iron.code.tree(${json(n.id)}, { depth: 0, includeBounds: true })).bounds`,
    )) as number[] | null;
    if (!b) continue;
    const r = await ironViewer(h);
    const [cx, cy] = [r.x + (b[0] + b[2]) / 2, r.y + (b[1] + b[3]) / 2];
    await h.mouse([
      { t: "move", x: cx, y: cy },
      { t: "wait", ms: 80 },
      { t: "down" },
      { t: "wait", ms: 60 },
      { t: "up" },
      { t: "wait", ms: 400 },
    ]);
    return true;
  }
  return false;
}

async function ironUndo(h: PageDriver) {
  const r = await ironViewer(h);
  await h.mouse([
    { t: "click", x: r.x + r.width - 24, y: r.y + r.height - 24 },
    { t: "key", key: "Escape" },
    { t: "key", key: "Meta+z" },
    { t: "wait", ms: 400 },
  ]);
}

async function shotHash(h: PageDriver, path: string): Promise<string> {
  await h.shot(path);
  return existsSync(path) ? createHash("sha1").update(readFileSync(path)).digest("hex") : `missing:${path}`;
}

async function dragGesture(
  arm: CreativeArm,
  h: PageDriver,
  from: [number, number],
  to: [number, number],
  opts: { bowPx?: number; mid?: () => Promise<unknown> } = {},
): Promise<{ during: unknown; frames?: Check["frames"] }> {
  const bow = opts.bowPx ?? 0;
  const pts = sampleArcPoints(from, to, bow, 16);
  const firstHalf = pts.slice(0, 8);
  const secondHalf = pts.slice(8);

  if (arm === "b") {
    await h.eval(`window.__probeReset?.()`);
  } else {
    await h.eval(
      `window.__creativeFrames = []; window.__creativeOn = true; let last = performance.now(); const tick = (t) => { window.__creativeFrames.push(t - last); last = t; if (window.__creativeOn) requestAnimationFrame(tick); }; requestAnimationFrame(tick); return 1`,
    );
  }

  await h.mouse([
    { t: "move", x: from[0], y: from[1] },
    { t: "wait", ms: 80 },
    { t: "down" },
    { t: "wait", ms: 60 },
    ...buildDragSteps(firstHalf, 20),
    { t: "wait", ms: 120 },
  ]);
  const during = opts.mid ? await opts.mid() : undefined;
  await h.mouse([
    ...buildDragSteps(secondHalf, 20),
    { t: "wait", ms: 60 },
    { t: "up" },
    { t: "wait", ms: 350 },
  ]);

  if (arm === "b") {
    await h.eval(`window.__probe?.()`);
    const st = (await h.eval(`window.__lastProbeStats ?? null`)) as any;
    const frames = st?.rafDeltaMs
      ? {
          p50: st.rafDeltaMs.p50,
          p95: st.rafDeltaMs.p95,
          source: `engine frames (tick p50 ${st.tickMs?.p50 ?? "?"} ms)`,
        }
      : undefined;
    return { during, frames };
  }
  const raw = (await h.eval(
    `window.__creativeOn = false; return (window.__creativeFrames ?? []).slice(2)`,
  )) as number[];
  const frames =
    Array.isArray(raw) && raw.length
      ? { p50: pct(raw, 0.5), p95: pct(raw, 0.95), source: "page rAF" }
      : undefined;
  return { during, frames };
}

export type CheckFn = (name: string, pass: boolean | null, detail: string, frames?: Check["frames"]) => void;

async function snapshotDigest(arm: CreativeArm, h: PageDriver, shotPath: string) {
  const img = await shotHash(h, shotPath);
  if (arm === "b") {
    const s = await ironState(h);
    return {
      img,
      state: json([s.data, s.i.sliders, s.i.overrides, s.items.map((x: any) => [x.key, x.bounds])]),
      data: json(s.data),
    };
  }
  const txt = (await h.eval(`return __creativeStateText()`)) as string;
  return { img, state: `${txt}::${img}`, data: txt };
}

async function sliderCheck(
  re: RegExp,
  label: string,
  arm: CreativeArm,
  h: PageDriver,
  dir: string,
  check: CheckFn,
) {
  const before = await snapshotDigest(arm, h, join(dir, `human-${label}-before.png`));
  const nudgeTarget = (min: number, max: number, value: number) => {
    const span = max - min;
    const step = span * 0.2;
    return value + step <= max ? value + step : Math.max(min, value - step);
  };
  if (arm === "b") {
    const sl = await ironSlider(h, re);
    if (!sl) {
      check(`${label} slider`, false, `no slider matching ${re}`);
      return;
    }
    const r = await ironViewer(h);
    const v = nudgeTarget(sl.min, sl.max, sl.value);
    const from: [number, number] = [r.x + along(sl.x, sl.w, sl.min, sl.max, sl.value, 0), r.y + sl.y + sl.h / 2];
    const to: [number, number] = [r.x + along(sl.x, sl.w, sl.min, sl.max, v, 0), r.y + sl.y + sl.h / 2];
    const g = await dragGesture("b", h, from, to, { mid: async () => json((await ironState(h)).data) });
    const got = (await ironState(h)).i.sliders.find((x: any) => x.id === sl.id)?.value;
    check(
      `${label} slider drags`,
      typeof got === "number" && Math.abs(got - v) < (sl.max - sl.min) * 0.08,
      `${sl.name}: ${sl.value} -> ${got} (target ${v.toFixed(2)})`,
      g.frames,
    );
    check(
      `${label} updates live`,
      g.during !== before.data,
      g.during !== before.data ? "model data changed mid-drag" : "model data unchanged mid-drag",
    );
  } else {
    const sl = (await h.eval(`return __creativeSlider(${json(re.source)})`)) as any;
    if (!sl) {
      check(`${label} slider`, false, `no <input type=range> matching ${re}`);
      return;
    }
    const v = nudgeTarget(sl.min, sl.max, sl.value);
    const y = (sl.box[1] + sl.box[3]) / 2;
    const w = sl.box[2] - sl.box[0];
    const from: [number, number] = [along(sl.box[0], w, sl.min, sl.max, sl.value, 8), y];
    const to: [number, number] = [along(sl.box[0], w, sl.min, sl.max, v, 8), y];
    const g = await dragGesture("a", h, from, to, { mid: () => h.eval(`return __creativeStateText()`) });
    const got = (await h.eval(`return __creativeValue(${json(sl.sel)})`)) as number;
    check(
      `${label} slider drags`,
      typeof got === "number" && Math.abs(got - v) < (sl.max - sl.min) * 0.08,
      `${sl.value} -> ${got} (target ${v.toFixed(2)})`,
      g.frames,
    );
    check(
      `${label} updates live`,
      g.during !== before.data,
      g.during !== before.data ? "page readouts changed mid-drag" : "page readouts unchanged mid-drag",
    );
  }
  await h.shot(join(dir, `human-${label}-after.png`));
}

export async function handleGestureCheck(
  stepId: CreativeHumanStepId | string,
  handleRe: RegExp | null,
  delta: [number, number],
  bowPx: number,
  leaveApplied: boolean,
  arm: CreativeArm,
  h: PageDriver,
  dir: string,
  mem: CreativeMemory,
  check: CheckFn,
) {
  const before = await snapshotDigest(arm, h, join(dir, `human-${stepId}-before.png`));
  let from: [number, number] | null = null;
  let targetLabel = "";
  let totalHandles = 0;

  if (arm === "b") {
    const s = await ironState(h);
    const r = await ironViewer(h);
    const draggables = s.items.filter((x: any) => x.drag);
    totalHandles = draggables.length;
    const matched = handleRe
      ? draggables.filter((x: any) => handleRe.test(`${x.key ?? ""} ${x.name ?? ""} ${json(x.meta ?? {})}`))
      : draggables;
    const pick = (matched.length ? matched : draggables)[0];
    if (pick?.bounds) {
      const c = center(pick.bounds);
      from = [r.x + c[0], r.y + c[1]];
      targetLabel = String(pick.key ?? pick.id);
    }
  } else {
    const matched = (await h.eval(
      `return __creativeHandles(${handleRe ? json(handleRe.source) : "null"})`,
    )) as any[];
    const fallback = matched.length ? matched : ((await h.eval(`return __creativeHandles(null)`)) as any[]);
    totalHandles = fallback.length;
    const pick = fallback[0];
    if (pick) {
      from = [pick.x, pick.y];
      targetLabel = pick.hint || pick.sel;
    }
  }

  check(
    "discoverable canvas handle",
    !!from,
    from ? `found ${totalHandles} interactive handle(s); picked "${targetLabel}"` : "no draggable canvas handle found",
  );
  if (!from) return;

  const to: [number, number] = [from[0] + delta[0], from[1] + delta[1]];
  const g = await dragGesture(arm, h, from, to, {
    bowPx,
    mid: async () => (arm === "b" ? json((await ironState(h)).data) : h.eval(`return __creativeStateText()`)),
  });
  const after = await snapshotDigest(arm, h, join(dir, `human-${stepId}-after.png`));

  check(
    "direct gesture mutates study",
    after.state !== before.state,
    after.state !== before.state
      ? `dragged "${targetLabel}" by (${delta[0]}, ${delta[1]}) px`
      : `drag on "${targetLabel}" produced no detectable state or visual change`,
    g.frames,
  );
  check(
    "live feedback mid-gesture",
    g.during !== before.data,
    g.during !== before.data ? "study updated mid-drag" : "study did not update mid-drag",
  );

  // Undo check
  if (arm === "b") await ironUndo(h);
  else await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 400 }]);
  const undone = await snapshotDigest(arm, h, join(dir, `human-${stepId}-undo.png`));
  check(
    "Cmd+Z undoes direct gesture",
    undone.state === before.state || undone.data === before.data,
    undone.state === before.state || undone.data === before.data
      ? "state restored after Cmd+Z"
      : "state still differs after Cmd+Z",
  );

  // Optionally re-apply a smaller drag so the next turn must preserve human edits.
  if (leaveApplied) {
    const keepTo: [number, number] = [from[0] + Math.round(delta[0] * 0.6), from[1] + Math.round(delta[1] * 0.6)];
    await dragGesture(arm, h, from, keepTo, { bowPx: Math.round(bowPx * 0.5) });
    mem[`${stepId}_applied`] = { targetLabel, from, keepTo };
  }
}

async function buttonCheck(
  re: RegExp,
  label: string,
  undo: boolean,
  arm: CreativeArm,
  h: PageDriver,
  dir: string,
  check: CheckFn,
) {
  const before = await snapshotDigest(arm, h, join(dir, `human-${label}-before.png`));
  let clicked = false;
  if (arm === "b") {
    clicked = await ironClickNamed(h, re);
  } else {
    const at = (await h.eval(`return __creativeButton(${json(re.source)})`)) as [number, number] | null;
    if (at) {
      await h.mouse([{ t: "click", x: at[0], y: at[1] }, { t: "wait", ms: 450 }]);
      clicked = true;
    }
  }
  const after = await snapshotDigest(arm, h, join(dir, `human-${label}-after.png`));
  check(
    `${label} action responds`,
    clicked && after.state !== before.state,
    !clicked ? `no control matching ${re}` : after.state !== before.state ? "study updated on click" : "clicked but study unchanged",
  );
  if (undo && clicked) {
    if (arm === "b") await ironUndo(h);
    else await h.mouse([{ t: "key", key: "Meta+z" }, { t: "wait", ms: 450 }]);
    const undone = await snapshotDigest(arm, h, join(dir, `human-${label}-undo.png`));
    check(
      `Cmd+Z undoes ${label}`,
      undone.state === before.state || undone.data === before.data,
      undone.state === before.state || undone.data === before.data ? "restored after Cmd+Z" : "still differs after Cmd+Z",
    );
  }
}

// ---- Entrypoint -------------------------------------------------------------

export async function creativeHumanStep(
  id: CreativeHumanStepId | string,
  arm: CreativeArm,
  h: PageDriver,
  dir: string,
  mem: CreativeMemory,
): Promise<Check[]> {
  const out: Check[] = [];
  const check: CheckFn = (name, pass, detail, frames) =>
    out.push({ step: id, name, pass, detail, ...(frames ? { frames } : {}) });

  try {
    if (arm === "a") await h.eval(`${CREATIVE_A_LIB}; return true`);
    if (id.startsWith("vq-")) {
      await visualQualityStep(id, arm, h, dir, mem, check, out);
      return out;
    }
    switch (id) {
      case "vis1h1":
        await sliderCheck(/time|tof|flight|days/i, "tof", arm, h, dir, check);
        await handleGestureCheck("vis1h1", /mars|phase|depart|orbit|handle/i, [48, -32], 18, true, arm, h, dir, mem, check);
        break;
      case "vis1h2":
        await buttonCheck(/fast|hohmann|compar|transit/i, "transfer-preset", false, arm, h, dir, check);
        await sliderCheck(/time|tof|flight|days/i, "tof-sync", arm, h, dir, check);
        break;
      case "vis2h1":
        await sliderCheck(/freq|hz|probe/i, "probe-freq", arm, h, dir, check);
        await handleGestureCheck("vis2h1", /listen|chair|seat|speaker|source/i, [44, 28], 0, true, arm, h, dir, mem, check);
        break;
      case "vis2h2":
        await sliderCheck(/trap|absorb|treat|bass/i, "bass-traps", arm, h, dir, check);
        await buttonCheck(/reset|38%|place/i, "reset-placement", false, arm, h, dir, check);
        break;
      case "ix1h1":
        await handleGestureCheck("ix1h1", /mirror|vertex|control|station|focus|magnet|handle/i, [36, -42], 14, true, arm, h, dir, mem, check);
        break;
      case "ix1h2":
        await sliderCheck(/spread|beam|aperture|width/i, "beam-spread", arm, h, dir, check);
        await handleGestureCheck("ix1h2", /bracket|probe|loupe|slit|window|target|handle/i, [0, 38], 0, false, arm, h, dir, mem, check);
        await buttonCheck(/auto-?focus|optimi/i, "auto-focus", true, arm, h, dir, check);
        break;
      case "ix2h1":
        await handleGestureCheck("ix2h1", /crank|joint|pivot|coupler|pin|link|handle/i, [42, -36], 24, true, arm, h, dir, mem, check);
        await buttonCheck(/play|pause|drive|animat/i, "play-toggle", false, arm, h, dir, check);
        break;
      case "ix2h2":
        await handleGestureCheck("ix2h2", /waypoint|w1|w2|w3|target/i, [34, -26], 0, false, arm, h, dir, mem, check);
        await buttonCheck(/optimi|fit|synth/i, "optimize-linkage", true, arm, h, dir, check);
        break;
      default:
        check("known creative human step", false, `unregistered creative human step id "${id}"`);
    }
  } catch (e) {
    check("step ran", false, `creative harness error: ${e instanceof Error ? e.message : String(e)}`);
  }

  return out;
}
