import { documentArguments } from '../src-ui/runtime/protocol.generated';
import { afterEach, beforeEach, describe, expect, mock, test } from 'bun:test';
import { makeCodeTools } from '../src-ui/model/code-tools';
import { previewSize, runPreview, PREVIEW_DEFAULT, type PreviewRequest } from '../src-ui/runtime/preview';
import { snapshotVersion } from '../src-ui/runtime/scope_storage';

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

/** A host whose reads answer empty, recording each tx_apply and preview. */
function fakeHost(preview: (r: PreviewRequest) => any) {
  const applied: any[] = [];
  const previews: PreviewRequest[] = [];
  const host = {
    command: async (command) => { const { fn, args } = documentArguments(command);
      if (fn === 'tx_apply') { applied.push(args[0] as any); return { ok: true, version: 8, models: [], layout_pages: {}, aliases: { $n1: '#40' } }; }
      if (fn === 'version') return { version: 7, instance: 'A', scope: null };
      return { version: 7, nodes: [], truncated: false, total: 0 };
    },
    subscribe: () => () => {},
    picture: async () => { throw new Error('no picture'); },
    preview: async (r: PreviewRequest) => { previews.push(r); return preview(r); },
    selection: () => [],
  };
  return { tools: makeCodeTools(host), applied, previews };
}

describe('tx.preview', () => {
  test('sends the pending intents and leaves the transaction to commit unchanged', async () => {
    const { tools, applied, previews } = fakeHost(() => ({ ok: true, version: 7, image: { name: 'p', mediaType: 'image/png', data: PNG } }));
    const r = await tools.run(`
      const tx = await iron.tx();
      const page = tx.createComposition('study');
      tx.createNode(page, 'rect', { x: 10, y: 10, width: 40, height: 20, fill: '#1c7ed6' });
      const p = await tx.preview({ composition: page, width: 800, height: 600 });
      const before = page.id;
      const c = await tx.commit('study');
      return { ok: p.ok, version: p.version, before: before ?? null, after: page.id, committed: c.ok };`);
    expect(r.ok).toBe(true);
    expect(previews).toHaveLength(1);
    expect(previews[0]).toMatchObject({ composition: '$n1', width: 800, height: 600 });
    // The preview did not set ids or drop intents: commit sends the same ones.
    expect(r.returned).toEqual({ ok: true, version: 7, before: null, after: '#40', committed: true });
    expect(applied).toHaveLength(1);
    expect(applied[0].intents).toEqual(JSON.parse(previews[0].intents));
  });

  test('a preview picture comes back as an image, not as base64 in the text', async () => {
    const { tools } = fakeHost(() => ({ ok: true, version: 7, image: { name: '#4 composition', mediaType: 'image/png', data: PNG } }));
    const r: any = await tools.run(`
      const tx = await iron.tx();
      tx.createNode('#4', 'rect', { width: 10, height: 10 });
      const p = await tx.preview({ composition: '#4' });
      console.log(p);
      return p;`);
    expect(r.images).toEqual([{ name: '#4 composition', mediaType: 'image/png', data: PNG }]);
    expect(JSON.stringify(r.logs)).not.toContain(PNG);
    expect(r.returned.image).toBe('[#4 composition: image 1, attached]');
  });

  test("tx_apply's errors are named by the call that wrote the intent", async () => {
    const { tools } = fakeHost(() => ({ ok: false, version: 7, errors: [{ op: 0, message: 'no parent $n1' }, { message: 'deadline' }] }));
    const r: any = await tools.run(`
      const tx = await iron.tx();
      tx.createNode('#4', 'rect', {});
      return await tx.preview({ composition: '#4' });`);
    expect(r.returned.ok).toBe(false);
    expect(r.returned.errors[0]).toMatch(/^createNode .*: no parent the node made by call #1$/);
    expect(r.returned.errors[1]).toBe('deadline');
    expect(r.images).toBeUndefined();
  });

  test('a composition is required', async () => {
    const { tools } = fakeHost(() => ({ ok: true, version: 7 }));
    const r = await tools.run(`const tx = await iron.tx(); return await tx.preview({});`);
    expect(r.ok).toBe(false);
    expect(r.error).toContain('pass { composition }');
  });
});

// The real loader imports the built engine by `?url`; previews here fetch through the stub below.
mock.module('iron-wasm/ironfell_bg.wasm?url', () => ({ default: 'test.wasm' }));
const EMPTY_WASM = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);
const wasmResponse = () => new Response(EMPTY_WASM, { headers: { 'content-type': 'application/wasm' } });
const REQUEST: PreviewRequest = { intents: '[]', composition: '#1' };
const saved = (version: number) => async () => `{"schema": 40, "version": ${version}}`;
const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));

