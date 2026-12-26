#!/usr/bin/env bun
import assert from "node:assert/strict";
import { PageHost } from "./page-host";
import { decodePng } from "./png";

const URL = process.env.IRON_URL ?? "http://localhost:5196/Ironfell/?gfx=webgl2&new=empty";
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED|Engine message failed theme.*engine is not attached/s;
const W = 400, H = 240;

type ModelImage = { name: string; mediaType: string; data: string };
type PreviewResult = { ok: boolean; version: number; image?: string; errors?: string[] };
type Snap = { version: number; save: string | null; canUndo: boolean | null; canRedo: boolean | null };

function decodeAndCount(marker: string | undefined, images: ModelImage[] | undefined) {
  assert.ok(Array.isArray(images) && images.length === 1, `expected 1 attached image, got ${images?.length ?? "none"}`);
  assert.equal(marker, `[${images[0].name}: image 1, attached]`, `unexpected preview image marker: ${JSON.stringify(marker)}`);
  assert.equal(images[0].mediaType, "image/png", `expected image/png, got ${images[0].mediaType}`);
  const { w, h, bpp, data } = decodePng(Buffer.from(images[0].data, "base64"));
  let red = 0, green = 0, blue = 0;
  for (let i = 0; i < data.length; i += bpp) {
    const r = data[i], g = data[i + 1], b = data[i + 2];
    if (r > 170 && g < 80 && b < 80) red++;
    else if (g > 170 && r < 80 && b < 80) green++;
    else if (b > 170 && r < 80 && g < 90) blue++;
  }
  return { w, h, red, green, blue };
}

function assertUnchanged(before: Snap, after: Snap, label: string) {
  assert.ok(typeof before.save === "string" && before.save.length > 0, `${label}: live save unavailable`);
  assert.equal(after.version, before.version, `${label}: version changed`);
  assert.equal(after.save, before.save, `${label}: live save changed`);
  assert.deepEqual([after.canUndo, after.canRedo], [before.canUndo, before.canRedo], `${label}: undo/redo changed`);
}

const SNAP_JS = `const waitFrames=(n=4)=>new Promise(r=>{const f=()=>(--n<=0?r(true):requestAnimationFrame(f));requestAnimationFrame(f)});
const snap=async()=>{await waitFrames(4);const g=(()=>{}).constructor("return this")().__iron,p=typeof g?.protocolState==="function"?g.protocolState():null;
return{version:(await iron.index()).version,save:typeof g?.save==="function"?await g.save():null,canUndo:p?p.canUndo:null,canRedo:p?p.canRedo:null}};`;

