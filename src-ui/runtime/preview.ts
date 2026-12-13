/**
 * `tx.preview` (code-tools.ts): a transaction applied to a copy of the live
 * document in a throwaway engine, and a picture of one 2D composition.
 *
 * The copy is the live store's `document_save` text, read only. A new
 * `worker.ts` runs the ordinary `BrowserRuntime` on a detached
 * `OffscreenCanvas`: it loads the copy, applies the intents with the real
 * `tx_apply`, lets code models answer, and takes the same picture
 * `iron_capture` does. The worker is terminated afterwards, whatever
 * happened. Nothing here touches the live store, its undo, OPFS or the
 * pending transaction. One preview runs at a time.
 */
import type { ModelImage } from '../model/images';
import type { CaptureFrame } from '../model/capture-frame';
import { capturePicture } from '../model/api';
import { snapshotVersion } from './scope_storage';
import { caughtUpRule } from '../model/code-tools';
import { documentArguments } from './protocol.generated';
import type { UiEvent, UiRequest } from './protocol';
import type { Backend } from './backend_policy';

export interface PreviewRequest {
  /** The transaction's intents, as `tx_apply` reads them (JSON). */
  intents: string;
  /** A composition id, name, or an alias (`$n3`) the intents make. */
  composition: string;
  width?: number;
  height?: number;
}
export interface PreviewAnswer {
  ok: boolean;
  /** The live document's version the preview started from (absent when the snapshot never came). */
  version?: number;
  image?: ModelImage;
  /** How the image's pixels map to its composition (model/capture-frame.ts). */
  frame?: CaptureFrame;
  /** `op` indexes the intent a `tx_apply` error is about. */
  errors?: { op?: number | null; message: string }[];
  layout?: unknown;
}

/** The view a preview lays out in when no size is given: the person's view at 1:1. */
export const PREVIEW_DEFAULT: [number, number] = [1600, 1000];
const MIN_EDGE = 64;
const MAX_EDGE = 2048;
/** The whole preview, boot to picture. */
export const PREVIEW_DEADLINE_MS = 45_000;

export function previewSize(width?: number, height?: number): [number, number] {
  const edge = (v: number | undefined, d: number) => Math.round(Math.min(MAX_EDGE, Math.max(MIN_EDGE, Number.isFinite(v) ? v! : d)));
  return [edge(width, PREVIEW_DEFAULT[0]), edge(height, PREVIEW_DEFAULT[1])];
}

/** The compiled engine, kept for later previews (a module is cloned to each worker). */
const modules = new Map<Backend, Promise<WebAssembly.Module>>();
function engineModule(backend: Backend): Promise<WebAssembly.Module> {
  let module = modules.get(backend);
  if (!module) {
    module = import('./wasm_loader').then(({ wasmUrlFor }) => {
      const url = wasmUrlFor(backend);
      // As `prefetchWasm`: a server that sends another type than application/wasm needs the buffered path.
      return WebAssembly.compileStreaming(fetch(url)).catch(() => fetch(url).then((r) => r.arrayBuffer()).then((b) => WebAssembly.compile(b)));
    });
    module.catch(() => modules.delete(backend));
    modules.set(backend, module);
  }
  return module;
}

let queue: Promise<unknown> = Promise.resolve();

/** Run one preview after any already running; `snapshot` is read when its turn comes. */
export function runPreview(snapshot: () => Promise<string>, backend: Backend, request: PreviewRequest, deadlineMs = PREVIEW_DEADLINE_MS): Promise<PreviewAnswer> {
  const run = queue.then(() => previewOnce(snapshot, backend, request, deadlineMs));
  queue = run.catch(() => {});
  return run;
}

