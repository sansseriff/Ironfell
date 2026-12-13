import { afterEach, test } from 'bun:test';
import assert from 'node:assert/strict';
import {
  ImageAssetLoader,
  cropImagePlane,
  importImagePlane,
  type ImageAssetCommand,
  type ImageAssetHost,
  type ImageAssetScopes,
} from '../src-ui/runtime/image_plane';
import { encodeBase64 } from '../src-ui/runtime/image_decode';
import { RemoteAssets, type AssetRequest } from '../src-ui/runtime/remote_assets';
import { MemoryScopeStorage, newScopeId } from '../src-ui/runtime/scope_storage';
import type { ScopeState } from '../src-ui/runtime/scopes';

const enc = (s: string) => Array.from(s, c => c.charCodeAt(0));
const u32be = (n: number) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];

function pngBytes(width: number, height: number, tag = 1): Uint8Array<ArrayBuffer> {
  return new Uint8Array([
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a,
    ...u32be(13), ...enc('IHDR'), ...u32be(width), ...u32be(height), 8, 6, 0, 0, 0,
    0, 0, 0, 0, tag,
  ]);
}

async function sha256(bytes: Uint8Array<ArrayBuffer>): Promise<string> {
  let hex = '';
  for (const b of new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))) {
    hex += b.toString(16).padStart(2, '0');
  }
  return hex;
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

const savedGlobals = {
  createImageBitmap: (globalThis as any).createImageBitmap,
  OffscreenCanvas: (globalThis as any).OffscreenCanvas,
};

afterEach(() => {
  (globalThis as any).createImageBitmap = savedGlobals.createImageBitmap;
  (globalThis as any).OffscreenCanvas = savedGlobals.OffscreenCanvas;
});

function installDecodeStub(bytes: Uint8Array<ArrayBuffer>, width = 16, height = 12) {
  (globalThis as any).createImageBitmap = async () => ({ width, height, close() {} });
  (globalThis as any).OffscreenCanvas = class {
    constructor(public width: number, public height: number) {}
    getContext() { return { drawImage() {} }; }
    async convertToBlob() { return new Blob([bytes], { type: 'image/png' }); }
  };
}

function makeLocalScopes(storage: MemoryScopeStorage, scopeId: string, room?: ScopeState['room'], request?: AssetRequest) {
  const state: ScopeState = {
    current: { id: scopeId, name: 'Test', created: 1, modified: 1 },
    readOnly: Boolean(room),
    notice: '',
    storage: 'memory',
    ...(room ? { room } : {}),
  };
  const remoteAssets = new RemoteAssets(storage, request ?? (async () => new Response(null, { status: 404 })));
  let putCalls = 0;
  let getCalls = 0;
  const scopes: ImageAssetScopes = {
    state: () => ({ ...state, current: state.current ? { ...state.current } : null }),
    async putAsset(bytes: Uint8Array) {
      putCalls++;
      if (!state.current) throw new Error('no scope');
      if (state.room) return remoteAssets.upload(state.current.id, bytes);
      return storage.putAsset(state.current.id, bytes);
    },
    async getAsset(hash: string) {
      getCalls++;
      if (!state.current) return null;
      if (state.room) return remoteAssets.read(state.current.id, hash);
      return storage.getAsset(state.current.id, hash);
    },

  };
  return {
    scopes,
    state,
    stats: () => ({ putCalls, getCalls }),
  };
}