const runSdk = async (host: PageHost, script: string): Promise<{ returned: any; images?: ModelImage[] }> => {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(SNAP_JS + "\n" + script)})`)) as any;
  assert.ok(res?.ok, res?.error ?? JSON.stringify(res));
  return { returned: res.returned, images: res.images };
};

const box3dSource = `defineModel((inputs, ui) => ({ scene: [ui.mesh3d({ key: "box", shape: "box", pos: [0, 0, 0], scale: [2.5, 2.5, 2.5], color: "#e02020", unlit: true })] }))`;
const indexedGeom = `positions: [-2, -1.25, 0, 2, -1.25, 0, 2, 1.25, 0, -2, 1.25, 0], indices: [0, 1, 2, 0, 2, 3], colors: [1, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1]`;
const indexed3dSource = `defineModel((inputs, ui) => ({ scene: [ui.mesh3d({ key: "surface", shape: "indexed", pos: [0, 0, 0], color: "#ffffff", unlit: true, geometry: { ${indexedGeom} } })] }))`;

const host = await PageHost.launch({ size: "1200x800@1" });
try {
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  const unexpectedBoot = host.takeLogs().errors.filter((e) => !KNOWN_BOOT_ERR.test(e));
  assert.equal(unexpectedBoot.length, 0, `unexpected boot errors: ${JSON.stringify(unexpectedBoot)}`);

  const failures: string[] = [];
  const check = async <T>(name: string, fn: () => Promise<T>): Promise<T | null> => {
    try { return await fn(); } catch (e) { failures.push(`${name}: ${e instanceof Error ? e.message : String(e)}`); return null; }
  };

  // 1. Preview uncommitted 3D scene directly (Ref): real PNG red 3D pixels, live isolation, refs untouched.
  const c1 = await check("preview3d", async () => {
    const { returned: s1, images: img1 } = await runSdk(host, `
      const before = await snap(), tx = await iron.tx();
      const scene = tx.createComposition("Preview3D", "3d");
      const model = tx.createCodeModel(scene, { name: "RedBox", source: ${JSON.stringify(box3dSource)} });
      const preview = await tx.preview({ composition: scene, width: ${W}, height: ${H} });
      const afterPreview = await snap();
      const leaked = await iron.find({ type: "composition", name: "Preview3D" });
      return { before, aliases: [scene.alias, model.alias], preview, afterPreview, refsAfter: { sceneId: scene.id ?? null, modelId: model.id ?? null, sceneStr: String(scene), modelStr: String(model) }, leaked };
    `);
    const p1: PreviewResult = s1.preview;
    assert.ok(p1.ok && p1.version === s1.before.version, `preview failed: ${JSON.stringify(p1)}`);
    const c = decodeAndCount(p1.image, img1);
    assert.ok(c.red > 500 && c.green < 50 && c.blue < 50, `expected red 3D preview pixels: ${JSON.stringify(c)}`);
    assertUnchanged(s1.before, s1.afterPreview, "preview3d");
    assert.deepEqual(s1.refsAfter, { sceneId: null, modelId: null, sceneStr: s1.aliases[0], modelStr: s1.aliases[1] });
    assert.equal(s1.leaked.length, 0, `leaked composition: ${JSON.stringify(s1.leaked)}`);
    return c;
  });

  // 2. Preview uncommitted 2D page with embedded uncommitted 3D scene: real 3D red+blue + 2D green pixels, live isolation.
  const c2 = await check("preview2dWith3d", async () => {
    const { returned: s2, images: img2 } = await runSdk(host, `
      const before = await snap(), tx = await iron.tx();
      const page = tx.createComposition("Preview2DWith3D", "2d");
      const scene = tx.createComposition("Embedded3D", "3d");
      const cam = tx.camera(scene, { name: "Front", position: [0, 0, 5], fov: 0.8, aspect: 4 / 3 });
      tx.createCodeModel(scene, { name: "IndexedSurface", source: ${JSON.stringify(indexed3dSource)} });
      tx.embed(page, scene, { name: "View3D", x: 0, y: 0, width: 320, height: 240, camera: cam });
      tx.createNode(page, "rect", { name: "GreenStrip", x: 332, y: 0, width: 68, height: 240, fill: "#20c020" });
      const preview = await tx.preview({ composition: page, width: ${W}, height: ${H} });
      const afterPreview = await snap();
      const leaked = [...await iron.find({ type: "composition", name: "Preview2DWith3D" }), ...await iron.find({ type: "composition", name: "Embedded3D" })];
      return { before, aliases: [page.alias, scene.alias], preview, afterPreview, refsAfter: { pageId: page.id ?? null, sceneId: scene.id ?? null, pageStr: String(page), sceneStr: String(scene) }, leaked };
    `);
    const p2: PreviewResult = s2.preview;
    assert.ok(p2.ok && p2.version === s2.before.version, `preview failed: ${JSON.stringify(p2)}`);
    const c = decodeAndCount(p2.image, img2);
    assert.ok(c.red > 500 && c.blue > 500 && c.green > 500, `expected embedded 3D red+blue & 2D green preview pixels: ${JSON.stringify(c)}`);
    assertUnchanged(s2.before, s2.afterPreview, "preview2dWith3d");
    assert.deepEqual(s2.refsAfter, { pageId: null, sceneId: null, pageStr: s2.aliases[0], sceneStr: s2.aliases[1] });
    assert.equal(s2.leaked.length, 0, `leaked composition: ${JSON.stringify(s2.leaked)}`);
    return c;
  });

  const { errors } = host.takeLogs();
  if (errors.length) failures.push(`console/page errors: ${JSON.stringify(errors)}`);
  assert.equal(failures.length, 0, failures.join("\n"));
  console.log(`PASS: tx.preview 3D & 2D+embedded-3D pixels and isolation (p1=${JSON.stringify(c1)}, p2=${JSON.stringify(c2)})`);
} finally { await host.close().catch(() => {}); }