async function previewOnce(snapshot: () => Promise<string>, backend: Backend, request: PreviewRequest, deadlineMs: number): Promise<PreviewAnswer> {
  const [width, height] = previewSize(request.width, request.height);
  // One deadline from the moment this preview's turn comes: a read or a compile
  // that never answers ends with it too, so the queue moves on.
  const controller = new AbortController();
  const deadline = controller.signal;
  const timer = setTimeout(() => controller.abort(), deadlineMs);
  const expired = new Promise<never>((_, reject) => deadline.addEventListener('abort', () => reject(new Error('deadline')), { once: true }));
  expired.catch(() => {});
  /** `promise`, unless the deadline passes first (also when both have settled). */
  const bounded = async <T>(promise: Promise<T>): Promise<T> => {
    const value = await Promise.race([promise, expired]);
    if (deadline.aborted) throw new Error('deadline');
    return value;
  };
  let version: number | undefined;
  let worker: Worker | null = null;
  let attached: PreviewEngine | null = null;
  try {
    const text = await bounded(snapshot());
    version = snapshotVersion(text);
    const compiling = engineModule(backend);
    const module = await bounded(compiling).catch((e) => {
      // A compile that never answers is not kept for the next preview to wait on.
      if (deadline.aborted && modules.get(backend) === compiling) modules.delete(backend);
      throw e;
    });
    worker = new Worker(new URL('../worker.ts', import.meta.url), { type: 'module' });
    const engine = (attached = new PreviewEngine(worker, deadline));
    worker.postMessage({ ty: 'wasmData', backend, wasmData: module, variantFlags: 0 } satisfies UiRequest);
    await engine.event('workerIsReady');
    const canvas = new OffscreenCanvas(width, height);
    worker.postMessage({ ty: 'init', canvas, devicePixelRatio: 1, tick: 'raf' } satisfies UiRequest, [canvas]);
    await engine.event('enginePrepared');
    await engine.request({ ty: 'documentLoad', text });
    // A load is installed at the engine's next frame.
    await engine.until(async () => !(await engine.call('scope_log', [Number.MAX_SAFE_INTEGER])).pending);
    const applied = await engine.call('tx_apply', [JSON.stringify({ label: 'preview', intents: JSON.parse(request.intents) })]);
    if (!applied.ok) return { ok: false, version, errors: applied.errors ?? [{ message: applied.error ?? 'rejected' }] };
    const composition = applied.aliases?.[request.composition] ?? request.composition;
    // Live runtime code models (authored and derived kernels, never definition blueprints)
    // answer in the worker's frames; draw what they answered. A clock keeps its model busy
    // forever: wait for an answer to a request made after the first ask.
    const caughtUp = caughtUpRule();
    await engine.until(async () => {
      const r = await engine.call('settled', [[]]);
      if (r?.ok === false) throw new Error(r.error ?? 'settled failed');
      return caughtUp(r);
    });
    // A new engine fetches fonts as its text first asks for them, and text drawn before then
    // is in the wrong face or missing: a picture taken while fonts arrived is taken again.
    let picture;
    for (let tries = 0; ; tries++) {
      const seen = engine.fontEvents;
      picture = await capturePicture(async (command) => engine.request({ ty: 'documentCall', ...documentArguments(command) }), composition, deadline);
      if (tries === 3 || (engine.fontsPending === 0 && engine.fontEvents === seen)) break;
      await engine.until(async () => engine.fontsPending === 0);
    }
    const { node, frame, ...image } = picture;
    const page = await engine.call('spatial_query', [JSON.stringify({ in: node ?? composition, report: [width, height] })]);
    const findings = page && page.ok !== false && (page.overlapCount || page.clippedCount || page.pastEdge?.length || page.largestEmpty);
    return { ok: true, version, image, ...(frame ? { frame } : {}), ...(findings ? { layout: page } : {}) };
  } catch (e) {
    const message = deadline.aborted ? `preview took longer than ${deadlineMs / 1000} s` : e instanceof Error ? e.message : String(e);
    return { ok: false, version, errors: [{ message }] };
  } finally {
    clearTimeout(timer);
    attached?.close();
    worker?.terminate();
  }
}

type Reply = Extract<UiEvent, { requestId: number }>;

/** The preview worker's replies, matched to requests, all ended by the deadline or a runtime error. */
class PreviewEngine {
  private next = 1;
  private waiting = new Map<number | string, { resolve: (v: any) => void; reject: (e: Error) => void }>();
  private failed: Error | null = null;
  /** Font files the worker is fetching, and how many times that changed. */
  fontsPending = 0;
  fontEvents = 0;

  private readonly expire = () => this.fail(new Error('deadline'));

  constructor(private readonly worker: Worker, private readonly deadline: AbortSignal) {
    worker.onmessage = (e: MessageEvent<UiEvent>) => this.receive(e.data);
    worker.onerror = (e) => this.fail(new Error(e.message || 'the preview worker failed'));
    // A deadline that passed before this engine attached fails it now ('abort' fires only once).
    if (deadline.aborted) this.expire();
    else deadline.addEventListener('abort', this.expire, { once: true });
  }

  /** Detach from the worker and the deadline, rejecting anything still waiting. */
  close() {
    this.deadline.removeEventListener('abort', this.expire);
    this.worker.onmessage = null;
    this.worker.onerror = null;
    this.fail(new Error('the preview ended'));
  }

  private receive(data: UiEvent) {
    if (data.ty === 'runtimeError') return this.fail(new Error(data.error));
    if (data.ty === 'fontsLoaded') { this.fontsPending = data.pending ?? 0; this.fontEvents++; return; }
    if ('requestId' in data && typeof data.requestId === 'number') {
      const r = data as Reply;
      const w = this.waiting.get(r.requestId);
      this.waiting.delete(r.requestId);
      if ('error' in r && r.ok === false) w?.reject(new Error(r.error));
      else w?.resolve('text' in r ? r.text : undefined);
      return;
    }
    const w = this.waiting.get(data.ty);
    this.waiting.delete(data.ty);
    w?.resolve(undefined);
  }

  private fail(error: Error) {
    this.failed ??= error;
    for (const w of this.waiting.values()) w.reject(this.failed);
    this.waiting.clear();
  }

  private wait(key: number | string): Promise<any> {
    if (this.failed) return Promise.reject(this.failed);
    return new Promise((resolve, reject) => this.waiting.set(key, { resolve, reject }));
  }

  event(ty: 'workerIsReady' | 'enginePrepared') { return this.wait(ty); }

  request(message: { ty: 'documentLoad'; text: string } | { ty: 'documentCall'; fn: string; args: unknown[] }): Promise<string> {
    const requestId = this.next++;
    const reply = this.wait(requestId);
    this.worker.postMessage({ ...message, requestId } satisfies UiRequest);
    return reply;
  }

  async call(fn: string, args: unknown[]): Promise<any> {
    return JSON.parse(await this.request({ ty: 'documentCall', fn, args }));
  }

  /** Ask `done` every 25 ms until it holds (the deadline ends it otherwise). */
  async until(done: () => Promise<boolean>) {
    while (!(await done())) {
      if (this.deadline.aborted) throw new Error('deadline');
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
  }
}
