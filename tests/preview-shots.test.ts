import { afterEach, beforeEach, describe, expect, mock, test } from 'bun:test';
import { runPreview, PREVIEW_MAX_SHOTS, type PreviewBatchRequest, type PreviewRequest } from '../src-ui/runtime/preview';
import type { CapturePixels } from '../src-ui/model/capture-frame';

// `tx.preview` with `shots`: one engine, one tx_apply, a picture per shot (runtime/preview.ts).

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
// The real loader imports the built engine by `?url`; previews here fetch through this stub.
mock.module('../src-ui/runtime/variant_policy', () => ({ variantFlagsFromUrl: () => 0 }));
const EMPTY_WASM = new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]);
const saved = (version: number) => async () => `{"schema": 40, "version": ${version}}`;

interface Options {
  /** tx_apply's answer. */
  apply?: unknown;
  /** Sources whose picture the engine refuses. */
  refuse?: string[];
  /** A source whose picture never comes. */
  hang?: string;
  /** Optional pixels payload per source (or all sources). */
  pixels?: CapturePixels;
  /** Sources reported as 3D captures. */
  three?: string[];
  /** Simulate pending font fetch on the first capture, then emit fontsLoaded pending: 0. */
  delayFontOnce?: boolean;
  fontChanges?: number;
  /** Simulate a pending documentLoad settled by a scopeReady event. */
  pendingLoadOnce?: boolean;
}

/** A worker whose engine answers like the real one: a clock keeps one code model busy, and each
 *  `picture` names the source it was asked for. Records every call. */
function makeWorker(o: Options = {}) {
  return class FakeWorker {
    static made: FakeWorker[] = [];
    onmessage: ((e: { data: unknown }) => void) | null = null;
    onerror: unknown = null;
    onmessageerror: (() => void) | null = null;
    terminations = 0;
    terminated = false;
    calls: { fn: string; args: any[] }[] = [];
    seq = 0;
    private tickets = new Map<number, string>();
    private loadPending = !!o.pendingLoadOnce;
    private fontDelayed = false;
    constructor() { FakeWorker.made.push(this); }
    terminate() { this.terminations++; this.terminated = true; }
    private send(data: unknown) { queueMicrotask(() => this.onmessage?.({ data })); }
    private reply(requestId: number, value: unknown) { this.send({ ty: 'documentCall', requestId, text: JSON.stringify(value) }); }
    postMessage(m: any) {
      if (m.ty === 'wasmData') return this.send({ ty: 'workerIsReady' });
      if (m.ty === 'init') return this.send({ ty: 'enginePrepared' });
      if (m.ty === 'documentLoad') return this.reply(m.requestId, null);
      this.calls.push({ fn: m.fn, args: m.args });
      const answers: Record<string, () => unknown> = {
        version: () => ({ instance: 'scratch', version: 1 }),
        scope_log: () => {
          if (!this.loadPending) return { pending: false };
          this.loadPending = false;
          queueMicrotask(() => this.send({ ty: 'scopeReady' }));
          return { pending: true };
        },
        tx_apply: () => o.apply ?? { ok: true, aliases: { $n1: '#40' } },
        // Each ask publishes the request before it: a shot is caught up on its own third ask.
        settled: () => { this.seq++; return { done: false, seq: this.seq, models: [{ id: '#7', busy: true, published: this.seq - 1 }] }; },
        picture: () => {
          const [source] = m.args;
          if (o.refuse?.includes(source)) return { ok: false, error: `no composition ${source}` };
          const ticket = this.tickets.size + 1;
          this.tickets.set(ticket, source);
          if (o.fontChanges && o.fontChanges-- > 0) this.send({ ty: 'fontsLoaded', families: ['Font' + o.fontChanges], pending: 0 });
          if (o.delayFontOnce && !this.fontDelayed) {
            this.fontDelayed = true;
            this.send({ ty: 'fontsLoaded', families: [], pending: 1 });
            setTimeout(() => this.send({ ty: 'fontsLoaded', families: ['Inter'], pending: 0 }), 5);
          }
          return { ok: true, ticket };
        },
        picture_poll: () => {
          const [ticket, cancel] = m.args;
          const source = this.tickets.get(ticket)!;
          if (cancel || source === o.hang) return cancel ? { ok: true } : { pending: true };
          const frame = o.three?.includes(source)
            ? { dims: '3d', composition: source, pixel: 'corner', size: [800, 600], camera: source }
            : { dims: '2d', composition: source };
          return { ok: true, image: { name: source, mediaType: 'image/png', data: PNG }, frame, ...(o.pixels ? { pixels: o.pixels } : {}) };
        },
        spatial_query: () => ({ ok: true }),
      };
      this.reply(m.requestId, answers[m.fn]?.() ?? null);
    }
  };
}

