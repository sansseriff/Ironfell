#!/usr/bin/env bun
/**
 * Browser smoke for the proposed multi-shot preview (M2, mission 2.4/2.5/2.9):
 *
 *   tx.preview({ shots: [{ source: NodeRef, region?, density? }, ...] })
 *     -> { ok, version, shots: [{ ok, image, frame, errors? }, ...] }
 *
 * One disposable engine applies the uncommitted transaction once and takes every
 * shot. `ok` is false when any shot fails; the shots that succeeded keep their
 * pictures. No time support yet: no shot takes a time.
 *
 * Checks, all on real PNG pixels from a WebGL2 page:
 *  1. Two cameras authored in the same uncommitted tx (tx.camera + iron.lookAt)
 *     look at one scene from opposite sides: the front sees the red box hide the
 *     blue one and the green marker on the right; the back sees the reverse.
 *  2. 2D shots of an uncommitted page: an explicit region at density 2, the
 *     default content framing, and density 0.5, each mapping authored corners to
 *     the pixels where they were drawn (origin + pixel / density).
 *  3. A bad middle shot (a missing source, then a region on a 3D camera) fails
 *     alone: ok false, its own errors, no image; the shots around it keep theirs.
 *  4. Each preview call starts exactly one preview worker and terminates it,
 *     however many shots it takes.
 *  5. The live document (version, save text, undo/redo) is untouched by every
 *     preview, the tx's refs stay pending, nothing leaks, and committing the same
 *     tx afterwards applies exactly what it held.
 *
 *   IRON_URL=http://localhost:5196/Ironfell/?gfx=webgl2&new=empty \
 *     bun .claude/skills/run-iron/code-bench/preview-shots-smoke.ts
 */
import assert from "node:assert/strict";
import { PageHost } from "./page-host";
import { decodePng } from "./png";

const URL = process.env.IRON_URL ?? "http://localhost:5196/Ironfell/?gfx=webgl2&new=empty";
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED|Engine message failed theme.*engine is not attached/s;
/** A 3D picture's size (capture.rs `VIEW_3D`). */
const VIEW_3D: [number, number] = [800, 600];

type Box = [number, number, number, number];
type ModelImage = { name: string; mediaType: string; data: string };
type Frame2d = { dims: "2d"; composition: string; pixel: "corner"; size: [number, number]; density: number; origin: [number, number]; bounds: Box; region: Box; content: Box | null };
type Frame3d = { dims: "3d"; composition: string; pixel: "corner"; size: [number, number]; camera: string | null };
type Shot = { ok: boolean; image?: string; frame?: Frame2d | Frame3d; errors?: string[] };
type ShotsPreview = { ok: boolean; version: number; shots: Shot[]; errors?: string[] };
type Snap = { version: number; save: string | null; canUndo: boolean | null; canRedo: boolean | null };
type WorkerWindow = { baseline: number; created: { url: string; alive: number; terminated: boolean }[] };

const near = (a: number, b: number, tol = 1) => Math.abs(a - b) <= tol;

/** Counts preview engines: `runtime/preview.ts` starts each from `../worker.ts`, as the live
 *  engine's own worker (made at boot, never terminated); code-model and image workers have
 *  other file names. Installed before any page script. */
const WORKER_PROBE = `(() => {
  const Native = globalThis.Worker;
  if (!Native || globalThis.__workerLog) return;
  const engine = (url) => /(^|\\/)worker\\.(ts|js)(\\?|$)|\\/worker-[^/]*\\.js(\\?|$)/.test(url);
  const log = (globalThis.__workerLog = []);
  const alive = () => log.filter((e) => e.engine && !e.terminated).length;
  globalThis.__engineWorkersAlive = alive;
  globalThis.Worker = class extends Native {
    constructor(url, options) {
      super(url, options);
      const entry = { url: String(url), engine: engine(String(url)), terminated: false, alive: 0 };
      log.push(entry);
      entry.alive = alive();
      this.__entry = entry;
    }
    postMessage(...args) {
      if (this.__entry.engine && globalThis.__holdPreview && args[0]?.ty === 'wasmData') {
        globalThis.__holdPreview();
        return;
      }
      return super.postMessage(...args);
    }
    terminate() { this.__entry.terminated = true; return super.terminate(); }
  };
})();`;

