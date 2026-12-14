#!/usr/bin/env bun
/**
 * Real WebGL2 Chrome regression for Integration Recovery 4A-1 & 4A-2:
 *   - 4A-1: delayed local mock chat (no external providers) across an equal-version
 *           scope A -> B switch; B (and A) remain unchanged, chat UI isolates turns
 *           and recovers for a live edit on B, and delayed __iron.ask rejects across
 *           an equal-version C -> D switch.
 *   - 4A-2: same-scope, same-version reinstall with pending preview, pending HTTP
 *           model query, stateful code_model, pending SDK wait, and hydrated 3D
 *           image-plane texture bookkeeping + WebGL2 pixel replay.
 */
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { once } from 'node:events';
import { PageHost } from './page-host';
import { decodePng, type PngImage } from './png';
import { createAgentBridge } from '../../../../scripts/agent-bridge/server';
import type { Runtime } from '../../../../scripts/agent-bridge/runtimes';

const IRON_URL = process.env.IRON_URL ?? 'http://127.0.0.1:5199/Ironfell/?gfx=webgl2&new=empty&showcase=0';
const ORIGIN = new URL(IRON_URL).origin;
const KNOWN_BOOT_ERR = /ERR_CONNECTION_REFUSED/;
const IMG_W = 160;
const IMG_H = 120;

type ModelImage = { name: string; mediaType: string; data: string };
type PixelCounts = { w: number; h: number; red: number; blue: number; redX: number; blueX: number };
type Identity = { version: number; instance: string; scope: string | null };

function deferred<T = void>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

function abortPromise(signal: AbortSignal): Promise<'aborted'> {
  if (signal.aborted) return Promise.resolve('aborted');
  return new Promise(resolve => signal.addEventListener('abort', () => resolve('aborted'), { once: true }));
}

function countRedBlue(img: PngImage): PixelCounts {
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

function assertRedBluePixels(pixels: PixelCounts, label: string) {
  assert.ok(pixels.red > 500 && pixels.blue > 500, `${label}: expected red and blue pixels: ${JSON.stringify(pixels)}`);
  assert.ok(pixels.redX < pixels.blueX, `${label}: expected red left of blue: ${JSON.stringify(pixels)}`);
}

const waitFrames = (host: PageHost, n = 6) => host.eval(`
  return await new Promise((resolve) => {
    let left = ${n};
    const tick = () => (--left <= 0 ? resolve(true) : requestAnimationFrame(tick));
    requestAnimationFrame(tick);
  });
`);

async function waitFor<T>(host: PageHost, fn: () => Promise<T | false | null | undefined>, label: string, timeoutMs = 15_000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const value = await fn();
    if (value) return value;
    assert.ok(Date.now() < deadline, `timed out waiting for ${label} (errors=${JSON.stringify(host.errors)})`);
    await host.page.waitForTimeout(30);
  }
}

const runSdk = async (host: PageHost, script: string): Promise<{ returned: any; images?: ModelImage[] }> => {
  const res = (await host.eval(`return await window.__iron.code.run(${JSON.stringify(script)})`)) as any;
  assert.ok(res?.ok, res?.error ?? JSON.stringify(res));
  return { returned: res.returned, images: res.images };
};

const identity = (host: PageHost) => host.eval(`return await window.__iron.command({ op: 'version' })`) as Promise<Identity>;

async function captureCameraPixels(host: PageHost, cameraId: string): Promise<PixelCounts> {
  await waitFrames(host, 6);
  const img = (await host.eval(`return await window.__iron.code.capture(${JSON.stringify(cameraId)})`)) as ModelImage;
  assert.ok(img && img.mediaType === 'image/png' && typeof img.data === 'string' && img.data.length > 0, `unexpected capture: ${JSON.stringify(img)}`);
  return countRedBlue(decodePng(Buffer.from(img.data, 'base64')));
}

async function openModelPanel(host: PageHost) {
  const box = host.page.getByRole('textbox', { name: 'Agent instruction' });
  if (!(await box.isVisible().catch(() => false))) {
    await host.page.getByRole('button', { name: 'Model (the agent)', exact: true }).first().click();
    await box.waitFor({ timeout: 10_000 });
  }
  return box;
}

// ---- Local mock agent bridge (4A-1, no external providers) --------------------
const bridgeToken = randomBytes(24).toString('hex');
const uiTurn = { entered: deferred<void>(), release: deferred<void>(), finished: deferred<void>(), aborted: false, calls: 0 };
const askTurn = { entered: deferred<void>(), release: deferred<void>(), finished: deferred<void>(), aborted: false, calls: 0 };
let liveChatCalls = 0;

