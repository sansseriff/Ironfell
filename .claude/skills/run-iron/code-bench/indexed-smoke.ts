#!/usr/bin/env bun
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PageHost } from "./page-host";
import { readPng, type PngImage } from "./png";

const URL = process.env.IRON_URL ?? "http://localhost:5196/Ironfell/?gfx=webgl2&new=empty&showcase=0";
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED|Engine message failed theme.*engine is not attached/s;

function analyze(img: PngImage) {
  let red = 0, green = 0, blue = 0, rx = 0, gx = 0, bx = 0;
  for (let y = 0; y < img.h; y++) {
    for (let x = 0; x < img.w; x++) {
      const i = (y * img.w + x) * img.bpp;
      const r = img.data[i], g = img.data[i + 1], b = img.data[i + 2];
      if (r > 170 && g < 80 && b < 80) { red++; rx += x; }
      else if (g > 170 && r < 80 && b < 80) { green++; gx += x; }
      else if (b > 170 && r < 80 && g < 80) { blue++; bx += x; }
    }
  }
  return { red, green, blue, redX: red ? rx / red : 0, greenX: green ? gx / green : 0, blueX: blue ? bx / blue : 0 };
}

function diffPixels(a: PngImage, b: PngImage): number {
  assert.equal(a.w, b.w);
  assert.equal(a.h, b.h);
  let changed = 0;
  for (let i = 0, n = a.w * a.h; i < n; i++) {
    const ia = i * a.bpp, ib = i * b.bpp;
    if (Math.abs(a.data[ia] - b.data[ib]) + Math.abs(a.data[ia + 1] - b.data[ib + 1]) + Math.abs(a.data[ia + 2] - b.data[ib + 2]) > 30) changed++;
  }
  return changed;
}

const settle = (host: PageHost) => host.eval(`
  return await new Promise(r => { let n = 0; const f = () => (++n >= 8 ? r(true) : requestAnimationFrame(f)); requestAnimationFrame(f); });
`);

const runSdk = async (host: PageHost, script: string) => {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(script)})`)) as any;
  assert.ok(res?.ok, res?.error ?? JSON.stringify(res));
  return res.returned;
};

const tmp = mkdtempSync(join(tmpdir(), "iron-indexed-smoke-"));
const host = await PageHost.launch({ size: "1200x800@1" });
try {
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  await host.ironStudy(960, 640);
  await settle(host);
  const unexpectedBoot = host.takeLogs().errors.filter((e) => !KNOWN_BOOT_ERR.test(e));
  assert.equal(unexpectedBoot.length, 0, `unexpected boot errors: ${JSON.stringify(unexpectedBoot)}`);

  const initialGeom = `positions: [-2, -1.25, 0, 2, -1.25, 0, 2, 1.25, 0, -2, 1.25, 0], indices: [0, 1, 2, 0, 2, 3], colors: [1, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0, 1]`;
  const editedGeom = `positions: [0.5, -1, 0, 2.5, -1, 0, 2.5, 1.5, 0], indices: [0, 1, 2], colors: [0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1]`;
  const source = `function run(inputs, ui) { return { scene: [ui.mesh3d({ key: "surface", shape: "indexed", pos: [0, 0, 0], color: "#ffffff", unlit: true, geometry: { ${initialGeom} } })] }; }`;

  const setup = await runSdk(host, `
    const idx = await iron.index();
    const page = (idx.compositions.find(c => c.name === "main") ?? idx.compositions[0]).id;
    const tx = await iron.tx();
    const scene = tx.createComposition("IndexedSmoke", "3d");
    const cam = tx.camera(scene, { name: "Front", position: [0, 0, 5], fov: 0.8, aspect: 1.5 });
    tx.embed(page, scene, { name: "SurfaceView", x: 0, y: 0, width: 960, height: 640, camera: cam });
    const model = tx.createCodeModel(scene, { name: "IndexedSurface", source: ${JSON.stringify(source)} });
    const r = await tx.commit("create indexed surface");
    if (!r.ok) throw new Error(JSON.stringify(r));
    return { sceneId: scene.id, modelId: model.id, bounds: await iron.scene3d(scene.id), version: (await iron.index()).version };
  `);

  assert.equal(setup.bounds.length, 1, JSON.stringify(setup.bounds));
  assert.deepEqual(setup.bounds[0].min, [-2, -1.25, 0]);
  assert.deepEqual(setup.bounds[0].max, [2, 1.25, 0]);

  await settle(host);
  const beforeImg = readPng(await host.shot(join(tmp, "before.png")));
  const before = analyze(beforeImg);
  assert.ok(before.red > 500 && before.blue > 500, `expected red & blue vertex-colored pixels: ${JSON.stringify(before)}`);
  assert.ok(before.green < 50, `unexpected green pixels before edit: ${JSON.stringify(before)}`);
  assert.ok(before.redX < before.blueX, `expected red left of blue: ${JSON.stringify(before)}`);

  const edited = await runSdk(host, `
    const tx = await iron.tx();
    tx.editModel(${JSON.stringify(setup.modelId)}, ${JSON.stringify(initialGeom)}, ${JSON.stringify(editedGeom)});
    const r = await tx.commit("edit indexed surface", ${setup.version});
    if (!r.ok) throw new Error(JSON.stringify(r));
    return { bounds: await iron.scene3d(${JSON.stringify(setup.sceneId)}), miss: await iron.raycast(${JSON.stringify(setup.sceneId)}, [-1, 0, 5], [0, 0, -1]), hit: await iron.raycast(${JSON.stringify(setup.sceneId)}, [2, -0.5, 5], [0, 0, -1]) };
  `);

  assert.equal(edited.bounds.length, 1, JSON.stringify(edited.bounds));
  assert.deepEqual(edited.bounds[0].min, [0.5, -1, 0]);
  assert.deepEqual(edited.bounds[0].max, [2.5, 1.5, 0]);
  assert.equal(edited.miss.length, 0, `old geometry still hit: ${JSON.stringify(edited.miss)}`);
  assert.equal(edited.hit.length, 1, `edited geometry missed: ${JSON.stringify(edited.hit)}`);

  await settle(host);
  const afterImg = readPng(await host.shot(join(tmp, "after.png")));
  const after = analyze(afterImg);
  const changed = diffPixels(beforeImg, afterImg);
  assert.ok(after.green > 500, `expected green pixels after edit: ${JSON.stringify(after)}`);
  assert.ok(after.red < 50 && after.blue < 50, `expected red/blue gone after edit: ${JSON.stringify(after)}`);
  assert.ok(after.greenX > (before.redX + before.blueX) / 2, `expected edited surface shifted right: before=${JSON.stringify(before)} after=${JSON.stringify(after)}`);
  assert.ok(changed > 2000, `expected screenshot pixel diff > 2000, got ${changed}`);

  const { errors } = host.takeLogs();
  assert.equal(errors.length, 0, `console/page errors: ${JSON.stringify(errors)}`);
  console.log(`PASS: indexed unlit vertex-colored render & tx.editModel (before=${JSON.stringify(before)}, after=${JSON.stringify(after)}, diff=${changed})`);
} finally {
  await host.close().catch(() => {});
  rmSync(tmp, { recursive: true, force: true });
}