const SNAP_JS = `const waitFrames=(n=4)=>new Promise(r=>{const f=()=>(--n<=0?r(true):requestAnimationFrame(f));requestAnimationFrame(f)});
const snap=async(wantVer)=>{await waitFrames(4);const g=(()=>{}).constructor("return this")().__iron;
if(wantVer!==undefined&&typeof g?.protocolState==="function")for(let i=0;i<20&&g.protocolState().version<wantVer;i++)await waitFrames(1);
const p=typeof g?.protocolState==="function"?g.protocolState():null;
return{version:(await iron.index()).version,save:typeof g?.save==="function"?await g.save():null,canUndo:p?p.canUndo:null,canRedo:p?p.canRedo:null}};
const workers=async(fn)=>{const page=(()=>{}).constructor("return this")(),log=page.__workerLog,mark=log.length,baseline=page.__engineWorkersAlive();const value=await fn();
return{value,workers:{baseline,created:log.slice(mark).filter(e=>e.engine).map(({url,alive,terminated})=>({url,alive,terminated}))}}};`;

const runSdk = async (host: PageHost, script: string): Promise<{ returned: any; images: ModelImage[] }> => {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(SNAP_JS + "\n" + script)})`)) as any;
  assert.ok(res?.ok, res?.error ?? JSON.stringify(res));
  return { returned: res.returned, images: res.images ?? [] };
};

/** The image a returned marker (`[name: image N, attached]`) points at. */
function attached(marker: string | undefined, images: ModelImage[], label: string): ModelImage {
  const m = /^\[(.+): image (\d+), attached\]$/.exec(marker ?? "");
  assert.ok(m, `${label}: expected an attached image marker, got ${JSON.stringify(marker)}`);
  const image = images[Number(m[2]) - 1];
  assert.ok(image, `${label}: marker ${marker} points past the ${images.length} attached images`);
  assert.equal(image.name, m[1], `${label}: marker name`);
  assert.equal(image.mediaType, "image/png", `${label}: media type`);
  return image;
}

type Pixels = { w: number; h: number; count: Record<"red" | "green" | "blue", number>; centroidX: Record<"red" | "green" | "blue", number>; first: Record<"red" | "blue", [number, number] | null> };

function classify(image: ModelImage): Pixels {
  const { w, h, bpp, data } = decodePng(Buffer.from(image.data, "base64"));
  const count = { red: 0, green: 0, blue: 0 }, sumX = { red: 0, green: 0, blue: 0 };
  const first: Pixels["first"] = { red: null, blue: null };
  for (let i = 0, p = 0; i < data.length; i += bpp, p++) {
    if (bpp === 4 && data[i + 3] < 180) continue;
    const r = data[i], g = data[i + 1], b = data[i + 2], x = p % w, y = Math.floor(p / w);
    const c = r > 170 && g < 80 && b < 80 ? "red" : g > 170 && r < 80 && b < 80 ? "green" : b > 170 && r < 80 && g < 90 ? "blue" : null;
    if (!c) continue;
    count[c]++; sumX[c] += x + 0.5;
    if (c !== "green" && !first[c]) first[c] = [x, y];
  }
  const centroidX = { red: sumX.red / (count.red || 1), green: sumX.green / (count.green || 1), blue: sumX.blue / (count.blue || 1) };
  return { w, h, count, centroidX, first };
}

/** The top-left pixel of an axis-aligned rectangle's colour: the column of its leftmost
 *  pixel and the row of its topmost one (raster order finds the top row first). */
function topLeft(image: ModelImage, colour: "red" | "blue"): [number, number] | null {
  const { w, bpp, data } = decodePng(Buffer.from(image.data, "base64"));
  let left = Infinity, top = Infinity;
  for (let i = 0, p = 0; i < data.length; i += bpp, p++) {
    if (bpp === 4 && data[i + 3] < 180) continue;
    const r = data[i], g = data[i + 1], b = data[i + 2];
    const hit = colour === "red" ? r > 170 && g < 80 && b < 80 : b > 170 && r < 80 && g < 90;
    if (hit) { left = Math.min(left, p % w); top = Math.min(top, Math.floor(p / w)); }
  }
  return Number.isFinite(left) ? [left, top] : null;
}

function assertUnchanged(before: Snap, after: Snap, label: string) {
  assert.ok(typeof before.save === "string" && before.save.length > 0, `${label}: live save unavailable`);
  assert.equal(after.version, before.version, `${label}: version changed`);
  assert.equal(after.save, before.save, `${label}: live save changed`);
  assert.deepEqual([after.canUndo, after.canRedo], [before.canUndo, before.canRedo], `${label}: undo/redo changed`);
}

function assertOneWorker(w: WorkerWindow, shots: number, label: string) {
  assert.equal(w.created.length, 1, `${label}: ${shots} shots started ${w.created.length} preview workers: ${JSON.stringify(w.created)}`);
  assert.equal(w.created[0].alive, w.baseline + 1, `${label}: another engine worker was alive beside the preview's: ${JSON.stringify(w)}`);
  assert.ok(w.created[0].terminated, `${label}: preview worker still running after preview returned`);
}