function makeFakeEngine() {
  const calls: ImageAssetCommand[] = [];
  const engineAssets = new Map<string, string>();
  const nodes = new Map<string, Record<string, unknown>>();
  let referenced: string[] = [];
  let nextId = 1;
  let generation = 1;
  let documentEpoch = 1;
  let scopes: ImageAssetScopes | null = null;
  let customCommand: ((cmd: ImageAssetCommand) => Promise<any> | undefined) | null = null;

  const host: ImageAssetHost = {
    scopes: () => scopes,
    generation: () => generation,
    documentEpoch: () => documentEpoch,
    async command<T = any>(cmd: ImageAssetCommand): Promise<T> {
      calls.push(cmd);
      if (customCommand) {
        const overridden = customCommand(cmd);
        if (overridden !== undefined) return overridden;
      }
      switch (cmd.op) {
        case 'image_asset':
          engineAssets.set(cmd.hash, cmd.png);
          return { ok: true } as T;
        case 'image_assets':
          return [...referenced] as T;
        case 'import_image_plane': {
          const id = `#img${nextId++}`;
          nodes.set(id, {
            'mesh.asset': 'image',
            'mesh.image': cmd.hash,
            'mesh.crop_left': 0,
            'mesh.crop_top': 0,
            'mesh.crop_right': 1,
            'mesh.crop_bottom': 1,
          });
          referenced = [...referenced, cmd.hash];
          return { ok: true, id, version: nextId } as T;
        }
        case 'crop_image_plane': {
          const leaves = nodes.get(cmd.node);
          assert.ok(leaves, `missing node ${cmd.node}`);
          [leaves['mesh.crop_left'], leaves['mesh.crop_top'], leaves['mesh.crop_right'], leaves['mesh.crop_bottom']] = cmd.bounds;
          return { ok: true } as T;
        }

      }
    },
  };

  return {
    host,
    calls,
    engineAssets,
    nodes,
    setReferenced(hashes: string[]) { referenced = hashes; },
    setScopes(next: ImageAssetScopes | null) { scopes = next; },
    bumpGeneration() { generation++; },
    bumpEpoch() { documentEpoch++; },
    setCustomCommand(fn: ((cmd: ImageAssetCommand) => Promise<any> | undefined) | null) { customCommand = fn; },
  };
}

test('ephemeral demo imports, reads leaves, crops, and re-hydrates across engine restart', async () => {
  const png = pngBytes(32, 24, 7);
  const expectedHash = await sha256(png);
  installDecodeStub(png, 32, 24);

  const engine = makeFakeEngine();
  const loader = new ImageAssetLoader(engine.host);
  const file = new File([png], 'diagram.png', { type: 'image/png' });

  const id = await importImagePlane('#comp3d', file, loader);
  assert.equal(id, '#img1');
  assert.deepEqual(engine.calls.map(c => c.op), ['image_asset', 'import_image_plane']);
  assert.deepEqual(engine.calls[1], { op: 'import_image_plane', composition: '#comp3d', name: 'diagram', hash: expectedHash });
  assert.equal(engine.engineAssets.get(expectedHash), encodeBase64(png));

  await cropImagePlane(id, { left: 0.1, top: 0.2, right: 0.8, bottom: 0.9 }, loader);
  assert.deepEqual(engine.calls.at(-1), { op: 'crop_image_plane', node: id, bounds: [0.1, 0.2, 0.8, 0.9] });

  // Engine restart drops engine memory; ephemeral MemoryScopeStorage re-hydrates on open.
  engine.engineAssets.clear();
  engine.bumpGeneration();
  loader.reset();
  engine.calls.length = 0;
  await loader.sync();
  assert.deepEqual(engine.calls.map(c => c.op), ['image_assets', 'image_asset']);
  assert.equal(engine.engineAssets.get(expectedHash), encodeBase64(png));
});

