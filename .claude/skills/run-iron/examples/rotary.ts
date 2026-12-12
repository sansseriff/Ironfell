#!/usr/bin/env bun
/**
 * Rotary 2D dials -> linked 3D mesh orientation example & live regression.
 * Two 2D dials share `drag: { action: "turn" }` using `args.key`, `start`/`current`/`delta`, `phase`, `points`.
 * Usage: bun .claude/skills/run-iron/examples/rotary.ts
 */
import assert from "node:assert/strict";
import { PageHost } from "../code-bench/page-host";

const URL = process.env.IRON_URL ?? "http://localhost:5196/Ironfell/?gfx=webgl2&new=empty&showcase=0";
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED|Engine message failed theme.*engine is not attached/s;
const INIT = { yaw: 0.35, pitch: -0.25 } as const;

const DIALS_SOURCE = `const R = 84, DIALS = {
  "dial:yaw": { param: "yaw", label: "Yaw (Y)", cx: 180, cy: 270, color: "#228be6" },
  "dial:pitch": { param: "pitch", label: "Pitch (X)", cx: 390, cy: 270, color: "#e8590c" },
};
const wrap = (a) => Math.atan2(Math.sin(a), Math.cos(a)), ang = (p, d) => Math.atan2(p[1] - d.cy, p[0] - d.cx), r3 = (n) => Math.round(n * 1000) / 1000;
export default defineModel({
  state: () => ({ drag: null, last: null }),
  actions: {
    turn(args, inputs, state) {
      const d = DIALS[args?.key];
      if (!d || !Array.isArray(args.start) || !Array.isArray(args.current)) return;
      const base = Number(inputs[d.param] ?? 0);
      if (args.phase === "cancel") {
        state.drag = null;
        state.last = { phase: args.phase, key: args.key };
        return;
      }
      if (args.phase === "move") {
        const cur = ang(args.current, d);
        if (!state.drag || state.drag.key !== args.key || state.drag.start[0] !== args.start[0] || state.drag.start[1] !== args.start[1])
          state.drag = { key: args.key, start: args.start, prev: ang(args.start, d), turned: 0, angle: base };
        state.drag.turned += wrap(cur - state.drag.prev);
        state.drag.prev = cur;
        state.drag.angle = r3(base + state.drag.turned);
        state.last = { phase: args.phase, key: args.key, start: args.start, current: args.current, delta: args.delta, points: args.points?.length ?? 0, angle: state.drag.angle };
        return;
      }
      if (args.phase === "end") {
        let turned = 0, prev = ang(args.start, d);
        const pts = Array.isArray(args.points) && args.points.length ? args.points : [args.current];
        for (const p of pts) { const c = ang(p, d); turned += wrap(c - prev); prev = c; }
        const next = r3(base + turned);
        state.drag = null;
        state.last = { phase: args.phase, key: args.key, start: args.start, current: args.current, delta: args.delta, points: pts.length, angle: next };
        return { set: { [d.param]: next } };
      }
    },
  },
  run(inputs, ui, state) {
    const shown = { yaw: Number(inputs.yaw ?? 0), pitch: Number(inputs.pitch ?? 0) };
    if (state.drag) shown[DIALS[state.drag.key].param] = state.drag.angle;
    const scene = [
      ui.text({ key: "title", x: 96, y: 60, content: "Rotary Dials -> 3D Orientation", fontSize: 22, fontWeight: 700, fill: "#1e293b" }),
      ui.text({ key: "sub", x: 96, y: 88, content: "Drag either dial in an arc; release commits one undo step", fontSize: 13, fill: "#64748b" }),
    ];
    for (const [key, d] of Object.entries(DIALS)) {
      const a = shown[d.param], nx = d.cx + Math.cos(a) * (R - 18), ny = d.cy + Math.sin(a) * (R - 18);
      scene.push(ui.circle({ key, cx: d.cx, cy: d.cy, r: R, fill: "#f8fafc", stroke: d.color, strokeWidth: 3, drag: { action: "turn" } }));
      for (let i = 0; i < 12; i++) {
        const t = (i * Math.PI) / 6, r0 = i % 3 === 0 ? R - 13 : R - 8;
        scene.push(ui.line({ key: key + ":t" + i, x1: d.cx + Math.cos(t) * r0, y1: d.cy + Math.sin(t) * r0, x2: d.cx + Math.cos(t) * (R - 2), y2: d.cy + Math.sin(t) * (R - 2), stroke: "#94a3b8", strokeWidth: i % 3 === 0 ? 2 : 1, inert: true }));
      }
      scene.push(
        ui.line({ key: key + ":needle", x1: d.cx, y1: d.cy, x2: nx, y2: ny, stroke: d.color, strokeWidth: 4, inert: true }),
        ui.circle({ key: key + ":knob", cx: nx, cy: ny, r: 7, fill: d.color, inert: true }),
        ui.circle({ key: key + ":hub", cx: d.cx, cy: d.cy, r: 5, fill: "#1e293b", inert: true }),
        ui.text({ key: key + ":lbl", x: d.cx, y: d.cy - R - 20, content: d.label, fontSize: 15, fontWeight: 600, fill: "#1e293b", textAnchor: "middle", dominantBaseline: "alphabetic" }),
        ui.text({ key: key + ":val", x: d.cx, y: d.cy + R + 16, content: ui.fmt((a * 180) / Math.PI, 1) + " deg (" + ui.fmt(a, 2) + " rad)", fontSize: 13, fill: "#475569", textAnchor: "middle", dominantBaseline: "hanging" }),
      );
    }
    return { data: { shown, last: state.last }, scene };
  },
});`;