function assertFrame3d(shot: Shot, label: string): Frame3d {
  assert.ok(shot.ok, `${label}: shot failed: ${JSON.stringify(shot.errors)}`);
  const f = shot.frame as Frame3d;
  assert.equal(f?.dims, "3d", `${label}: frame ${JSON.stringify(f)}`);
  assert.deepEqual(f.size, VIEW_3D, `${label}: 3D size`);
  assert.ok(typeof f.camera === "string" && f.camera.length > 0, `${label}: frame names no camera: ${JSON.stringify(f)}`);
  assert.equal(shot.errors, undefined, `${label}: errors on a good shot`);
  return f;
}

/** Front: red hides blue, green marker (+X) on the right. Back: blue hides red, marker on the left. */
function assertSide(px: Pixels, side: "front" | "back", label: string) {
  assert.deepEqual([px.w, px.h], VIEW_3D, `${label}: PNG size`);
  const [hider, hidden] = side === "front" ? (["red", "blue"] as const) : (["blue", "red"] as const);
  assert.ok(px.count[hider] > 5000, `${label}: expected the ${hider} box nearest the ${side} camera: ${JSON.stringify(px.count)}`);
  assert.ok(px.count[hidden] < 50, `${label}: the ${hidden} box should be hidden behind the ${hider} one: ${JSON.stringify(px.count)}`);
  assert.ok(px.count.green > 300, `${label}: missing green +X marker: ${JSON.stringify(px.count)}`);
  assert.ok(near(px.centroidX[hider], px.w / 2, px.w * 0.05), `${label}: ${hider} box off centre: ${px.centroidX[hider]}`);
  const markerRight = px.centroidX.green > px.w / 2;
  assert.equal(markerRight, side === "front", `${label}: +X marker at x=${px.centroidX.green.toFixed(1)}; the ${side} camera should show it on the ${side === "front" ? "right" : "left"}`);
}