/** A worker that never answers, recording how it was left. */
class SilentWorker {
  static made: SilentWorker[] = [];
  onmessage: unknown = null;
  onerror: unknown = null;
  terminated = false;
  constructor() { SilentWorker.made.push(this); }
  postMessage() {}
  terminate() { this.terminated = true; }
}

/** A worker whose one code model a clock keeps busy: `done` never holds, and each answer publishes the request before. */
class ClockWorker extends SilentWorker {
  seq = 4;
  settledAsks = 0;
  calls: { fn: string; args: unknown[] }[] = [];
  private reply(requestId: number, value: unknown) {
    queueMicrotask(() => (this.onmessage as (e: { data: unknown }) => void)?.({ data: { ty: 'documentCall', requestId, text: JSON.stringify(value) } }));
  }
  override postMessage(m: any) {
    const event = (ty: string) => queueMicrotask(() => (this.onmessage as (e: { data: unknown }) => void)?.({ data: { ty } }));
    if (m.ty === 'wasmData') return event('workerIsReady');
    if (m.ty === 'init') return event('enginePrepared');
    if (m.ty === 'documentLoad') return this.reply(m.requestId, null);
    if (m.ty === 'documentCall') this.calls.push({ fn: m.fn, args: m.args });
    const answers: Record<string, () => unknown> = {
      version: () => ({ instance: 'scratch', version: 1 }),
      scope_log: () => ({ pending: false }),
      tx_apply: () => ({ ok: true, aliases: {} }),
      settled_page: () => { this.settledAsks++; this.seq++; return { done: false, seq: this.seq, models: [{ id: '#7', busy: true, published: this.seq - 1 }] }; },
      picture: () => ({ ok: true, ticket: 1 }),
      picture_poll: () => ({ ok: true, image: { name: 'p', mediaType: 'image/png', data: PNG } }),
      spatial_query: () => ({ ok: true }),
    };
    this.reply(m.requestId, answers[m.fn]?.() ?? null);
  }
}

/** A worker backed by custom `settled` responses, recording every RPC call. */
function makeSettledWorker(onSettled: (ask: number, args: unknown[]) => unknown) {
  return class CustomSettledWorker extends SilentWorker {
    settledAsks = 0;
    calls: { fn: string; args: unknown[] }[] = [];
    private reply(requestId: number, value: unknown) {
      queueMicrotask(() => (this.onmessage as (e: { data: unknown }) => void)?.({ data: { ty: 'documentCall', requestId, text: JSON.stringify(value) } }));
    }
    override postMessage(m: any) {
      const event = (ty: string) => queueMicrotask(() => (this.onmessage as (e: { data: unknown }) => void)?.({ data: { ty } }));
      if (m.ty === 'wasmData') return event('workerIsReady');
      if (m.ty === 'init') return event('enginePrepared');
      if (m.ty === 'documentLoad') return this.reply(m.requestId, null);
      if (m.ty === 'documentCall') this.calls.push({ fn: m.fn, args: m.args });
      const answers: Record<string, () => unknown> = {
        version: () => ({ instance: 'scratch', version: 1 }),
        scope_log: () => ({ pending: false }),
        tx_apply: () => ({ ok: true, aliases: {} }),
        settled_page: () => onSettled(++this.settledAsks, m.args),
        picture: () => ({ ok: true, ticket: 1 }),
        picture_poll: () => ({ ok: true, image: { name: 'p', mediaType: 'image/png', data: PNG } }),
        spatial_query: () => ({ ok: true }),
      };
      this.reply(m.requestId, answers[m.fn]?.() ?? null);
    }
  };
}