describe('tx.preview shots', () => {
  const real = { fetch: globalThis.fetch, Worker: globalThis.Worker, OffscreenCanvas: globalThis.OffscreenCanvas };
  let Fake: ReturnType<typeof makeWorker>;
  const use = (o: Options = {}) => {
    Fake = makeWorker(o);
    globalThis.Worker = Fake as unknown as typeof Worker;
  };
  beforeEach(() => {
    use();
    globalThis.OffscreenCanvas = class {} as unknown as typeof OffscreenCanvas;
    globalThis.fetch = (async () => new Response(EMPTY_WASM, { headers: { 'content-type': 'application/wasm' } })) as unknown as typeof fetch;
  });
  afterEach(() => { globalThis.fetch = real.fetch; globalThis.Worker = real.Worker; globalThis.OffscreenCanvas = real.OffscreenCanvas; });

  const calls = (fn: string) => Fake.made.flatMap((w) => w.calls.filter((c) => c.fn === fn));

  test('one worker applies the intents once and takes every shot; a failed shot keeps the others', async () => {
    use({ refuse: ['#missing'] });
    const r = await runPreview(saved(5), 'webgpu', {
      intents: '[]',
      shots: [{ source: '$n1' }, { source: '#missing' }, { source: '#4', region: [0, 0, 100, 50], density: 2 }],
    }, 2_000);
    expect(r.ok).toBe(false);
    expect(r.version).toBe(5);
    expect(r.errors).toBeUndefined();
    expect(r.shots).toHaveLength(3);
    // The alias the intents made is resolved to the id tx_apply gave it.
    expect(r.shots[0]).toMatchObject({ ok: true, image: { name: '#40', mediaType: 'image/png', data: PNG }, frame: { composition: '#40' } });
    expect(r.shots[1]).toEqual({ ok: false, errors: [{ message: 'no composition #missing' }] });
    expect(r.shots[2]).toMatchObject({ ok: true, image: { name: '#4' } });
    expect(Fake.made).toHaveLength(1);
    expect(Fake.made[0].terminated).toBe(true);
    expect(calls('tx_apply')).toHaveLength(1);
    expect(calls('picture').map((c) => c.args)).toEqual([
      ['#40', null, null, null],
      ['#missing', null, null, null],
      ['#4', [0, 0, 100, 50], 2, null],
    ]);
  });

  test('every shot waits for code models to catch up on its own, and all succeeding is ok', async () => {
    const r = await runPreview(saved(6), 'webgpu', { intents: '[]', shots: [{ source: '#1' }, { source: '#2' }] }, 2_000);
    expect(r).toMatchObject({ ok: true, version: 6, shots: [{ ok: true, image: { name: '#1' } }, { ok: true, image: { name: '#2' } }] });
    // Three asks per shot (the clock's answer to a request after each shot's first ask), each before its picture.
    const order = Fake.made[0].calls.map((c) => c.fn).filter((fn) => fn === 'settled' || fn === 'picture');
    expect(order).toEqual(['settled', 'settled', 'settled', 'picture', 'settled', 'settled', 'settled', 'picture']);
  });

  test('a rejected transaction answers its errors and takes no shot', async () => {
    use({ apply: { ok: false, errors: [{ op: 0, message: 'no parent $n1' }] } });
    const r = await runPreview(saved(7), 'webgpu', { intents: '[]', shots: [{ source: '#1' }, { source: '#2' }] }, 2_000);
    expect(r).toEqual({ ok: false, version: 7, shots: [], errors: [{ op: 0, message: 'no parent $n1' }] });
    expect(calls('picture')).toHaveLength(0);
    expect(Fake.made[0].terminated).toBe(true);
  });

  test('a deadline mid-batch keeps the shots already taken', async () => {
    use({ hang: '#2' });
    const r = await runPreview(saved(8), 'webgpu', { intents: '[]', shots: [{ source: '#1' }, { source: '#2' }, { source: '#3' }] }, 400);
    expect(r.ok).toBe(false);
    expect(r.shots[0]).toMatchObject({ ok: true, image: { name: '#1' } });
    expect(r.shots[1]).toEqual({ ok: false, errors: [{ message: 'preview took longer than 0.4 s' }] });
    expect(r.shots[2]).toEqual({ ok: false, errors: [{ message: 'preview took longer than 0.4 s' }] });
    expect(calls('picture').map((c) => c.args[0])).toEqual(['#1', '#2']);
    expect(Fake.made[0]).toMatchObject({ terminated: true, onmessage: null });
  });

  test('a single composition takes the same path and keeps its answer', async () => {
    const r = await runPreview(saved(9), 'webgpu', { intents: '[]', composition: '$n1', width: 800, height: 600 }, 2_000);
    expect(r).toMatchObject({ ok: true, version: 9, image: { name: '#40' }, frame: { composition: '#40' } });
    expect('shots' in r).toBe(false);
    expect(calls('picture').map((c) => c.args)).toEqual([['#40', null, null, null]]);
    expect(calls('spatial_query').map((c) => JSON.parse(c.args[0]))).toEqual([{ in: '#40', report: [800, 600] }]);
    use({ refuse: ['#9'] });
    expect(await runPreview(saved(9), 'webgpu', { intents: '[]', composition: '#9' }, 2_000))
      .toEqual({ ok: false, version: 9, errors: [{ message: 'no composition #9' }] });
  });

  test('a bad request answers at once, reading nothing and starting no worker', async () => {
    let reads = 0;
    const snapshot = async () => { reads++; return '{"version": 1}'; };
    const shots = (shots: unknown[]) => ({ intents: '[]', shots }) as PreviewBatchRequest;
    const bad: [PreviewBatchRequest | PreviewRequest, RegExp][] = [
      [shots([]), /shots: pass 1–8 shots/],
      [shots(Array.from({ length: PREVIEW_MAX_SHOTS + 1 }, () => ({ source: '#1' }))), /shots: pass 1–8 shots/],
      [shots([{ source: '#1', time: 2 }]), /shots\[0\]: unknown option "time".*time is not supported yet/],
      [shots([{ source: '#1', panel: '#3' }]), /shots\[0\]: unknown option "panel"/],
      [shots([{ source: '' }]), /shots\[0\]\.source/],
      [shots([null]), /shots\[0\]: pass \{ source/],
      [shots([{ source: '#1', region: [0, 0, 0, 10] }]), /shots\[0\]\.region/],
      [shots([{ source: '#1', region: [0, 0, 10] }]), /shots\[0\]\.region/],
      [shots([{ source: '#1', density: 0 }]), /shots\[0\]\.density/],
      [{ intents: '[]', shots: [{ source: '#1' }], composition: '#1' } as PreviewBatchRequest, /either composition or shots/],
      [{ intents: '[]', shots: [{ source: '#1' }], time: 3 } as PreviewBatchRequest, /unknown option "time"/],
      [{ intents: '[]', composition: '#1', region: [0, 0, 1, 1] } as PreviewRequest, /unknown option "region"/],
    ];
    for (const [request, message] of bad) {
      const r: any = await runPreview(snapshot, 'webgpu', request, 2_000);
      expect(r.ok).toBe(false);
      expect(r.errors.map((e: { message: string }) => e.message).join('\n')).toMatch(message);
      if ('shots' in request) expect(r.shots).toEqual([]);
      else expect('shots' in r).toBe(false);
    }
    expect(reads).toBe(0);
    expect(Fake.made).toHaveLength(0);
    // Unset options are absent, as in JSON.
    const r = await runPreview(saved(2), 'webgpu', { intents: '[]', shots: [{ source: '#1', region: undefined, density: undefined }], width: undefined }, 2_000);
    expect(r.ok).toBe(true);
  });

  test('passes pixels beside frame, never inside image, and skips 2D spatial_query on 3D shots', async () => {
    const pixels: CapturePixels = { uniform: false, corner: [255, 255, 255], transparent: 0.4, differs: 0.6, differsBounds: [10, 20, 90, 80] };
    use({ pixels, three: ['#cam'] });
    const batch = await runPreview(saved(10), 'webgpu', { intents: '[]', shots: [{ source: '#cam' }, { source: '#2d' }] }, 2_000);
    expect(batch.ok).toBe(true);
    expect(batch.shots[0].pixels).toEqual(pixels);
    expect(batch.shots[0].image).toEqual({ name: '#cam', mediaType: 'image/png', data: PNG });
    expect('pixels' in (batch.shots[0].image as object)).toBe(false);
    expect(batch.shots[1].pixels).toEqual(pixels);
    expect(calls('spatial_query').map((c) => JSON.parse(c.args[0]).in)).toEqual(['#2d']);

    const single = await runPreview(saved(10), 'webgpu', { intents: '[]', composition: '#2d' }, 2_000);
    expect(single.ok).toBe(true);
    expect(single.pixels).toEqual(pixels);
    expect(single.image).toEqual({ name: '#2d', mediaType: 'image/png', data: PNG });
    expect('pixels' in (single.image as object)).toBe(false);
  });

  test('waits on scopeReady for pending load and fontsLoaded before recapturing without polling', async () => {
    use({ pendingLoadOnce: true, delayFontOnce: true });
    const r = await runPreview(saved(11), 'webgpu', { intents: '[]', composition: '#1' }, 2_000);
    expect(r.ok).toBe(true);
    expect(calls('scope_log')).toHaveLength(1);
    expect(calls('picture')).toHaveLength(2);
  });

  test('never returns a stale fourth frame if fonts keep changing', async () => {
    use({ fontChanges: 5 });
    const r = await runPreview(saved(11), 'webgpu', { intents: '[]', composition: '#1' }, 2000);
    expect(r.ok).toBe(true);
    expect(calls('picture')).toHaveLength(6);
  });

  test('a message decoding failure settles the ticket once, closes the worker and frees the queue', async () => {
    use({ hang: '#1' });
    const first = runPreview(saved(4), 'webgl2', { intents: '[]', composition: '#1' }, 600);
    const next = runPreview(saved(5), 'webgl2', { intents: '[]', composition: '#2' }, 2000);
    for (let i = 0; i < 80 && !calls('picture_poll').length; i++) await Bun.sleep(5);
    const worker = Fake.made[0];
    const decode = worker.onmessageerror;
    decode?.();
    decode?.();
    const result = await first;
    expect((await next).ok).toBe(true);
    expect(result.errors?.[0].message).toContain('decode');
    expect(worker.terminations).toBe(1);
    expect(worker.onmessageerror).toBeNull();
  });

  test('successful previews release deadline listeners without waiting for document replacement', async () => {
    const document = new AbortController();
    const active = new Set<EventTarget>();
    const add = AbortSignal.prototype.addEventListener;
    const remove = AbortSignal.prototype.removeEventListener;
    const listeners = new Map<EventTarget, Set<unknown>>();
    AbortSignal.prototype.addEventListener = function(this: AbortSignal, type: string, fn: EventListener, options?: AddEventListenerOptions) {
      if (type === 'abort') {
        if (!listeners.has(this)) listeners.set(this, new Set());
        listeners.get(this)!.add(fn);
        active.add(this);
      }
      return add.call(this, type, fn, options);
    } as typeof add;
    AbortSignal.prototype.removeEventListener = function(this: AbortSignal, type: string, fn: EventListener, options?: EventListenerOptions) {
      if (type === 'abort') {
        listeners.get(this)?.delete(fn);
        if (!listeners.get(this)?.size) active.delete(this);
      }
      return remove.call(this, type, fn, options);
    } as typeof remove;
    try {
      for (let i = 0; i < 3; i++) {
        const result = await runPreview(saved(i), 'webgl2', { intents: '[]', composition: '#1' }, 2000, undefined, document.signal);
        expect(result.ok).toBe(true);
      }
      expect(active.size).toBe(0);
    } finally {
      AbortSignal.prototype.addEventListener = add;
      AbortSignal.prototype.removeEventListener = remove;
    }
  });

  test('switching documents cancels active and queued previews even at the same version', async () => {
    use({ hang: '#1' });
    const revision = new AbortController();
    const start = (snapshot: () => Promise<string>) => runPreview(snapshot, 'webgpu',
      { intents: '[]', composition: '#1' }, 2000, undefined, revision.signal);
    const first = start(saved(1));
    let reads = 0;
    const second = start(async () => { reads++; return saved(1)(); });
    for (let i = 0; i < 100 && !calls('picture').length; i++) await new Promise(r => setTimeout(r, 5));
    expect(calls('picture')).toHaveLength(1);
    revision.abort();
    for (const result of await Promise.all([first, second])) {
      expect(result.ok).toBe(false);
      expect(result.errors?.[0].message).toContain('document changed');
    }
    expect(reads).toBe(0);
    expect(Fake.made).toHaveLength(1);
    expect(Fake.made[0].terminated).toBe(true);
  });
});