/** A 2D shot's frame is the exact transform its pixels were drawn with, and authored corners land there. */
function assertFrame2d(shot: Shot, image: ModelImage, want: { region?: Box; density: number; content: Box; red: [number, number]; blue: [number, number] | null }, label: string): Frame2d {
  assert.ok(shot.ok, `${label}: shot failed: ${JSON.stringify(shot.errors)}`);
  const f = shot.frame as Frame2d;
  assert.equal(f?.dims, "2d", `${label}: frame ${JSON.stringify(f)}`);
  assert.equal(f.pixel, "corner");
  assert.equal(f.density, want.density, `${label}: density`);
  const pad = 16, region: Box = want.region ?? [want.content[0] - pad, want.content[1] - pad, want.content[2] + pad, want.content[3] + pad];
  f.region.forEach((v, i) => assert.ok(near(v, region[i], 0.5), `${label}: region ${JSON.stringify(f.region)} vs ${JSON.stringify(region)}`));
  assert.ok(f.content && f.content.every((v, i) => near(v, want.content[i], 1)), `${label}: content ${JSON.stringify(f.content)} vs ${JSON.stringify(want.content)}`);
  if (want.region) assert.deepEqual(f.origin, [want.region[0], want.region[1]], `${label}: origin`);
  const size = [Math.ceil((region[2] - region[0]) * want.density), Math.ceil((region[3] - region[1]) * want.density)];
  f.size.forEach((v, i) => assert.ok(near(v, size[i]), `${label}: size ${JSON.stringify(f.size)} vs ${JSON.stringify(size)}`));
  const { w, h } = decodePng(Buffer.from(image.data, "base64"));
  assert.deepEqual(f.size, [w, h], `${label}: frame size vs PNG`);
  f.bounds.forEach((v, i) => assert.ok(near(v, [f.origin[0], f.origin[1], f.origin[0] + w / f.density, f.origin[1] + h / f.density][i], 1e-6), `${label}: bounds ${JSON.stringify(f.bounds)}`));
  const toPixel = (p: [number, number]) => [(p[0] - f.origin[0]) * f.density, (p[1] - f.origin[1]) * f.density];
  const fromPixel = (p: [number, number]) => [f.origin[0] + p[0] / f.density, f.origin[1] + p[1] / f.density];
  for (const colour of ["red", "blue"] as const) {
    const corner = want[colour], seen = topLeft(image, colour);
    if (!corner) { assert.equal(seen, null, `${label}: ${colour} drawn outside its region at ${JSON.stringify(seen)}`); continue; }
    const expected = toPixel(corner);
    assert.ok(seen && near(seen[0], expected[0]) && near(seen[1], expected[1]), `${label}: ${colour} corner ${JSON.stringify(corner)} at pixel ${JSON.stringify(seen)}, frame says ${JSON.stringify(expected)}`);
    const back = fromPixel([seen[0] + 0.5, seen[1] + 0.5]);
    assert.ok(near(back[0], corner[0], 1 / f.density + 0.5) && near(back[1], corner[1], 1 / f.density + 0.5), `${label}: ${colour} pixel maps back to ${JSON.stringify(back)}, not ${JSON.stringify(corner)}`);
  }
  return f;
}

// The scene: red box nearer +Z, blue box nearer -Z, same size, so each hides the other from
// its own side; a green marker at +X tells left from right.
const sceneSource = `defineModel((inputs, ui) => ({ scene: [
  ui.mesh3d({ key: "red", shape: "box", pos: [0, 0, 1.5], scale: [2, 2, 2], color: "#e02020", unlit: true }),
  ui.mesh3d({ key: "blue", shape: "box", pos: [0, 0, -1.5], scale: [2, 2, 2], color: "#2040e0", unlit: true }),
  ui.mesh3d({ key: "marker", shape: "box", pos: [3, 0, 0], scale: [1, 1, 1], color: "#20c020", unlit: true }),
] }))`;
// The page: red at (40, 30) 200×100, blue at (300, 30) 100×100, so content is [40, 30, 400, 130].
const RED: [number, number] = [40, 30], BLUE: [number, number] = [300, 30], CONTENT: Box = [40, 30, 400, 130];
const REGION: Box = [30, 20, 130, 90], HALF: Box = [0, 0, 400, 200];

