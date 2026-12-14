#!/usr/bin/env bun
import assert from "node:assert/strict";
import { PageHost } from "./page-host";
import { decodePng, type PngImage } from "./png";

const URL = process.env.IRON_URL ?? "http://localhost:5196/Ironfell/?gfx=webgl2&new=empty&showcase=0";
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED/;
const IMG_W = 160;
const IMG_H = 120;

type ModelImage = { name: string; mediaType: string; data: string };
type CropBounds = { left: number; top: number; right: number; bottom: number };
type ImagePlaneState = { png: string } & CropBounds;
type PixelCounts = { w: number; h: number; red: number; blue: number; redX: number; blueX: number };
type ProtocolState = { version: number; canUndo: boolean; canRedo: boolean };

const FULL_CROP: CropBounds = { left: 0, top: 0, right: 1, bottom: 1 };
const RIGHT_HALF: CropBounds = { left: 0.5, top: 0, right: 1, bottom: 1 };

function countPixels(img: PngImage): PixelCounts {
  let red = 0, blue = 0, redX = 0, blueX = 0;
  for (let y = 0; y < img.h; y++) {
    for (let x = 0; x < img.w; x++) {
      const i = (y * img.w + x) * img.bpp;
      const r = img.data[i], g = img.data[i + 1], b = img.data[i + 2];
      if (r > 150 && g < 90 && b < 90) { red++; redX += x; }
      else if (b > 150 && r < 90 && g < 110) { blue++; blueX += x; }
    }
  }
  return { w: img.w, h: img.h, red, blue, redX: red ? redX / red : 0, blueX: blue ? blueX / blue : 0 };
}

function assertFullPixels(pixels: PixelCounts, label: string) {
  assert.ok(pixels.red > 500 && pixels.blue > 500, `${label}: expected red and blue pixels: ${JSON.stringify(pixels)}`);
  assert.ok(pixels.redX < pixels.blueX, `${label}: expected red left of blue: ${JSON.stringify(pixels)}`);
}

function assertRightHalfPixels(pixels: PixelCounts, label: string) {
  assert.ok(pixels.blue > 500 && pixels.red < 50, `${label}: expected only blue half pixels: ${JSON.stringify(pixels)}`);
}

function assertCrop(actual: ImagePlaneState | null, expected: CropBounds, label: string): ImagePlaneState {
  assert.ok(actual !== null, `${label}: readImagePlane returned null`);
  assert.ok(typeof actual.png === "string" && actual.png.length > 0, `${label}: missing base64 png`);
  assert.ok(!actual.png.startsWith("data:"), `${label}: expected raw base64 png, not data URL`);
  for (const key of ["left", "top", "right", "bottom"] as const) {
    assert.ok(
      typeof actual[key] === "number" && Math.abs(actual[key] - expected[key]) < 1e-6,
      `${label}: expected ${key}=${expected[key]}, got ${actual[key]} (${JSON.stringify({ left: actual.left, top: actual.top, right: actual.right, bottom: actual.bottom })})`,
    );
  }
  return actual;
}

const waitFrames = (host: PageHost, n = 6) => host.eval(`
  return await new Promise((resolve) => {
    let left = ${n};
    const tick = () => (--left <= 0 ? resolve(true) : requestAnimationFrame(tick));
    requestAnimationFrame(tick);
  });
`);

async function waitFor<T>(host: PageHost, fn: () => Promise<T | false | null | undefined>, label: string, timeoutMs = 5000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = await fn();
    if (value) return value;
    assert.ok(Date.now() < deadline, `timed out waiting for ${label}`);
    await host.page.waitForTimeout(30);
  }
}

const runSdk = async (host: PageHost, script: string) => {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(script)})`)) as any;
  assert.ok(res?.ok, res?.error ?? JSON.stringify(res));
  return res.returned;
};

const protocolState = (host: PageHost) => host.eval(`return window.__iron.protocolState()`) as Promise<ProtocolState>;

const readPlane = (host: PageHost, id: string) => host.eval(`
  const { OpfsScopeStorage } = await import('/Ironfell/src-ui/runtime/scope_storage.ts');
  const { encodeBase64 } = await import('/Ironfell/src-ui/runtime/image_decode.ts');
  const id = ${JSON.stringify(id)};
  const leaf = async name => (await __iron.call('leaf_json', [[id], 'mesh.' + name]))[id];
  if (await leaf('asset') !== 'image') return null;
  const resolved = await leaf('image');
  if (!/^[0-9a-f]{64}$/.test(resolved)) throw Error('unexpected image: ' + JSON.stringify(resolved));
  const bytes = await new OpfsScopeStorage().getAsset(__iron.scope().current.id, resolved);
  const [left, top, right, bottom] = await Promise.all(['left','top','right','bottom'].map(k => leaf('crop_' + k)));
  return { left, top, right, bottom, png: encodeBase64(bytes) };