test('local scope stores via Scopes.putAsset, hydrates via Scopes.getAsset, and skips already-supplied hashes', async () => {
  const storage = new MemoryScopeStorage();
  const scopeId = newScopeId(1000);
  const { scopes, stats } = makeLocalScopes(storage, scopeId);
  const engine = makeFakeEngine();
  engine.setScopes(scopes);
  const loader = new ImageAssetLoader(engine.host);

  const pngA = pngBytes(10, 10, 1);
  const pngB = pngBytes(20, 10, 2);
  const hashA = await sha256(pngA);
  const hashB = await sha256(pngB);
  installDecodeStub(pngA, 10, 10);

  const id = await importImagePlane('#world', new File([pngA], 'a.png'), loader);
  assert.equal(id, '#img1');
  assert.equal(stats().putCalls, 1);
  assert.deepEqual(await storage.getAsset(scopeId, hashA), pngA);

  // Committed edit triggers sync(): hashA is already supplied, so zero extra getAsset/image_asset calls.
  engine.calls.length = 0;
  await loader.sync();
  assert.deepEqual(engine.calls.map(c => c.op), ['image_assets']);
  assert.equal(stats().getCalls, 0);

  // Add hashB (plus duplicate and invalid hash) to simulate reload/paste/edit.
  await storage.putAsset(scopeId, pngB);
  engine.setReferenced([hashA, hashB, hashB, 'not-a-valid-hash']);
  engine.calls.length = 0;
  await loader.sync();
  assert.deepEqual(engine.calls.map(c => c.op), ['image_assets', 'image_asset']);
  assert.equal(stats().getCalls, 1);
  assert.equal(engine.engineAssets.get(hashB), encodeBase64(pngB));

  // Document reset (e.g. reopen scope) clears supplied set and re-hydrates both hashes.
  engine.engineAssets.clear();
  engine.bumpEpoch();
  engine.calls.length = 0;
  loader.reset();
  await loader.sync();
  assert.equal(engine.engineAssets.get(hashA), encodeBase64(pngA));
  assert.equal(engine.engineAssets.get(hashB), encodeBase64(pngB));
});

test('shared room awaits remote.assets.upload before edit and aborts on upload failure', async () => {
  const storage = new MemoryScopeStorage();
  const scopeId = newScopeId(2000);
  const png = pngBytes(16, 16, 9);
  const expectedHash = await sha256(png);
  installDecodeStub(png, 16, 16);

  const events: string[] = [];
  const uploadGate = deferred<Response>();
  const { scopes } = makeLocalScopes(storage, scopeId, 'live', async (path, init) => {
    events.push(`${init?.method} ${path}`);
    return uploadGate.promise;
  });

  const engine = makeFakeEngine();
  engine.setScopes(scopes);
  engine.setCustomCommand(cmd => {
    events.push(`cmd:${cmd.op}`);
    return undefined;
  });
  const loader = new ImageAssetLoader(engine.host);

  const pendingImport = importImagePlane('#world', new File([png], 'shared.png'), loader);
  // Wait for upload PUT to be issued; no engine command may have fired yet.
  await new Promise(resolve => setTimeout(resolve, 10));
  assert.deepEqual(events, [`PUT /api/scopes/${scopeId}/assets/${expectedHash}`]);

  uploadGate.resolve(new Response(null, { status: 204 }));
  const nodeId = await pendingImport;
  assert.equal(nodeId, '#img1');
  assert.deepEqual(events, [
    `PUT /api/scopes/${scopeId}/assets/${expectedHash}`,
    'cmd:image_asset',
    'cmd:import_image_plane',
  ]);

  // Failed upload aborts BEFORE touching the engine or committing an edit.
  const failStorage = new MemoryScopeStorage();
  const failRoom = makeLocalScopes(failStorage, scopeId, 'live', async () => new Response('nope', { status: 503 }));
  const failEngine = makeFakeEngine();
  failEngine.setScopes(failRoom.scopes);
  const failLoader = new ImageAssetLoader(failEngine.host);

  await assert.rejects(
    () => importImagePlane('#world', new File([png], 'fail.png'), failLoader),
    /HTTP 503/,
  );
  assert.deepEqual(failEngine.calls, []);
});

test('shared room hydrates peers via remote.assets.read, rejects tampered bytes, and retries cleanly', async () => {
  const storage = new MemoryScopeStorage();
  const scopeId = newScopeId(3000);
  const png = pngBytes(12, 8, 42);
  const hash = await sha256(png);

  let mode: 'tampered' | 'valid' = 'tampered';
  let getCount = 0;
  const { scopes } = makeLocalScopes(storage, scopeId, 'live', async (path, init) => {
    if (init?.method === 'GET' && path === `/api/scopes/${scopeId}/assets/${hash}`) {
      getCount++;
      return new Response(mode === 'tampered' ? pngBytes(12, 8, 99) : png, { status: 200 });
    }
    return new Response(null, { status: 404 });
  });

  const engine = makeFakeEngine();
  engine.setScopes(scopes);
  engine.setReferenced([hash]);
  const loader = new ImageAssetLoader(engine.host);

  // Tampered server response fails SHA-256 verification and never reaches the engine.
  await loader.sync();
  assert.equal(getCount, 1);
  assert.equal(engine.engineAssets.has(hash), false);
  assert.equal(await storage.getAsset(scopeId, hash), null);

  // Once the server serves valid bytes, a subsequent sync hydrates and caches locally.
  mode = 'valid';
  await loader.sync();
  assert.equal(getCount, 2);
  assert.equal(engine.engineAssets.get(hash), encodeBase64(png));
  assert.deepEqual(await storage.getAsset(scopeId, hash), png);

  assert.deepEqual(await loader.read(hash), png);
  assert.equal(getCount, 2);
});