const mockChatRuntime: Runtime = async (request, signal, onEvent) => {
  const text = request.messages.map(m => m.content).join('\n');
  const target = text.match(/TARGET (#\w+)/)?.[1] ?? '#1';

  if (text.includes('delayed-chat-switch-ui')) {
    uiTurn.calls++;
    try {
      onEvent?.({ type: 'reasoning', delta: 'Planning delayed edit on A.' });
      uiTurn.entered.resolve();
      const outcome = await Promise.race([uiTurn.release.promise.then(() => 'released' as const), abortPromise(signal)]);
      if (outcome === 'aborted' || signal.aborted) {
        uiTurn.aborted = true;
        throw new Error('aborted');
      }
      return {
        text: `Creating rect.\n<edit><rect in="${target}" id="$stale" name="stale-chat-ui-rect" x="30" y="30" w="100" h="60" color="#ff2200"/></edit>`,
      };
    } finally {
      uiTurn.finished.resolve();
    }
  }

  if (text.includes('delayed-chat-switch-ask')) {
    askTurn.calls++;
    try {
      onEvent?.({ type: 'reasoning', delta: 'Planning delayed edit on C.' });
      askTurn.entered.resolve();
      const outcome = await Promise.race([askTurn.release.promise.then(() => 'released' as const), abortPromise(signal)]);
      if (outcome === 'aborted' || signal.aborted) {
        askTurn.aborted = true;
        throw new Error('aborted');
      }
      return {
        text: `Creating delayed rect.\n<edit><rect in="${target}" id="$stale2" name="stale-chat-ask-rect" x="30" y="30" w="100" h="60" color="#ff2200"/></edit>`,
      };
    } finally {
      askTurn.finished.resolve();
    }
  }

  if (text.includes('live-chat-b-edit')) {
    liveChatCalls++;
    onEvent?.({ type: 'reasoning', delta: 'Editing scope B.' });
    return {
      text: `Added live rect.\n<edit><rect in="${target}" id="$live" name="live-chat-b-rect" x="60" y="60" w="110" h="70" color="#22aa55"/></edit>`,
    };
  }

  return { text: 'No-op mock reply.' };
};

const bridge = createAgentBridge({
  token: bridgeToken,
  origins: [ORIGIN],
  runtimes: { codex: mockChatRuntime, claude: mockChatRuntime },
  models: {
    codex: async () => [{ id: 'mock-local', label: 'Mock Local', default: true }],
    claude: async () => [{ id: 'mock-local', label: 'Mock Local', default: true }],
  },
  allowPairing: true,
  timeoutMs: 15_000,
});
bridge.server.listen(0, '127.0.0.1');
await once(bridge.server, 'listening');
const bridgePort = (bridge.server.address() as { port: number }).port;
const bridgeEndpoint = `http://127.0.0.1:${bridgePort}`;

// ---- Local mock HTTP model server (4A-2, pending HTTP query work) -----------
const corsHeaders = {
  'access-control-allow-origin': '*',
  'access-control-allow-headers': 'content-type',
  'access-control-allow-methods': 'POST, OPTIONS',
  'cross-origin-resource-policy': 'cross-origin',
};
let modelCalls = 0;
let firstModelAborted = false;
const firstModelEntered = deferred<void>();
const releaseFirstModel = deferred<void>();
const reloadedModelEntered = deferred<void>();

const modelServer = Bun.serve({
  hostname: '127.0.0.1',
  port: 0,
  async fetch(req) {
    if (req.method === 'OPTIONS') return new Response(null, { status: 204, headers: corsHeaders });
    const url = new URL(req.url);
    if (url.pathname !== '/model') return new Response('not found', { status: 404, headers: corsHeaders });
    await req.json().catch(() => ({}));
    const call = ++modelCalls;
    if (call === 1) {
      firstModelEntered.resolve();
      const outcome = await Promise.race([
        releaseFirstModel.promise.then(() => 'released' as const),
        abortPromise(req.signal),
      ]);
      if (outcome === 'aborted' || req.signal.aborted) {
        firstModelAborted = true;
        return new Response('aborted', { status: 499, headers: corsHeaders });
      }
      return Response.json({ tag: 'stale-before-reload', call }, { headers: corsHeaders });
    }
    reloadedModelEntered.resolve();
    return Response.json({ tag: 'fresh-after-reload', call }, { headers: corsHeaders });
  },
});
const modelEndpoint = `http://127.0.0.1:${modelServer.port}/model`;

const host = await PageHost.launch({ size: process.env.SIZE ?? '1400x900@1' });
try {
  // Record wire-level `image_asset` commands and worker spawns so we can prove:
  //   1. ImageAssetLoader clears `supplied` bookkeeping and re-hydrates on reload.
  //   2. `tx.preview(...)` has actually spawned its detached preview worker before reload.
  await host.page.addInitScript(() => {
    const calls: string[] = [];
    (window as any).__imageAssetCalls = calls;
    (window as any).__workerSpawns = 0;
    const OrigWorker = window.Worker;
    window.Worker = new Proxy(OrigWorker, {
      construct(target, args, newTarget) {
        (window as any).__workerSpawns++;
        return Reflect.construct(target, args, newTarget);
      },
    });
    const orig = Worker.prototype.postMessage;
    Worker.prototype.postMessage = function (this: Worker, message: any, ...rest: any[]) {
      if (message && message.ty === 'documentCall' && message.fn === 'image_asset' && Array.isArray(message.args)) {
        calls.push(String(message.args[0]));
      }
      return orig.apply(this, [message, ...rest]);
    };
  });

  await host.page.route('http://127.0.0.1:4318/**', route => route.fulfill({ json: {} }));
  await host.goto(IRON_URL, 'window.__iron?.code');
  await host.page.waitForSelector('.loading', { state: 'detached', timeout: 60_000 }).catch(() => {});
  await host.page.waitForFunction(() => (globalThis as any).__documentOpened !== undefined, null, { timeout: 60_000 });
  const unexpectedBoot = host.takeLogs().errors.filter(e => !KNOWN_BOOT_ERR.test(e));
  assert.deepEqual(unexpectedBoot, [], `unexpected boot errors: ${JSON.stringify(unexpectedBoot)}`);

  // =========================================================================
  // PART 1 (4A-1): Delayed local mock chat across equal-version A -> B switch
  // =========================================================================
  const prompt = await openModelPanel(host);
  await host.eval(`
    window.__iron.configureAgent({
      provider: 'codex',
      endpoint: ${JSON.stringify(bridgeEndpoint)},
      token: ${JSON.stringify(bridgeToken)},
    });
    return window.__iron.agentState();
  `);

  const scopeA = await identity(host);
  assert.ok(scopeA.scope, `expected persistent scope A: ${JSON.stringify(scopeA)}`);
  const mainA = (await runSdk(host, `return (await iron.index()).compositions.find(c => c.dims === '2d').id;`)).returned as string;
  assert.ok(mainA?.startsWith('#'), `expected 2D composition on A: ${JSON.stringify(mainA)}`);

  // 1A: Submit via the real Chat UI on scope A, hold mock completion, switch to equal-version B.
  await prompt.fill(`delayed-chat-switch-ui TARGET ${mainA}`);
  await prompt.press('Enter');

  await Promise.race([
    uiTurn.entered.promise,
    new Promise((_, rej) => setTimeout(() => rej(new Error('timed out waiting for delayed mock chat to start')), 15_000)),
  ]);
  await host.page.locator('.chat-turn[data-status="running"]').waitFor({ timeout: 5_000 });

  // Switch to a brand-new empty scope B with the EXACT same version as A.
  await host.eval(`await window.__iron.scopes.create('empty', 'B-4A1'); return true;`);
  const scopeB = await identity(host);
  assert.ok(scopeB.scope && scopeB.scope !== scopeA.scope, `expected distinct scope B: A=${JSON.stringify(scopeA)} B=${JSON.stringify(scopeB)}`);
  assert.equal(scopeB.version, scopeA.version, `expected equal-version switch A/B: A=${JSON.stringify(scopeA)} B=${JSON.stringify(scopeB)}`);
  assert.notEqual(scopeB.instance, scopeA.instance, 'expected fresh instance on B');
  const saveB = (await host.eval(`return await window.__iron.save()`)) as string;

  // Release the mock bridge (if still waiting) and wait for the server-side handler to finish.
  uiTurn.release.resolve();
  await Promise.race([
    uiTurn.finished.promise,
    new Promise((_, rej) => setTimeout(() => rej(new Error('timed out waiting for delayed mock chat handler to settle')), 10_000)),
  ]);
  await waitFrames(host, 6);

  const afterB = await identity(host);
  assert.deepEqual(afterB, scopeB, 'delayed chat write must not alter scope B identity/version');
  assert.equal(await host.eval(`return await window.__iron.save()`), saveB, 'delayed chat write must not alter scope B document');
  const staleInB = (await runSdk(host, `return await iron.find({ name: 'stale-chat-ui-rect' });`)).returned as unknown[];
  assert.equal(staleInB.length, 0, `stale chat rect leaked into B: ${JSON.stringify(staleInB)}`);
  await openModelPanel(host);
  assert.equal(await host.page.locator('.chat-turn').count(), 0, 'scope A turn leaked into scope B chat panel');

  // Reopen A and verify A was not mutated either.
  await host.eval(`await window.__iron.scopes.open(${JSON.stringify(scopeA.scope)}); return true;`);
  const reopenedA = await identity(host);
  assert.equal(reopenedA.scope, scopeA.scope);
  assert.equal(reopenedA.version, scopeA.version, 'scope A version changed after aborted delayed chat');
  const staleInA = (await runSdk(host, `return await iron.find({ name: 'stale-chat-ui-rect' });`)).returned as unknown[];
  assert.equal(staleInA.length, 0, `stale chat rect unexpectedly landed in A: ${JSON.stringify(staleInA)}`);

  // Return to B and verify real Chat UI still works cleanly on B (proving asking state cleared).
  await host.eval(`await window.__iron.scopes.open(${JSON.stringify(scopeB.scope)}); return true;`);
  const promptB = await openModelPanel(host);
  const mainB = (await runSdk(host, `return (await iron.index()).compositions.find(c => c.dims === '2d').id;`)).returned as string;
  await promptB.fill(`live-chat-b-edit TARGET ${mainB}`);
  await promptB.press('Enter');
  const liveTurnState = await waitFor(host, async () => {
    const turns = await host.page.locator('.chat-turn').evaluateAll(els =>
      els.map(el => ({ status: el.getAttribute('data-status'), text: el.textContent?.trim() ?? '' })),
    );
    const done = turns.find(t => t.status && t.status !== 'running');
    return done ? turns : false;
  }, 'live chat turn on B to finish');
  assert.equal(
    liveTurnState[liveTurnState.length - 1]?.status,
    'completed',
    `live chat turn on B did not complete: ${JSON.stringify({ liveTurnState, liveChatCalls, errors: host.errors, logs: host.logs.slice(-20) })}`,
  );
  const liveInB = (await runSdk(host, `return await iron.find({ name: 'live-chat-b-rect' });`)).returned as unknown[];
  assert.equal(liveInB.length, 1, `expected live chat edit to create rect in B: ${JSON.stringify(liveInB)}`);
  assert.equal(liveChatCalls, 1);

  // 1B: Direct __iron.ask held across an equal-version C -> D switch; must reject/abort and leave D & C untouched.
  await host.eval(`await window.__iron.scopes.create('empty', 'C-4A1'); return true;`);
  const scopeC = await identity(host);
  const mainC = (await runSdk(host, `return (await iron.index()).compositions.find(c => c.dims === '2d').id;`)).returned as string;
  await host.eval(`
    window.__delayedAsk = window.__iron.ask(${JSON.stringify(`delayed-chat-switch-ask TARGET ${mainC}`)})
      .then(v => ({ ok: true, value: v }), e => ({ ok: false, error: String(e) }));
    return true;
  `);
  await Promise.race([
    askTurn.entered.promise,
    new Promise((_, rej) => setTimeout(() => rej(new Error('timed out waiting for delayed __iron.ask to start')), 15_000)),
  ]);
  // Switch to equal-version D while mock bridge is still holding the completion, then release.
  await host.eval(`await window.__iron.scopes.create('empty', 'D-4A1'); return true;`);
  const scopeD = await identity(host);
  assert.ok(scopeD.scope && scopeD.scope !== scopeC.scope);
  assert.equal(scopeD.version, scopeC.version, 'expected equal-version switch C/D');
  const saveD = (await host.eval(`return await window.__iron.save()`)) as string;
  askTurn.release.resolve();
  const askOutcome = (await host.eval(`return await window.__delayedAsk;`)) as any;
  await Promise.race([
    askTurn.finished.promise,
    new Promise((_, rej) => setTimeout(() => rej(new Error('timed out waiting for delayed __iron.ask handler to settle')), 10_000)),
  ]);
  await waitFrames(host, 4);
  assert.ok(!askOutcome.ok || askOutcome.value?.ok === false, `delayed __iron.ask unexpectedly succeeded across C->D switch: ${JSON.stringify(askOutcome)}`);
  assert.deepEqual(await identity(host), scopeD, 'scope D identity changed after delayed __iron.ask');
  assert.equal(await host.eval(`return await window.__iron.save()`), saveD, 'scope D save changed after delayed __iron.ask');
  const staleInD = (await runSdk(host, `return await iron.find({ name: 'stale-chat-ask-rect' });`)).returned as unknown[];
  assert.equal(staleInD.length, 0, `delayed __iron.ask leaked rect into D: ${JSON.stringify(staleInD)}`);
  console.log(`PASS 4A-1: delayed local mock chat rejected across equal-version switches (uiAborted=${uiTurn.aborted}, askAborted=${askTurn.aborted}); B/D untouched and live chat recovered`);

  // =========================================================================
  // PART 2 (4A-2): Same-scope, same-version reload with pending preview,
  //                pending model work, stateful code_model & hydrated texture
  // =========================================================================
  await host.eval(`await window.__iron.scopes.create('empty', 'Reinstall-4A2'); return true;`);
  const mainId = (await runSdk(host, `return (await iron.index()).compositions.find(c => c.dims === '2d').id;`)).returned as string;

  // 2.1 Create 3D composition + camera + 2D embed so both main and Image3D stay observed.
  const sceneSetup = (await runSdk(host, `
    const tx = await iron.tx();
    const scene = tx.createComposition('Image3D', '3d');
    const cam = tx.camera(scene, { name: 'Front', position: [0, 0, 5], fov: 0.8, aspect: 4 / 3 });
    tx.embed(${JSON.stringify(mainId)}, scene, { name: 'Embed3D', x: 20, y: 80, width: 320, height: 240, camera: cam });
    const r = await tx.commit('setup 3d image scene');
    if (!r.ok) throw Error(JSON.stringify(r));
    return { sceneId: scene.id, cameraId: cam.id };
  `)).returned as { sceneId: string; cameraId: string };

  // Switch viewer to Image3D to import a real two-color (red left, blue right) PNG image plane.
  await host.page.locator('[data-comp-pick]').click({ timeout: 5_000 });
  await host.page.getByRole('menuitem', { name: /Image3D/ }).click({ timeout: 5_000 });
  await host.page.locator('[data-action="import-image"]').waitFor({ timeout: 5_000 });
  await host.eval(`
    const canvas = document.createElement('canvas');
    canvas.width = ${IMG_W};
    canvas.height = ${IMG_H};
    const ctx = canvas.getContext('2d');
    if (!ctx) throw new Error('2d canvas context unavailable');
    ctx.fillStyle = '#ff0000';
    ctx.fillRect(0, 0, ${IMG_W / 2}, ${IMG_H});
    ctx.fillStyle = '#0000ff';
    ctx.fillRect(${IMG_W / 2}, 0, ${IMG_W / 2}, ${IMG_H});
    const blob = await new Promise((resolve, reject) =>
      canvas.toBlob(b => (b ? resolve(b) : reject(new Error('toBlob failed'))), 'image/png'),
    );
    const file = new File([blob], 'reinstall-two-color.png', { type: 'image/png' });
    const dt = new DataTransfer();
    dt.items.add(file);
    const picker = document.querySelector('[data-import-image-input]');
    picker.files = dt.files;
    picker.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  `);
  const planeId = await waitFor(host, () => host.eval(`return window.__iron.selection()[0]`) as Promise<string>, 'image plane selection');
  assert.ok(planeId.startsWith('#'), `expected imported plane id, got ${JSON.stringify(planeId)}`);

  // Switch viewer back to `main` (which embeds Image3D so both main & Image3D stay live/observed).
  await host.page.locator('[data-comp-pick]').click({ timeout: 5_000 });
  await host.page.getByRole('menuitem', { name: /\bmain\b/ }).click({ timeout: 5_000 });
  await waitFrames(host, 6);

  const imageHash = (await host.eval(`
    return (await window.__iron.command({ op: 'leaf_json', nodes: [${JSON.stringify(planeId)}], leaf: 'mesh.image' }))[${JSON.stringify(planeId)}];
  `)) as string;
  assert.match(imageHash, /^[0-9a-f]{64}$/, `expected 64-hex image hash, got ${JSON.stringify(imageHash)}`);

  // Verify hydrated 3D texture renders red-left / blue-right BEFORE reload.
  const pixelsBefore = await captureCameraPixels(host, sceneSetup.cameraId);
  assertRedBluePixels(pixelsBefore, 'before same-scope reload');

  // 2.2 Add stateful code_model (`sticky`) whose mutable state is true before reload.
  const sticky = (await runSdk(host, `
    const tx = await iron.tx();
    const flag = tx.createParam(${JSON.stringify(mainId)}, 'flag', 1);
    const model = tx.createCodeModel(${JSON.stringify(mainId)}, {
      name: 'sticky',
      inputs: { flag },
      source: 'defineModel({ state: { seen: false }, run(inputs, ui, state) { state.seen ||= inputs.flag === 1; return { data: { seen: state.seen, flag: inputs.flag }, scene: [] }; } })',
    });
    const c1 = await tx.commit('create sticky model');
    if (!c1.ok) throw Error(JSON.stringify(c1));
    const tx2 = await iron.tx();
    tx2.setParam(flag.id, 0);
    const c2 = await tx2.commit('turn flag off');
    if (!c2.ok) throw Error(JSON.stringify(c2));
    return { id: model.id, data: (await iron.get(model.id)).data };
  `)).returned as { id: string; data: { seen: boolean; flag: number } };
  assert.deepEqual(sticky.data, { seen: true, flag: 0 }, 'sticky model should retain state across ordinary edit');

  // 2.3 Add pending HTTP query model pointing at our local mock server and wait for request #1 to enter.
  const queryEdit = (await host.eval(`
    return await window.__iron.edit(${JSON.stringify(
      `<edit><query in="${mainId}" id="$q" name="slowModel" query.model="${modelEndpoint}" query.input="{= record(k: 1)}" query.initial="{= record(tag: 'init')}"/><text in="${mainId}" id="$qst" name="qst" x="40" y="20" fill.color="#111111ff" font.size="18" content="{= $q.query.status + ':' + get($q.query.value, 'tag')}"/></edit>`,
    )}, 'add pending http model');
  `)) as any;
  assert.ok(queryEdit?.ok, `failed to create HTTP query node: ${JSON.stringify(queryEdit)}`);

  await Promise.race([
    firstModelEntered.promise,
    new Promise((_, rej) => setTimeout(() => rej(new Error('timed out waiting for HTTP model request #1')), 15_000)),
  ]);
  assert.equal(modelCalls, 1, 'expected exactly one in-flight HTTP model request before reload');

  // Flush scope storage, snapshot current document, and record pre-reload identity & image_asset count.
  await host.eval(`await window.__iron.flush(); return true;`);
  const preReload = await host.eval(`
    const before = await window.__iron.command({ op: 'version' });
    const settledBefore = await window.__iron.command({ op: 'settled', nodes: [${JSON.stringify(sticky.id)}] });
    const snapshot = await window.__iron.save();
    const imageCallsBefore = window.__imageAssetCalls.filter(h => h === ${JSON.stringify(imageHash)}).length;
    return { before, settledSeq: settledBefore.seq, snapshot, imageCallsBefore };
  `) as { before: Identity; settledSeq: number; snapshot: string; imageCallsBefore: number };
  assert.ok(preReload.imageCallsBefore >= 1, `expected image_asset call before reload: ${JSON.stringify(preReload)}`);

  // 2.4 Start a pending tx.preview(...) AND a pending SDK wait, then trigger same-scope, same-version reload.
  const reloadResult = await host.eval(`
    const before = ${JSON.stringify(preReload.before)};
    const snapshot = ${JSON.stringify(preReload.snapshot)};
    const mainId = ${JSON.stringify(mainId)};

    let releaseWait, waitReady;
    globalThis.__waitGate = new Promise(r => { releaseWait = r; });
    const waitStarted = new Promise(r => { waitReady = r; });
    globalThis.__waitStarted = waitReady;
    const pendingWait = window.__iron.code.run(
      'const tx = await iron.tx(); tx.createNode(' + JSON.stringify(mainId) + ', "rect", { name: "stale-wait-rect", x: 10, y: 10, width: 40, height: 40, fill: "#ff00ff" }); __waitStarted(); await __waitGate; return await tx.commit("stale wait");'
    );
    await Promise.race([waitStarted, pendingWait.then(r => { throw Error(JSON.stringify(r)); })]);

    let previewReady;
    const previewStarted = new Promise(r => { previewReady = r; });
    globalThis.__previewStarted = previewReady;
    const workersBefore = window.__workerSpawns;
    const pendingPreview = window.__iron.code.run(
      'const tx = await iron.tx(); tx.createNode(' + JSON.stringify(mainId) + ', "rect", { name: "preview-rect", x: 20, y: 20, width: 120, height: 80, fill: "#20c020" }); __previewStarted(); return await tx.preview({ composition: ' + JSON.stringify(mainId) + ', width: 320, height: 240 });'
    );
    await Promise.race([previewStarted, pendingPreview.then(r => { throw Error(JSON.stringify(r)); })]);
    // Wait until runPreview actually spawns its detached preview worker before reloading.
    for (let i = 0; i < 300 && window.__workerSpawns === workersBefore; ++i) {
      await new Promise(r => setTimeout(r, 10));
    }
    const previewWorkerSpawned = window.__workerSpawns > workersBefore;

    // Same-scope, same-version reinstall!
    await window.__iron.load(snapshot);
    let reloaded = await window.__iron.command({ op: 'version' });
    for (let i = 0; i < 120 && reloaded.instance === before.instance; ++i) {
      await new Promise(requestAnimationFrame);
      reloaded = await window.__iron.command({ op: 'version' });
    }
    // Wait one more frame so StateChanged{reset:true} delivers to main thread before releasing waitGate.
    await new Promise(requestAnimationFrame);
    releaseWait();
    const [waitRes, previewRes] = await Promise.all([pendingWait, pendingPreview]);
    return { reloaded, waitRes, previewRes, previewWorkerSpawned };
  `) as { reloaded: Identity; waitRes: any; previewRes: any; previewWorkerSpawned: boolean };

  assert.equal(reloadResult.previewWorkerSpawned, true, 'expected tx.preview to spawn its detached worker before same-scope reload');

  // Assert same scope, same version, fresh instance.
  assert.equal(reloadResult.reloaded.scope, preReload.before.scope, 'scope id must stay identical on same-scope reload');
  assert.equal(reloadResult.reloaded.version, preReload.before.version, 'version must stay identical on same-scope reload');
  assert.notEqual(reloadResult.reloaded.instance, preReload.before.instance, 'instance must change on same-scope reload');

  // Assert pending SDK wait did not survive or mutate reloaded doc.
  assert.ok(!reloadResult.waitRes.ok || reloadResult.waitRes.returned?.ok === false, `pending SDK wait survived reload: ${JSON.stringify(reloadResult.waitRes)}`);
  const waitMsg = String(reloadResult.waitRes.error ?? JSON.stringify(reloadResult.waitRes.returned?.errors ?? ''));
  assert.match(waitMsg, /DocumentReplaced|replaced|changed/i, `unexpected pending SDK wait error: ${waitMsg}`);
  const staleWaitNodes = (await runSdk(host, `return await iron.find({ name: 'stale-wait-rect' });`)).returned as unknown[];
  assert.equal(staleWaitNodes.length, 0, 'pending SDK wait leaked a rect into reloaded document');

  // Assert pending preview was invalidated and attached no stale images.
  assert.ok(!reloadResult.previewRes.ok || reloadResult.previewRes.returned?.ok === false, `pending preview unexpectedly succeeded across same-scope reload: ${JSON.stringify(reloadResult.previewRes)}`);
  const previewMsg = String(reloadResult.previewRes.error ?? JSON.stringify(reloadResult.previewRes.returned?.errors ?? ''));
  assert.match(previewMsg, /DocumentReplaced|replaced|changed|aborted/i, `unexpected pending preview error: ${previewMsg}`);
  assert.equal(reloadResult.previewRes.images, undefined, `pending preview attached stale images: ${JSON.stringify(reloadResult.previewRes.images?.length)}`);

  // Assert pending HTTP model request #1 was aborted, stale payload never applied, and fresh request #2 resolved.
  releaseFirstModel.resolve();
  await Promise.race([
    reloadedModelEntered.promise,
    new Promise((_, rej) => setTimeout(() => rej(new Error('timed out waiting for fresh HTTP model request #2 after reload')), 15_000)),
  ]);
  assert.equal(firstModelAborted, true, 'pre-reload in-flight HTTP model request was not aborted on same-scope reload');

  const queryText = await waitFor(host, async () => {
    const view = (await host.eval(`return await window.__iron.view({ fidelity: 'full', scope: ${JSON.stringify(mainId)} })`)) as string;
    const match = view.match(/name="qst"[^>]*content="([^"]*)"/);
    const value = match?.[1] ?? '';
    assert.ok(!value.includes('stale-before-reload'), `stale pre-reload model answer landed in reloaded doc: ${value}`);
    return value === 'ready:fresh-after-reload' ? value : false;
  }, 'reloaded HTTP query model to settle as ready:fresh-after-reload');
  assert.equal(queryText, 'ready:fresh-after-reload');

  // Assert stateful code_model reset and replayed with fresh state (`seen: false`).
  await waitFor(host, async () => {
    const settled = (await host.eval(`return await window.__iron.command({ op: 'settled', nodes: [${JSON.stringify(sticky.id)}] })`)) as any;
    return settled.done && settled.models.length === 1 && settled.models[0].published > preReload.settledSeq ? settled : false;
  }, 'sticky code_model to replay after same-scope reload');
  const stickyAfter = (await runSdk(host, `return (await iron.get(${JSON.stringify(sticky.id)})).data;`)).returned as { seen: boolean; flag: number };
  assert.deepEqual(stickyAfter, { seen: false, flag: 0 }, `code_model inherited stale mutable state across same-scope reload: ${JSON.stringify(stickyAfter)}`);

  // Assert ImageAssetLoader reset its `supplied` bookkeeping and re-hydrated the image asset.
  const imageCallsAfterLoad = await waitFor(host, async () => {
    const count = (await host.eval(`return window.__imageAssetCalls.filter(h => h === ${JSON.stringify(imageHash)}).length`)) as number;
    return count > preReload.imageCallsBefore ? count : false;
  }, 'image_asset re-hydration after same-scope load(snapshot) (proving old supplied bookkeeping was cleared)');
  assert.ok(imageCallsAfterLoad > preReload.imageCallsBefore);

  // Assert hydrated 3D image plane still renders real WebGL2 red-left / blue-right pixels after reload.
  const pixelsAfterLoad = await captureCameraPixels(host, sceneSetup.cameraId);
  assertRedBluePixels(pixelsAfterLoad, 'after same-scope load(snapshot)');

  // Assert a fresh tx.preview(...) on the reloaded document succeeds and renders the 3D image plane from OPFS.
  const freshPreview = await runSdk(host, `
    const tx = await iron.tx();
    return await tx.preview({ composition: ${JSON.stringify(sceneSetup.cameraId)}, width: 320, height: 240 });
  `);
  assert.ok(freshPreview.returned?.ok, `fresh preview after reload failed: ${JSON.stringify(freshPreview.returned)}`);
  assert.equal(freshPreview.images?.length, 1, 'expected 1 image from fresh 3D preview after reload');
  const previewPixels = countRedBlue(decodePng(Buffer.from(freshPreview.images![0].data, 'base64')));
  assertRedBluePixels(previewPixels, 'fresh 3D tx.preview after same-scope reload');

  // 2.5 Also verify `scope_open` same-scope, same-version reinstall clears image bookkeeping and replays texture cleanly.
  const scopeOpenBefore = await identity(host);
  const imageCallsBeforeScopeOpen = (await host.eval(`return window.__imageAssetCalls.filter(h => h === ${JSON.stringify(imageHash)}).length`)) as number;
  await host.eval(`
    const snapshot = await window.__iron.save();
    await window.__iron.command({ op: 'scope_open', id: ${JSON.stringify(scopeOpenBefore.scope)}, snapshot, log: [], read_only: false });
    let after = await window.__iron.command({ op: 'version' });
    for (let i = 0; i < 120 && after.instance === ${JSON.stringify(scopeOpenBefore.instance)}; ++i) {
      await new Promise(requestAnimationFrame);
      after = await window.__iron.command({ op: 'version' });
    }
    if (after.scope !== ${JSON.stringify(scopeOpenBefore.scope)} || after.version !== ${scopeOpenBefore.version} || after.instance === ${JSON.stringify(scopeOpenBefore.instance)}) {
      throw new Error('scope_open did not produce fresh same-scope same-version instance: ' + JSON.stringify(after));
    }
    return true;
  `);
  const imageCallsAfterScopeOpen = await waitFor(host, async () => {
    const count = (await host.eval(`return window.__imageAssetCalls.filter(h => h === ${JSON.stringify(imageHash)}).length`)) as number;
    return count > imageCallsBeforeScopeOpen ? count : false;
  }, 'image_asset re-hydration after same-scope scope_open reinstall');
  assert.ok(imageCallsAfterScopeOpen > imageCallsBeforeScopeOpen);
  const pixelsAfterScopeOpen = await captureCameraPixels(host, sceneSetup.cameraId);
  assertRedBluePixels(pixelsAfterScopeOpen, 'after same-scope scope_open reinstall');

  // Check zero unexpected console/page errors across the entire run.
  const unexpectedErrors = host.takeLogs().errors.filter(e => !KNOWN_BOOT_ERR.test(e));
  assert.deepEqual(unexpectedErrors, [], `unexpected console/page errors: ${JSON.stringify(unexpectedErrors)}`);

  console.log(
    `PASS 4A-2: same-scope, same-version reinstall reset pending preview, aborted/replayed HTTP model (${modelCalls} calls), reset code_model state, cleared image bookkeeping (${preReload.imageCallsBefore}->${imageCallsAfterLoad}->${imageCallsAfterScopeOpen}), and rendered WebGL2 texture pixels (before=${JSON.stringify(pixelsBefore)}, afterLoad=${JSON.stringify(pixelsAfterLoad)}, preview=${JSON.stringify(previewPixels)}, afterScopeOpen=${JSON.stringify(pixelsAfterScopeOpen)})`,
  );
} finally {
  uiTurn.release.resolve();
  askTurn.release.resolve();
  releaseFirstModel.resolve();
  bridge.stop();
  modelServer.stop(true);
  await host.close().catch(() => {});
}