const host = await PageHost.launch({ size: "1200x800@1" });
try {
  await host.page.addInitScript(WORKER_PROBE);
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  const unexpectedBoot = host.takeLogs().errors.filter((e) => !KNOWN_BOOT_ERR.test(e));
  assert.equal(unexpectedBoot.length, 0, `unexpected boot errors: ${JSON.stringify(unexpectedBoot)}`);
  assert.ok(await host.eval("return Array.isArray(globalThis.__workerLog)"), "worker probe not installed");

  const { returned: s, images } = await runSdk(host, `
    const before = await snap(), tx = await iron.tx();
    const scene = tx.createComposition("ShotsScene", "3d");
    const model = tx.createCodeModel(scene, { name: "Opposed", source: ${JSON.stringify(sceneSource)} });
    const frontPos = [0, 0, 8], backPos = [0, 0, -8];
    const front = tx.camera(scene, { name: "Front", position: frontPos, rotation: iron.lookAt(frontPos, [0, 0, 0]), fov: 0.8, aspect: 4 / 3 });
    const back = tx.camera(scene, { name: "Back", position: backPos, rotation: iron.lookAt(backPos, [0, 0, 0]), fov: 0.8, aspect: 4 / 3 });
    const page = tx.createComposition("ShotsPage", "2d");
    tx.createNode(page, "rect", { name: "Red", x: ${RED[0]}, y: ${RED[1]}, width: 200, height: 100, fill: "#e02020" });
    tx.createNode(page, "rect", { name: "Blue", x: ${BLUE[0]}, y: ${BLUE[1]}, width: 100, height: 100, fill: "#2040e0" });
    const refs = () => [scene, model, front, back, page].map((r) => ({ alias: r.alias, id: r.id ?? null, str: String(r) }));
    const pending = refs();

    const good = await workers(() => tx.preview({ shots: [
      { source: front }, { source: back },
      { source: page, region: ${JSON.stringify(REGION)}, density: 2 },
      { source: page },
      { source: page, region: ${JSON.stringify(HALF)}, density: 0.5 },
    ] }));
    const afterGood = await snap(), refsAfterGood = refs();

    const bad = await workers(() => tx.preview({ shots: [
      { source: front }, { source: "#999999" }, { source: back, region: [0, 0, 10, 10] }, { source: page, region: ${JSON.stringify(REGION)}, density: 2 },
    ] }));
    const afterBad = await snap(), refsAfterBad = refs();

    const leaked = [];
    for (const name of ["ShotsScene", "ShotsPage"]) leaked.push(...await iron.find({ type: "composition", name }));
    for (const name of ["Front", "Back"]) leaked.push(...await iron.find({ type: "camera", name }));

    const committed = await tx.commit("commit after shots", before.version);
    const afterCommit = committed?.ok ? await snap(committed.version) : null;
    const counts = {};
    for (const [type, name] of [["composition", "ShotsScene"], ["composition", "ShotsPage"], ["camera", "Front"], ["camera", "Back"], ["rect", "Red"], ["rect", "Blue"]])
      counts[type + ":" + name] = (await iron.find({ type, name })).length;
    return { before, pending, good, afterGood, refsAfterGood, bad, afterBad, refsAfterBad, leaked, committed, afterCommit, counts };
  `);

  const failures: string[] = [];
  const check = (name: string, fn: () => void) => {
    try { fn(); } catch (e) { failures.push(`${name}: ${e instanceof Error ? e.message : String(e)}`); }
  };
  const good: ShotsPreview = s.good.value, bad: ShotsPreview = s.bad.value;
  const summary: Record<string, unknown> = {};

  check("good preview shape", () => {
    assert.ok(good?.ok === true, `expected ok: ${JSON.stringify(good)}`);
    assert.equal(good.version, s.before.version, "version is not the live version it started from");
    assert.ok(Array.isArray(good.shots) && good.shots.length === 5, `expected 5 shots, got ${JSON.stringify(good.shots?.length)}`);
    assert.ok(good.shots.every((shot) => shot.ok), `a shot failed: ${JSON.stringify(good.shots.map((x) => x.errors))}`);
  });
  check("opposing cameras", () => {
    const [front, back] = good.shots;
    const ff = assertFrame3d(front, "front"), fb = assertFrame3d(back, "back");
    assert.notEqual(ff.camera, fb.camera, "both shots report the same camera");
    assert.equal(ff.composition, fb.composition, "both cameras should be in one composition");
    const pf = classify(attached(front.image, images, "front")), pb = classify(attached(back.image, images, "back"));
    assertSide(pf, "front", "front"); assertSide(pb, "back", "back");
    summary.front = pf.count; summary.back = pb.count;
  });
  check("2D region density 2", () => {
    const shot = good.shots[2];
    assertFrame2d(shot, attached(shot.image, images, "region"), { region: REGION, density: 2, content: CONTENT, red: RED, blue: null }, "region");
  });
  check("2D default framing", () => {
    const shot = good.shots[3];
    assertFrame2d(shot, attached(shot.image, images, "default"), { density: 1, content: CONTENT, red: RED, blue: BLUE }, "default");
  });
  check("2D density 0.5", () => {
    const shot = good.shots[4];
    assertFrame2d(shot, attached(shot.image, images, "half"), { region: HALF, density: 0.5, content: CONTENT, red: RED, blue: BLUE }, "half");
  });
  check("2D shots share one composition", () => {
    const comps = good.shots.slice(2).map((x) => x.frame?.composition);
    assert.ok(typeof comps[0] === "string" && comps.every((c) => c === comps[0]), JSON.stringify(comps));
  });
  check("good: one preview worker", () => assertOneWorker(s.good.workers, 5, "good"));

  check("bad middle shots isolated", () => {
    assert.ok(bad?.ok === false, `expected ok false when a shot fails: ${JSON.stringify(bad)}`);
    assert.equal(bad.version, s.before.version, "version");
    assert.ok(Array.isArray(bad.shots) && bad.shots.length === 4, `every shot keeps its slot: ${JSON.stringify(bad.shots?.length)}`);
    for (const [i, why] of [[1, "missing source"], [2, "region on a 3D camera"]] as const) {
      const shot = bad.shots[i];
      assert.equal(shot.ok, false, `shot ${i} (${why}) should fail: ${JSON.stringify(shot)}`);
      assert.equal(shot.image, undefined, `shot ${i} (${why}) has an image`);
      assert.ok(Array.isArray(shot.errors) && shot.errors.length > 0 && shot.errors.every((e) => typeof e === "string" && e.length > 0), `shot ${i} (${why}) errors: ${JSON.stringify(shot.errors)}`);
    }
    assertFrame3d(bad.shots[0], "bad[0] front");
    assertSide(classify(attached(bad.shots[0].image, images, "bad[0]")), "front", "bad[0] front");
    const last = bad.shots[3];
    assertFrame2d(last, attached(last.image, images, "bad[3]"), { region: REGION, density: 2, content: CONTENT, red: RED, blue: null }, "bad[3] region");
    const markers = [bad.shots[0].image, bad.shots[3].image];
    assert.notEqual(markers[0], markers[1], "the two good shots share one image");
  });
  check("bad: one preview worker", () => assertOneWorker(s.bad.workers, 4, "bad"));
  check("attached images", () => {
    assert.equal(images.length, 7, `expected 5 + 2 attached images (none for failed shots), got ${images.length}`);
  });

  check("live document isolation", () => {
    assertUnchanged(s.before, s.afterGood, "after good preview");
    assertUnchanged(s.before, s.afterBad, "after bad preview");
    assert.equal(s.leaked.length, 0, `preview leaked into the live document: ${JSON.stringify(s.leaked)}`);
  });
  check("transaction isolation", () => {
    assert.ok(s.pending.every((r: any) => r.id === null && r.str === r.alias), `refs not pending before preview: ${JSON.stringify(s.pending)}`);
    assert.deepEqual(s.refsAfterGood, s.pending, "good preview changed the tx's refs");
    assert.deepEqual(s.refsAfterBad, s.pending, "bad preview changed the tx's refs");
    assert.ok(s.committed?.ok && s.committed.version > s.before.version, `commit after previews failed: ${JSON.stringify(s.committed)}`);
    assert.equal(s.afterCommit?.version, s.committed.version, "committed version not reached");
    assert.deepEqual(s.counts, { "composition:ShotsScene": 1, "composition:ShotsPage": 1, "camera:Front": 1, "camera:Back": 1, "rect:Red": 1, "rect:Blue": 1 },
      "commit after previews did not apply exactly the tx's intents");
  });

  // Hold startup in a disposable worker. A scope switch must release it
  // without waiting for the deadline or returning the previous scope's pixels.
  const switched = await runSdk(host, `
    const tx = await iron.tx(), page = tx.createComposition("Interrupted", "2d");
    const page$ = (()=>{}).constructor("return this")();
    const baseline = page$.__engineWorkersAlive();
    const started = new Promise(resolve => page$.__holdPreview = resolve);
    try {
      const pending = tx.preview({ shots: [{ source: page }] });
      await Promise.race([started, pending.then(() => { throw Error("preview ended before worker start"); })]);
      await page$.__iron.scopes.create('empty');
      return { result: await pending, baseline, alive: page$.__engineWorkersAlive() };
    } finally { delete page$.__holdPreview; }
  `);
  assert.equal(switched.returned.result.ok, false);
  assert.match(JSON.stringify(switched.returned.result.errors), /document changed/);
  assert.equal(switched.returned.alive, switched.returned.baseline);
  assert.equal(switched.images.length, 0);
  console.log("PASS: scope switch cancels preview during worker startup");

  const { errors } = host.takeLogs();
  if (errors.length) failures.push(`console/page errors: ${JSON.stringify(errors)}`);
  assert.equal(failures.length, 0, failures.join("\n"));
  console.log(`PASS: tx.preview shots: opposing lookAt cameras, 2D region/density mapping, bad middle shots isolated, one worker per preview, live and tx isolation (${JSON.stringify(summary)})`);
} finally { await host.close().catch(() => {}); }