test('import aborts if document or scope changes mid-upload, and reset cancels stale hydration', async () => {
  const storage = new MemoryScopeStorage();
  const scopeA = newScopeId(4000);
  const scopeB = newScopeId(5000);
  const png = pngBytes(8, 8, 5);
  const hash = await sha256(png);
  installDecodeStub(png, 8, 8);

  const gate = deferred<Response>();
  const { scopes, state } = makeLocalScopes(storage, scopeA, 'live', async () => gate.promise);
  const engine = makeFakeEngine();
  engine.setScopes(scopes);
  const loader = new ImageAssetLoader(engine.host);

  const importTask = importImagePlane('#world', new File([png], 'race.png'), loader);
  await new Promise(resolve => setTimeout(resolve, 10));
  // User switches to scopeB while PUT is in flight.
  state.current = { id: scopeB, name: 'B', created: 2, modified: 2 };
  delete state.room;
  engine.bumpEpoch();
  loader.reset();
  gate.resolve(new Response(null, { status: 204 }));

  await assert.rejects(importTask, /The document changed while opening the image/);
  assert.deepEqual(engine.calls, []);

  // Stale hydration from scopeA must not supply image_asset after reset to scopeB.
  const readGate = deferred<Response>();
  const roomA = makeLocalScopes(new MemoryScopeStorage(), scopeA, 'live', async () => readGate.promise);
  const engine2 = makeFakeEngine();
  engine2.setScopes(roomA.scopes);
  engine2.setReferenced([hash]);
  const loader2 = new ImageAssetLoader(engine2.host);

  const syncTask = loader2.sync();
  await new Promise(resolve => setTimeout(resolve, 10));
  engine2.bumpEpoch();
  loader2.reset();
  readGate.resolve(new Response(png, { status: 200 }));
  await syncTask;

  assert.equal(engine2.engineAssets.size, 0);
  assert.deepEqual(engine2.calls.map(c => c.op), ['image_assets']);
});

test('hydration caps concurrent loads and coalesces overlapping sync calls', async () => {
  const storage = new MemoryScopeStorage();
  const scopeId = newScopeId(6000);
  const hashes: string[] = [];
  const payloads = new Map<string, Uint8Array<ArrayBuffer>>();
  for (let i = 0; i < 9; i++) {
    const bytes = pngBytes(4, 4, i + 1);
    const hash = await sha256(bytes);
    hashes.push(hash);
    payloads.set(hash, bytes);
  }

  let inFlight = 0;
  let peak = 0;
  const { scopes } = makeLocalScopes(storage, scopeId, 'live', async (path) => {
    const hash = path.split('/').pop()!;
    inFlight++;
    peak = Math.max(peak, inFlight);
    await new Promise(resolve => setTimeout(resolve, 15));
    inFlight--;
    return new Response(payloads.get(hash)!, { status: 200 });
  });

  const engine = makeFakeEngine();
  engine.setScopes(scopes);
  engine.setReferenced(hashes);
  const loader = new ImageAssetLoader(engine.host);

  // Fire several overlapping sync() calls at once.
  await Promise.all([loader.sync(), loader.sync(), loader.sync()]);

  assert.ok(peak <= 4, `expected bounded concurrency <= 4, saw ${peak}`);
  assert.equal(engine.engineAssets.size, 9);
  const listCalls = engine.calls.filter(c => c.op === 'image_assets').length;
  assert.ok(listCalls <= 2, `expected coalesced image_assets scans, saw ${listCalls}`);
});