const ROTOR_SOURCE = `function run(inputs, ui) {
  const yaw = Number(inputs.yaw ?? 0), pitch = Number(inputs.pitch ?? 0);
  return { data: { yaw, pitch }, scene: [
    ui.mesh3d({ key: "rotor", shape: "box", pos: [0, 0, 0], rot: [pitch, yaw, 0], scale: [2.4, 0.55, 1.25], color: "#228be6", roughness: 0.35, metallic: 0.2 }),
    ui.polyline3({ key: "ax:x", points: [[-1.8, 0, 0], [1.8, 0, 0]], color: "#ef4444" }),
    ui.polyline3({ key: "ax:y", points: [[0, -1.4, 0], [0, 1.4, 0]], color: "#22c55e" }),
    ui.polyline3({ key: "ax:z", points: [[0, 0, -1.8], [0, 0, 1.8]], color: "#3b82f6" }),
  ] };
}`;

export function buildScript(): string {
  return `const idx = await iron.index(), tx = await iron.tx();
const existing = idx.compositions.find((c) => c.dims === "2d" && c.name === "main") ?? idx.compositions.find((c) => c.dims === "2d");
const page = existing?.id ?? tx.createComposition("Rotary", "2d"), scene3d = tx.createComposition("Rotary 3D", "3d");
const yaw = tx.createParam(page, "yaw", ${INIT.yaw}), pitch = tx.createParam(page, "pitch", ${INIT.pitch});
const dials = tx.createCodeModel(page, { name: "dials", inputs: { yaw, pitch }, source: ${JSON.stringify(DIALS_SOURCE)} });
const rotor = tx.createCodeModel(scene3d, { name: "rotor", inputs: { yaw, pitch }, source: ${JSON.stringify(ROTOR_SOURCE)} });
tx.embed(page, scene3d, { name: "Orientation 3D", x: 520, y: 80, width: 520, height: 420, view: "iso" });
const r = await tx.commit("rotary dials");
if (!r.ok) throw new Error(JSON.stringify(r.errors ?? r));
return { ok: true, ids: { page: existing?.id ?? page.id, scene3d: scene3d.id, dials: dials.id, rotor: rotor.id, yaw: yaw.id, pitch: pitch.id } };`;
}

type Snap = { params: { yaw: number; pitch: number }; shown: { yaw: number; pitch: number }; last: any; world: number[] };
const worldDiff = (a: number[], b: number[]) => (a.length > 0 && a.length === b.length ? Math.max(...a.map((v, i) => Math.abs(v - b[i]))) : Infinity);
const waitFor = async <T>(read: () => Promise<T>, ok: (v: T) => boolean, ms = 4000): Promise<T> => {
  const end = Date.now() + ms;
  let v = await read();
  while (!ok(v) && Date.now() < end) { await Bun.sleep(60); v = await read(); }
  return v;
};