`) as Promise<ImagePlaneState | null>;

async function captureCamera(host: PageHost, cameraId: string): Promise<PixelCounts> {
  await waitFrames(host, 6);
  const img = (await host.eval(`return await window.__iron.code.capture(${JSON.stringify(cameraId)})`)) as ModelImage;
  assert.ok(
    img && img.mediaType === "image/png" && typeof img.data === "string" && img.data.length > 0,
    `unexpected capture image: ${JSON.stringify(img)}`,
  );
  return countPixels(decodePng(Buffer.from(img.data, "base64")));
}

const host = await PageHost.launch({ size: process.env.SIZE ?? "1200x800@1" });
try {
  await host.goto(URL, "window.__iron?.code");
  await host.page.waitForSelector(".loading", { state: "detached", timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  const unexpectedBoot = host.takeLogs().errors.filter((e) => !KNOWN_BOOT_ERR.test(e));
  assert.equal(unexpectedBoot.length, 0, `unexpected boot errors: ${JSON.stringify(unexpectedBoot)}`);

  // 1. Create a 3D composition with a front camera via the SDK.
  const setup = await runSdk(host, `
    const tx = await iron.tx();
    const scene = tx.createComposition("ImagePlaneSmoke", "3d");
    const cam = tx.camera(scene, { name: "Front", position: [0, 0, 5], fov: 0.8, aspect: 4 / 3 });
    const r = await tx.commit("create image plane 3d comp");
    if (!r.ok) throw new Error(JSON.stringify(r));
    return { sceneId: scene.id, cameraId: cam.id };
  `);
  assert.ok(typeof setup.sceneId === "string" && setup.sceneId.startsWith("#"), `expected scene id: ${JSON.stringify(setup)}`);
  assert.ok(typeof setup.cameraId === "string" && setup.cameraId.startsWith("#"), `expected camera id: ${JSON.stringify(setup)}`);
  assert.equal(await readPlane(host, setup.cameraId), null, "non-image-plane node should read as null");

  // 2. Generate a two-color (red left, blue right) PNG File on a canvas and import it.
  await host.page.locator('[data-comp-pick]').click({ timeout: 5000 });
  await host.page.getByRole('menuitem', { name: /ImagePlaneSmoke/ }).click({ timeout: 5000 });
  await host.page.locator('[data-action="import-image"]').waitFor({ timeout: 5000 });
  await host.eval(`
    const canvas = document.createElement("canvas");
    canvas.width = ${IMG_W};
    canvas.height = ${IMG_H};
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("2d canvas context unavailable");
    ctx.fillStyle = "#ff0000";
    ctx.fillRect(0, 0, ${IMG_W / 2}, ${IMG_H});
    ctx.fillStyle = "#0000ff";
    ctx.fillRect(${IMG_W / 2}, 0, ${IMG_W / 2}, ${IMG_H});
    const blob = await new Promise((resolve, reject) =>
      canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("canvas.toBlob failed"))), "image/png"),
    );
    const file = new File([blob], "two-color.png", { type: "image/png" });
    const files = new DataTransfer();
    files.items.add(file);
    const picker = document.querySelector('[data-import-image-input]');
    picker.files = files.files;
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  `);
  const planeId = await waitFor(host, () => host.eval('return window.__iron.selection()[0]') as Promise<string>, 'import selection');
  assert.ok(typeof planeId === "string" && planeId.startsWith("#"), `expected mesh node id, got ${JSON.stringify(planeId)}`);

  const imported = assertCrop(await readPlane(host, planeId), FULL_CROP, "after import");
  const originalPng = imported.png;
  const storedPixels = countPixels(decodePng(Buffer.from(originalPng, "base64")));
  assert.equal(storedPixels.w, IMG_W, `unexpected stored png width: ${JSON.stringify(storedPixels)}`);
  assert.equal(storedPixels.h, IMG_H, `unexpected stored png height: ${JSON.stringify(storedPixels)}`);
  assertFullPixels(storedPixels, "stored png");

  // 3. Capture through the front camera and verify both halves render.
  const initialCapture = await captureCamera(host, setup.cameraId);
  assertFullPixels(initialCapture, "initial capture");

  // Pick a visible interior pixel after extraction, excluding toolbars and grips.
  const hits = await runSdk(host, `return await iron.raycast("${setup.sceneId}", [-0.5,0,5], [0,0,-1]);`);
  assert.equal(hits[0]?.id, planeId);
  await host.page.keyboard.press("Escape");
  await waitFrames(host);
  assert.deepEqual(await host.eval('return __iron.selection()'), []);
  const screen = decodePng(await host.page.screenshot({ scale: 'css' }));
  const red: [number, number][] = [];
  for (let y = 70; y < screen.h - 20; y++) {
    for (let x = 0; x < screen.w; x++) {
      const i = (y * screen.w + x) * screen.bpp;
      if (screen.data[i] > 150 && screen.data[i+1] < 70 && screen.data[i+2] < 70) red.push([x, y]);
    }
  }
  assert.ok(red.length > 100, 'image visible in the 3D panel');
  const [x, y] = red[Math.floor(red.length / 2)];
  await host.page.mouse.move(x, y);
  await waitFrames(host);
  await host.page.mouse.click(x, y);
  await waitFor(host, () => host.eval(`return __iron.selection()[0] === "${planeId}"`), 'image reselected by pointer');
  console.log('PASS: pointer and SDK select the same image after extraction');

  // The top-left red corner is a projected crop handle. Drag inward, cancel,
  // then repeat and exercise both directions of history.
  const [cx, cy] = red.reduce((a, b) => a[0]+a[1] < b[0]+b[1] ? a : b);
  const drag = async () => {
    await host.page.mouse.move(cx, cy);
    await waitFrames(host);
    await host.page.mouse.down();
    await waitFrames(host);
    await host.page.mouse.move(cx + 18, cy + 16, { steps: 6 });
    await waitFrames(host);
  };
  const beforeDrag = await protocolState(host);
  await drag();
  await host.page.keyboard.press("Escape");
  await host.page.mouse.up();
  await waitFrames(host);
  assertCrop(await readPlane(host, planeId), FULL_CROP, "cancelled handle drag");
  assert.equal((await protocolState(host)).version, beforeDrag.version);
  await drag();
  await host.page.mouse.up();
  await waitFrames(host);
  const dragged = await readPlane(host, planeId);
  assert.ok(dragged && dragged.left > 0 && dragged.top > 0, JSON.stringify([cx,cy,dragged?.left,dragged?.top]));
  assert.equal((await protocolState(host)).version, beforeDrag.version + 1);
  for (const [key, expected] of [["Meta+z", FULL_CROP], ["Meta+Shift+z", dragged], ["Meta+z", FULL_CROP]] as const) {
    await host.page.keyboard.press(key);
    await waitFrames(host);
    assertCrop(await readPlane(host, planeId), expected, key);
  }
  console.log("PASS: crop corner drag cancels, commits once, undoes and redoes");

  // 4. Crop to the right (blue) half; verify pixels update while original PNG stays intact.
  const beforeConflict = await protocolState(host);
  await drag();
  const edit = await runSdk(host, `const tx = await iron.tx(); tx.set("${planeId}", {"mesh.crop_left":0.5}); return await tx.commit("crop");`);
  await host.page.mouse.up();
  await waitFrames(host);
  assert.equal((await protocolState(host)).version, beforeConflict.version + 1, "concurrent SDK write cancels handle commit");
  assert.ok(edit.ok, JSON.stringify(edit));
  await waitFor(host, async () => (await readPlane(host, planeId))?.left === 0.5, 'crop applied');
  const cropped = assertCrop(await readPlane(host, planeId), RIGHT_HALF, "after crop");
  console.log("PASS: concurrent SDK crop cancels the pointer edit");
  assert.equal(cropped.png, originalPng, "crop mutated original png");
  const croppedCapture = await captureCamera(host, setup.cameraId);
  assertRightHalfPixels(croppedCapture, "cropped capture");

  // 5. Undo the crop and verify full bounds and both color halves return.
  const beforeUndo = await protocolState(host);
  assert.equal(beforeUndo.canUndo, true, `expected canUndo after crop: ${JSON.stringify(beforeUndo)}`);
  await host.page.keyboard.press("Meta+z");
  await waitFor(host, async () => {
    const s = await protocolState(host);
    return s.version > beforeUndo.version ? s : false;
  }, "undo");
  const undone = assertCrop(await readPlane(host, planeId), FULL_CROP, "after undo");
  assert.equal(undone.png, originalPng, "undo mutated original png");
  const undoneCapture = await captureCamera(host, setup.cameraId);
  assertFullPixels(undoneCapture, "undone capture");

  // 6. Redo the crop and verify right-half crop reapplies.
  const beforeRedo = await protocolState(host);
  assert.equal(beforeRedo.canRedo, true, `expected canRedo after undo: ${JSON.stringify(beforeRedo)}`);
  await host.page.keyboard.press("Meta+Shift+z");
  await waitFor(host, async () => {
    const s = await protocolState(host);
    return s.version > beforeRedo.version ? s : false;
  }, "redo");
  const redone = assertCrop(await readPlane(host, planeId), RIGHT_HALF, "after redo");
  assert.equal(redone.png, originalPng, "redo mutated original png");
  const redoneCapture = await captureCamera(host, setup.cameraId);
  assertRightHalfPixels(redoneCapture, "redone capture");

  // 7. Canonical save/load reload; verify crop, original PNG, and rendered pixels survive.
  const saved = (await host.eval(`
    const text = await window.__iron.save();
    await window.__iron.load(text);
    return text;
  `)) as string;
  assert.ok(typeof saved === "string" && saved.length > 0, "save returned empty document");
  await waitFor(host, async () => (await host.eval(`return await window.__iron.save()`)) === saved, "canonical reload");
  assert.ok(!saved.includes(originalPng), "PNG leaked into saved document");
  const reloaded = assertCrop(await readPlane(host, planeId), RIGHT_HALF, "after reload");
  assert.equal(reloaded.png, originalPng, "reload mutated original png");
  const reloadedCapture = await captureCamera(host, setup.cameraId);
  assertRightHalfPixels(reloadedCapture, "reloaded capture");

  // 8. Reset crop back to full bounds; verify original uncropped two-color image renders again.
  const reply = await host.eval(`return await __iron.call("author", ["reset_crop", JSON.stringify({node:"${planeId}"})]);`) as any;
  assert.ok(reply.ok, JSON.stringify(reply));
  const reset = assertCrop(await readPlane(host, planeId), FULL_CROP, "after reset");
  assert.equal(reset.png, originalPng, "reset mutated original png");
  const resetCapture = await captureCamera(host, setup.cameraId);
  assertFullPixels(resetCapture, "reset capture");

  assert.deepEqual(host.takeLogs().errors, []);
  // Store a second PNG without ever displaying it in this profile. Both
  // branches must travel with the file, while the view requests only one.
  const { day, night } = await host.eval(`
    const { OpfsScopeStorage } = await import('/Ironfell/src-ui/runtime/scope_storage.ts');
    const canvas = document.createElement('canvas');
    canvas.width = ${IMG_W}; canvas.height = ${IMG_H};
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#0000ff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    const png = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
    const night = await new OpfsScopeStorage().putAsset(__iron.scope().current.id, new Uint8Array(await png.arrayBuffer()));
    const day = (await __iron.call('leaf_json', [['${planeId}'], 'mesh.image']))['${planeId}'];
    return { day, night };
  `) as { day: string; night: string };
  const toggle = await runSdk(host, `
    const tx = await iron.tx();
    const mode = tx.createParam('${setup.sceneId}', 'night', 0);
    const choice = tx.createCodeModel('${setup.sceneId}', { name: 'lighting', inputs: { mode },
      source: 'function run(inputs) { return { data: { night: inputs.mode }, scene: [] }; }' });
    const made = await tx.commit('daylight');
    if (!made.ok) throw Error(JSON.stringify(made));
    const bind = await iron.tx();
    bind.set(choice.id, { 'query.debounce': 0.2 });
    bind.set('${planeId}', { 'mesh.image': { formula: "get(get(" + choice.id + ".query.value, 'data', record()), 'night', 0) > 0 ? asset('${night}') : asset('${day}')" } });
    const bound = await bind.commit('two images');
    if (!bound.ok) throw Error(JSON.stringify(bound));
    return { mode: mode.id, model: choice.id };`);
  assert.deepEqual(await host.eval(`return __iron.call('image_demand', ['${setup.cameraId}'])`), [day]);
  const verifyCopy = async (target: PageHost) => {
    const manifest = await target.eval(`return __iron.call('image_assets', [await __iron.save()])`);
    assert.deepEqual(manifest, [day, night].sort());
    await waitFor(target, async () => target.eval(`return (await __iron.call('settled', [['${toggle.model}']])).done`), 'model publication');
    await waitFor(target, async () => (await target.eval(`return __iron.call('image_demand', ['${setup.cameraId}'])`) as string[]).includes(day), 'day model answer');
    assert.equal((await readPlane(target, planeId))?.png, originalPng);
  };
  const switchImage = async (target: PageHost) => {
    const r = await runSdk(target, `const tx = await iron.tx(); tx.setParam('${toggle.mode}', 1); return await tx.commit('night');`);
    assert.ok(r.ok && !r.timedOut && r.codeModels.some((m: any) => m.id === toggle.model), JSON.stringify(r));
    assert.deepEqual(await target.eval(`return __iron.call('image_demand', ['${setup.cameraId}'])`), [night]);
    const pixels = await captureCamera(target, setup.cameraId);
    assert.ok(pixels.red === 0 && pixels.blue > 5000, JSON.stringify(pixels));
  };
  // The file must work without access to the exporting profile or the relay.
  await host.page.locator('[data-scope-menu]').click();
  const download = host.page.waitForEvent('download', { timeout: 8000 });
  await host.page.locator('[data-action="export"]').click();
  const path = await (await download).path();
  assert.ok(path);
  const offline = await PageHost.launch();
  try {
    await offline.page.route('**/pair', route => route.fulfill({ status: 200, json: {} }));
    await offline.goto(URL, "window.__iron?.code");
    await offline.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
    const before = await offline.eval('return __iron.scope().current.id');
    await offline.page.locator('[data-scope-menu]').click();
    await offline.page.locator('input[accept=".json,application/json"]').setInputFiles(path);
    await offline.page.waitForFunction('window.__iron.scope().current.id !== ' + JSON.stringify(before), null, { timeout: 8000 });
    await verifyCopy(offline);
    assertFullPixels(await captureCamera(offline, setup.cameraId), "portable copy");
    await switchImage(offline);
    console.log("PASS: delayed model selects the inactive asset in a clean profile");
    assert.deepEqual(offline.takeLogs().errors, []);
    console.log("PASS: portable file restores original PNG and pixels in a clean profile");
  } finally { await offline.close(); }
  if (process.env.IRON_TEST_RELAY) {
    // An interrupted asset PUT must leave no visible document.
    const room = await host.eval(`
      const remote = __iron.scopes.remote();
      const send = window.fetch;
      try {
        window.fetch = (path, init) => String(path).includes('/assets/') && init?.method === 'PUT'
          ? Promise.resolve(new Response(null, { status: 503 })) : send(path, init);
        await remote.publish();
        throw Error("expected an interrupted upload");
      } catch (e) {
        if (!String(e).includes("asset upload failed")) throw e;
      } finally { window.fetch = send; }
      const id = __iron.scope().current.id;
      if ((await send('/api/scopes/' + id)).status !== 404) throw Error("partial scope visible");
      await remote.publish();
      return await remote.publish();
    `) as { id: string };
    const fresh = await PageHost.launch();
    try {
      await fresh.page.route('**/pair', route => route.fulfill({ status: 200, json: {} }));
      await fresh.goto(URL, "window.__iron?.code");
      await fresh.page.waitForFunction('!!window.__documentOpened && !!window.__iron.scope().current');
      await fresh.eval(`return await __iron.scopes.remote().openCopy("${room.id}")`);
      await verifyCopy(fresh);
      assertFullPixels(await captureCamera(fresh, setup.cameraId), "remote copy");
      await switchImage(fresh);
      assert.deepEqual(fresh.takeLogs().errors, []);
      assert.deepEqual(host.takeLogs().errors, ["Failed to load resource: the server responded with a status of 404 (Not Found)", "Failed to load resource: the server responded with a status of 409 (Conflict)"]);
      console.log("PASS: interrupted image publication resumes and renders in a fresh browser");
    } finally { await fresh.close(); }
  }

  await host.eval("return __iron.scopes.duplicate()");
  await switchImage(host);
  const { errors } = host.takeLogs();
  assert.equal(errors.length, 0, `console/page errors: ${JSON.stringify(errors)}`);
  console.log(
    `PASS: image plane import, capture, crop, undo, redo, reload, reset (` +
    `initial=${JSON.stringify(initialCapture)}, cropped=${JSON.stringify(croppedCapture)}, ` +
    `undone=${JSON.stringify(undoneCapture)}, redone=${JSON.stringify(redoneCapture)}, ` +
    `reloaded=${JSON.stringify(reloadedCapture)}, reset=${JSON.stringify(resetCapture)})`,
  );
} finally {
  await host.close().catch(() => {});
}