describe('preview runtime', () => {
  const real = { fetch: globalThis.fetch, Worker: globalThis.Worker, OffscreenCanvas: globalThis.OffscreenCanvas };
  beforeEach(async () => {
    const { forgetWasm, prefetchWasm } = await import('../src-ui/runtime/wasm_loader');
    globalThis.fetch = (async () => wasmResponse()) as unknown as typeof fetch;
    forgetWasm(prefetchWasm());
    SilentWorker.made = [];
    globalThis.Worker = SilentWorker as unknown as typeof Worker;
    // No engine to fetch unless a test says otherwise.
    globalThis.fetch = (async () => { throw new Error('no engine here'); }) as unknown as typeof fetch;
  });
  afterEach(() => { globalThis.fetch = real.fetch; globalThis.Worker = real.Worker; globalThis.OffscreenCanvas = real.OffscreenCanvas; });

  test('a model a clock keeps busy is pictured once it answers a request made after the first ask', async () => {
    globalThis.Worker = ClockWorker as unknown as typeof Worker;
    globalThis.OffscreenCanvas = class {} as unknown as typeof OffscreenCanvas;
    globalThis.fetch = (async () => wasmResponse()) as unknown as typeof fetch;
    const r = await runPreview(saved(5), REQUEST, 2_000);
    expect(r).toMatchObject({ ok: true, version: 5, image: { mediaType: 'image/png', data: PNG } });
    const worker = SilentWorker.made[0] as ClockWorker;
    // The first ask is at seq 5; the third publishes 6, the first request made after it.
    expect(worker.settledAsks).toBe(3);
    expect(worker.calls.some((c) => c.fn === 'doc_find')).toBe(false);
    expect(worker.calls.filter((c) => c.fn === 'settled_page').every((c) => JSON.stringify(c.args) === '["#1"]')).toBe(true);
    expect(worker.terminated).toBe(true);
  });

  test('waits for derived component kernels via settled_page(source) without doc_find', async () => {
    const DerivedWorker = makeSettledWorker((ask) =>
      ask < 3
        ? { done: false, seq: 1, models: [{ id: '#5/#12', status: 'pending', busy: true, published: null }] }
        : { done: true, seq: 1, models: [{ id: '#5/#12', status: 'ready', busy: false, published: 1 }] },
    );
    globalThis.Worker = DerivedWorker as unknown as typeof Worker;
    globalThis.OffscreenCanvas = class {} as unknown as typeof OffscreenCanvas;
    globalThis.fetch = (async () => wasmResponse()) as unknown as typeof fetch;
    const r = await runPreview(saved(9), REQUEST, 2_000);
    expect(r).toMatchObject({ ok: true, version: 9, image: { mediaType: 'image/png', data: PNG } });
    const worker = SilentWorker.made[0] as InstanceType<typeof DerivedWorker>;
    expect(worker.settledAsks).toBe(3);
    expect(worker.calls.some((c) => c.fn === 'doc_find')).toBe(false);
    expect(worker.calls.filter((c) => c.fn === 'settled_page').map((c) => c.args)).toEqual([['#1'], ['#1'], ['#1']]);
    expect(worker.terminated).toBe(true);
  });

  test('does not hang when only non-runtime definition blueprints exist (settled_page(source) returns no models)', async () => {
    const EmptyModelsWorker = makeSettledWorker(() => ({ done: true, seq: 0, models: [] }));
    globalThis.Worker = EmptyModelsWorker as unknown as typeof Worker;
    globalThis.OffscreenCanvas = class {} as unknown as typeof OffscreenCanvas;
    globalThis.fetch = (async () => wasmResponse()) as unknown as typeof fetch;
    const r = await runPreview(saved(10), REQUEST, 2_000);
    expect(r).toMatchObject({ ok: true, version: 10, image: { mediaType: 'image/png', data: PNG } });
    const worker = SilentWorker.made[0] as InstanceType<typeof EmptyModelsWorker>;
    expect(worker.settledAsks).toBe(1);
    expect(worker.calls.some((c) => c.fn === 'doc_find')).toBe(false);
    expect(worker.terminated).toBe(true);
  });

  test('sizes are bounded, defaulting to the person\'s view', () => {
    expect(previewSize()).toEqual(PREVIEW_DEFAULT);
    expect(previewSize(1, 99999)).toEqual([64, 2048]);
    expect(previewSize(NaN, 333.4)).toEqual([PREVIEW_DEFAULT[0], 333]);
  });

  test('the version is the snapshot\'s own', () => {
    expect(snapshotVersion('{"schema": 40, "next_ids": {}, "next_rels": {}, "version": 123,\n "nodes": {}}')).toBe(123);
    expect(() => snapshotVersion('{"schema": 40}')).toThrow();
    const counters = Object.fromEntries(Array.from({ length: 200 }, (_, client) => [client, 1]));
    expect(snapshotVersion(`{"next_ids":${JSON.stringify(counters)},"version":456,\n"nodes":{}}`)).toBe(456);
    expect(() => snapshotVersion('{"version":9007199254740993}')).toThrow();
  });

  test('previews run one at a time, and a failure answers instead of throwing', async () => {
    const order: string[] = [];
    let release!: () => void;
    const held = new Promise<void>((r) => { release = r; });
    const snapshot = (name: string, wait?: Promise<void>) => async () => {
      order.push(`${name} start`);
      await wait;
      order.push(`${name} read`);
      return `{"schema": 40, "version": ${name === 'a' ? 5 : 6}}`;
    };
    // No engine can be fetched, so each ends in an error answer after its snapshot.
    const a = runPreview(snapshot('a', held), { intents: '[]', composition: '#1' });
    const b = runPreview(snapshot('b'), { intents: '[]', composition: '#1' });
    await new Promise((r) => setTimeout(r, 10));
    expect(order).toEqual(['a start']);
    release();
    const [ra, rb] = await Promise.all([a, b]);
    expect(order).toEqual(['a start', 'a read', 'b start', 'b read']);
    expect(ra).toMatchObject({ ok: false, version: 5 });
    expect(rb).toMatchObject({ ok: false, version: 6 });
    expect(ra.errors?.[0].message).toBeTruthy();
  });

  test('a snapshot that never comes ends at the deadline, and the next preview still runs', async () => {
    const stalled = runPreview(() => new Promise<string>(() => {}), REQUEST, 20);
    const next = runPreview(saved(6), REQUEST, 20);
    const r = await stalled;
    expect(r.ok).toBe(false);
    expect(r.version).toBeUndefined();
    expect(r.errors?.[0].message).toBe('preview took longer than 0.02 s');
    expect(await next).toMatchObject({ ok: false, version: 6, errors: [{ message: 'no engine here' }] });
  });

  test('a compile that never answers ends at the deadline, is not reused, and starts no worker late', async () => {
    let release!: () => void;
    const first = new Promise<void>((r) => { release = r; });
    let fetches = 0;
    globalThis.fetch = (async () => { if (fetches++ === 0) await first; return wasmResponse(); }) as unknown as typeof fetch;
    const a = await runPreview(saved(5), REQUEST, 20);
    expect(a).toMatchObject({ ok: false, version: 5, errors: [{ message: 'preview took longer than 0.02 s' }] });
    expect(SilentWorker.made).toHaveLength(0);
    // The next preview compiles afresh; its worker never answers, so the deadline ends it and cleans up.
    const b = await runPreview(saved(6), REQUEST, 20);
    expect(b).toMatchObject({ ok: false, version: 6, errors: [{ message: 'preview took longer than 0.02 s' }] });
    expect(SilentWorker.made).toHaveLength(1);
    expect(SilentWorker.made[0]).toMatchObject({ terminated: true, onmessage: null, onerror: null });
    // The stalled compile finishing now starts nothing.
    release();
    await tick();
    expect(SilentWorker.made).toHaveLength(1);
  });
});

test('a queued document can cancel while another document still owns the renderer', async () => {
  const controller = new AbortController();
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  const request = { composition: '#1', intents: '[]' };
  const active = runPreview(async () => { await hold; throw Error('done'); }, request);
  try {
    const queued = runPreview(async () => { throw Error('must never read'); }, request, 1000, undefined, controller.signal);
    controller.abort();
    const answer = await Promise.race([queued, Bun.sleep(200).then(() => null)]);
    expect(answer?.errors?.[0].message).toContain('document changed');
  } finally {
    release();
    await active;
  }
});