async function verify() {
  const host = await PageHost.launch({ size: "1280x800@1" });
  const runSdk = async (script: string) => {
    const r = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(script)})`)) as any;
    assert.ok(r?.ok, r?.error ?? JSON.stringify(r));
    return r.returned;
  };
  try {
    await host.goto(URL, "window.__iron?.code");
    await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
    await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
    await host.ironStudy(1100, 660);
    const bootErrs = host.takeLogs().errors.filter((e) => !KNOWN_BOOT_ERR.test(e));
    assert.equal(bootErrs.length, 0, `boot errors: ${JSON.stringify(bootErrs)}`);

    const { ids } = await runSdk(buildScript());
    const snap = (): Promise<Snap> => runSdk(`const [y, p, d, m] = await Promise.all([iron.get(${JSON.stringify(ids.yaw)}), iron.get(${JSON.stringify(ids.pitch)}), iron.get(${JSON.stringify(ids.dials)}), iron.scene3d(${JSON.stringify(ids.scene3d)})]);
      return { params: { yaw: y.value, pitch: p.value }, shown: d.data?.shown, last: d.data?.last, world: m[0]?.world ?? [] };`);
    const v = (await host.eval(`const r = document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height };`)) as { x: number; y: number; w: number; h: number };
    const items = (await host.eval(`return await window.__iron.code.sceneItems(${JSON.stringify(ids.dials)})`)) as { key: string; bounds: number[]; drag: boolean }[];

    const dragArc = async (key: "dial:yaw" | "dial:pitch", param: "yaw" | "pitch", other: "yaw" | "pitch", a0: number, sweep: number, cancel = false) => {
      const it = items.find((x) => x.key === key && x.drag);
      assert.ok(it?.bounds, `missing draggable ${key}`);
      const cx = (it.bounds[0] + it.bounds[2]) / 2, cy = (it.bounds[1] + it.bounds[3]) / 2, r = ((it.bounds[2] - it.bounds[0]) / 2) * 0.65;
      const before = await waitFor(snap, (s) => s.world.length === 12);
      assert.equal(before.world.length, 12, `missing 3D mesh world: ${JSON.stringify(before.world)}`);
      const docPt = (t: number) => { const a = a0 + sweep * t; return [cx + Math.cos(a) * r, cy + Math.sin(a) * r] as const; };
      const pt = (t: number) => { const [x, y] = docPt(t); return [v.x + x, v.y + y] as const; };
      const [sx, sy] = pt(0), [d0x, d0y] = docPt(0), [d1x, d1y] = docPt(1);
      await host.mouse([{ t: "move", x: sx, y: sy }, { t: "wait", ms: 80 }, { t: "down" }, { t: "wait", ms: 80 }]);
      for (let i = 1; i <= 8; i++) { const [x, y] = pt(i / 16); await host.mouse([{ t: "move", x, y }, { t: "wait", ms: 25 }]); }
      const mid = await waitFor(snap, (s) => s.last?.phase === "move" && s.last?.key === key && Math.hypot(s.last.delta?.[0] ?? 0, s.last.delta?.[1] ?? 0) > 5);
      assert.equal(mid.last?.key, key, `${key} mid key mismatch: ${JSON.stringify(mid.last)}`);
      assert.equal(mid.params.yaw, before.params.yaw, `${key}: yaw changed before release`);
      assert.equal(mid.params.pitch, before.params.pitch, `${key}: pitch changed before release`);
      assert.ok(Math.abs(mid.shown[param] - before.params[param]) > 0.2, `${key}: live preview did not move`);
      if (cancel) {
        await host.mouse([{ t: "key", key: "Escape" }, { t: "wait", ms: 100 }, { t: "up" }, { t: "wait", ms: 100 }]);
        const reverted = await waitFor(snap, (state) => state.last?.phase === "cancel");
        assert.deepEqual(reverted.last, { phase: "cancel", key });
        assert.deepEqual(reverted.shown, before.shown);
        assert.deepEqual(reverted.params, before.params);
        assert.deepEqual(reverted.world, before.world);
        return;
      }
      for (let i = 9; i <= 16; i++) { const [x, y] = pt(i / 16); await host.mouse([{ t: "move", x, y }, { t: "wait", ms: 25 }]); }
      await host.mouse([{ t: "wait", ms: 80 }, { t: "up" }]);
      const after = await waitFor(snap, (s) => s.last?.phase === "end" && Math.abs(s.params[param] - before.params[param]) > 0.2 && worldDiff(s.world, before.world) > 0.05);
      assert.equal(after.last?.key, key, `${key} end key mismatch: ${JSON.stringify(after.last)}`);
      assert.ok(after.last?.points >= 4 && Math.hypot(after.last.start[0] - d0x, after.last.start[1] - d0y) <= 2 && Math.hypot(after.last.current[0] - d1x, after.last.current[1] - d1y) <= 2, `bad start/current: ${JSON.stringify(after.last)}`);
      assert.ok(Math.hypot((after.last.current[0] - after.last.start[0]) - after.last.delta[0], (after.last.current[1] - after.last.start[1]) - after.last.delta[1]) <= 0.02, `bad delta: ${JSON.stringify(after.last)}`);
      assert.ok(Math.abs((after.params[param] - before.params[param]) - sweep) < 0.08, `${key}: angle delta ${after.params[param] - before.params[param]} != ${sweep}`);
      assert.equal(after.params[other], before.params[other], `${key}: other param ${other} changed`);
      assert.ok(worldDiff(after.world, before.world) > 0.05, `${key}: 3D mesh world did not change`);
      await host.mouse([{ t: "click", x: v.x + v.w - 24, y: v.y + v.h - 24 }, { t: "key", key: "Escape" }, { t: "key", key: "Meta+z" }]);
      const undone = await waitFor(snap, (s) => Math.abs(s.params[param] - before.params[param]) < 1e-4 && worldDiff(s.world, before.world) < 1e-4);
      assert.equal(undone.params.yaw, before.params.yaw, `${key}: Cmd+Z did not restore yaw`);
      assert.equal(undone.params.pitch, before.params.pitch, `${key}: Cmd+Z did not restore pitch`);
      assert.ok(worldDiff(undone.world, before.world) < 1e-4, `${key}: Cmd+Z did not restore 3D world`);
    };

    await dragArc("dial:yaw", "yaw", "pitch", -0.85, 1.25, true);
    await dragArc("dial:yaw", "yaw", "pitch", -0.85, 1.25);
    await dragArc("dial:pitch", "pitch", "yaw", 0.75, -1.15);
    const { errors } = host.takeLogs();
    assert.equal(errors.length, 0, `console/page errors: ${JSON.stringify(errors)}`);
    console.log("PASS: rotary dials shared drag action, Escape cancellation, 3D orientation, and Cmd+Z undo");
  } finally { await host.close().catch(() => {}); }
}

if (import.meta.main) await verify();
