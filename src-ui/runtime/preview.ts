/**
 * `tx.preview` (code-tools.ts): a transaction applied to a copy of the live
 * document in a throwaway engine, and pictures of its compositions.
 *
 * A scratch store alone cannot render GPU pictures or run code models, so a
 * detached `worker.ts` runs `BrowserRuntime` on an `OffscreenCanvas`, loads
 * `document_save` text, applies the intents once with `tx_apply`, and captures
 * each requested shot. Nothing touches the live store, undo, OPFS or the
 * pending transaction, and the worker is terminated afterwards.
 */
import type { ModelImage } from '../model/images';
import type { Box, CaptureFrame, CaptureOptions, CapturePixels } from '../model/capture-frame';
import { capturePicture } from '../model/api';
import { encodeBase64 } from './image_decode';
type AssetReader = (hash: string) => Promise<Uint8Array | null>;
import { snapshotVersion } from './scope_storage';
import { caughtUpRule } from '../model/code-tools';
import { CaptureFonts } from './capture_fonts';
import { PendingRequests } from './pending_requests';
import type { ScopeLogReply } from "./scopes";
import type { ApplyReply, LayoutReport, Settled } from "../model/code-tools";
import { documentArguments, type DocumentCommand } from './protocol.generated';
import type { UiEvent, UiRequest } from './protocol';
import type { Backend } from './backend_policy';

/** `op` indexes the intent a `tx_apply` error is about. */
export type PreviewError = { op?: number | null; message: string };

export interface PreviewRequest {
  /** The transaction's intents, as `tx_apply` reads them (JSON). */
  intents: string;
  /** A composition id, name, or an alias (`$n3`) the intents make. */
  composition: string;
  width?: number;
  height?: number;
}
export interface PreviewShot {
  /** A composition id, name, camera id, or alias (`$n3`) the intents make. */
  source: string;
  /** A fixed region, composition px: [x0, y0, x1, y1] (`CaptureOptions.region`). */
  region?: Box;
  /** PNG px per composition px, > 0 (`CaptureOptions.density`). */
  density?: number;
}
export interface PreviewBatchRequest {
  intents: string;
  /** 1–8 pictures, taken in order from the same engine. */
  shots: PreviewShot[];
  width?: number;
  height?: number;
}
export interface PreviewShotAnswer {
  ok: boolean;
  image?: ModelImage;
  /** How the image's pixels map to its composition (model/capture-frame.ts). */
  frame?: CaptureFrame;
  /** What the image's pixels hold (capture.rs `Pixels`). */
  pixels?: CapturePixels;
  layout?: unknown;
  errors?: PreviewError[];
}
export interface PreviewAnswer extends PreviewShotAnswer {
  /** The live document's version the preview started from (absent when the snapshot never came). */
  version?: number;
}
export interface PreviewBatchAnswer {
  /** False when the request, boot, transaction, or any shot failed. */
  ok: boolean;
  version?: number;
  /** One answer per shot, in order; empty when the preview failed before any shot. */
  shots: PreviewShotAnswer[];
  errors?: PreviewError[];
}

export const PREVIEW_DEFAULT: [number, number] = [1600, 1000];
const MIN_EDGE = 64;
const MAX_EDGE = 2048;
export const PREVIEW_DEADLINE_MS = 45_000;
export const PREVIEW_SHOT_MS = 15_000;
export const PREVIEW_MAX_SHOTS = 8;

export function previewSize(width?: number, height?: number): [number, number] {
  const edge = (v: number | undefined, d: number) => Math.round(Math.min(MAX_EDGE, Math.max(MIN_EDGE, Number.isFinite(v) ? v! : d)));
  return [edge(width, PREVIEW_DEFAULT[0]), edge(height, PREVIEW_DEFAULT[1])];
}

const SINGLE_KEYS = new Set(['intents', 'composition', 'width', 'height']);
const BATCH_KEYS = new Set(['intents', 'shots', 'width', 'height']);
const SHOT_KEYS = new Set(['source', 'region', 'density']);
const unknownKeys = (o: object, allowed: Set<string>) =>
  Object.entries(o).filter(([k, v]) => v !== undefined && !allowed.has(k)).map(([k]) => k);
const isBatch = (r: unknown): r is PreviewBatchRequest =>
  !!r && typeof r === 'object' && 'shots' in r && (r as PreviewBatchRequest).shots !== undefined;

/** What is wrong with a request, before anything runs; empty when nothing is. */
export function previewProblems(request: PreviewRequest | PreviewBatchRequest): string[] {
  if (!request || typeof request !== 'object') return ['pass a request object'];
  const problems: string[] = [];
  const batch = isBatch(request);
  if (typeof request.intents !== 'string') problems.push('intents: pass the intents as JSON text');
  for (const k of unknownKeys(request, batch ? BATCH_KEYS : SINGLE_KEYS)) {
    problems.push(k === 'composition'
      ? 'pass either composition or shots, not both'
      : `unknown option ${JSON.stringify(k)} (a preview takes intents, ${batch ? 'shots' : 'composition'}, width, height)`);
  }
  if (!batch) {
    const { composition } = request as PreviewRequest;
    if (typeof composition !== 'string' || !composition) problems.push('composition: pass a composition id, name or alias');
    return problems;
  }
  const { shots } = request;
  if (!Array.isArray(shots) || shots.length < 1 || shots.length > PREVIEW_MAX_SHOTS) {
    problems.push(`shots: pass 1–${PREVIEW_MAX_SHOTS} shots`);
    return problems;
  }
  shots.forEach((shot, i) => {
    const at = `shots[${i}]`;
    if (!shot || typeof shot !== 'object' || Array.isArray(shot)) return problems.push(`${at}: pass { source, region?, density? }`);
    for (const k of unknownKeys(shot, SHOT_KEYS)) {
      problems.push(`${at}: unknown option ${JSON.stringify(k)} (a shot takes source, region, density${k === 'time' ? '; time is not supported yet' : ''})`);
    }
    if (typeof shot.source !== 'string' || !shot.source) problems.push(`${at}.source: pass a composition id, name or alias`);
    const r = shot.region;
    if (r !== undefined && !(Array.isArray(r) && r.length === 4 && r.every(Number.isFinite) && r[0] < r[2] && r[1] < r[3])) {
      problems.push(`${at}.region: pass [x0, y0, x1, y1], finite, x0 < x1, y0 < y1`);
    }
    const d = shot.density;
    if (d !== undefined && !(typeof d === 'number' && Number.isFinite(d) && d > 0)) problems.push(`${at}.density: pass a finite number > 0`);
  });
  return problems;
}

let queue: Promise<unknown> = Promise.resolve();

/** Run one preview after any already running; `snapshot` is read when its turn comes.
 *  Invalid requests fail immediately without queueing or reading the document. */
export function runPreview(snapshot: () => Promise<string>, backend: Backend, request: PreviewRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewAnswer>;
export function runPreview(snapshot: () => Promise<string>, backend: Backend, request: PreviewBatchRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewBatchAnswer>;
export function runPreview(snapshot: () => Promise<string>, backend: Backend, request: PreviewRequest | PreviewBatchRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewAnswer | PreviewBatchAnswer>;
export function runPreview(snapshot: () => Promise<string>, backend: Backend, request: PreviewRequest | PreviewBatchRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewAnswer | PreviewBatchAnswer> {
  const batch = isBatch(request);
  const problems = previewProblems(request);
  if (problems.length) {
    const errors = problems.map((message) => ({ message }));
    return Promise.resolve(batch ? { ok: false, shots: [], errors } : { ok: false, errors });
  }
  const run = queue.then(() => previewOnce(snapshot, backend, request, batch, deadlineMs, readAsset, revision));
  queue = run.catch(() => {});
  return run;
}

async function previewOnce(
  snapshot: () => Promise<string>,
  backend: Backend,
  request: PreviewRequest | PreviewBatchRequest,
  batch: boolean,
  deadlineMs?: number,
  readAsset?: AssetReader,
  revision?: AbortSignal,
): Promise<PreviewAnswer | PreviewBatchAnswer> {
  const size = previewSize(request.width, request.height);
  const shots: PreviewShot[] = batch ? (request as PreviewBatchRequest).shots : [{ source: (request as PreviewRequest).composition }];
  const timeoutMs = deadlineMs ?? PREVIEW_DEADLINE_MS + (shots.length - 1) * PREVIEW_SHOT_MS;
  const controller = new AbortController();
  const deadline = revision ? AbortSignal.any([controller.signal, revision]) : controller.signal;
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  const expired = new Promise<never>((_, reject) => deadline.addEventListener('abort', () => reject(new Error('deadline')), { once: true }));
  expired.catch(() => {});
  const bounded = async <T>(p: Promise<T>): Promise<T> => {
    const v = await Promise.race([p, expired]);
    if (deadline.aborted) throw new Error('deadline');
    return v;
  };
  const say = (e: unknown) => (revision?.aborted ? 'document changed during preview' : deadline.aborted ? `preview took longer than ${timeoutMs / 1000} s` : e instanceof Error ? e.message : String(e));
  const fail = (errors: PreviewError[], version?: number): PreviewAnswer | PreviewBatchAnswer =>
    batch ? { ok: false, version, shots: [], errors } : { ok: false, version, errors };

  let version: number | undefined;
  let worker: Worker | null = null;
  let engine: PreviewEngine | null = null;
  try {
    deadline.throwIfAborted();
    const text = await bounded(snapshot());
    version = snapshotVersion(text);
    const { prefetchWasm, forgetWasm } = await bounded(import('./wasm_loader'));
    const compiling = prefetchWasm(backend);
    const module = await bounded(compiling).catch((e) => {
      if (controller.signal.aborted) forgetWasm(compiling);
      throw e;
    });
    worker = new Worker(new URL('../worker.ts', import.meta.url), { type: 'module' });
    engine = new PreviewEngine(worker, deadline, timeoutMs);
    worker.postMessage({ ty: 'wasmData', backend, wasmData: module, variantFlags: 0 } satisfies UiRequest);
    await engine.event('workerIsReady');
    const canvas = new OffscreenCanvas(size[0], size[1]);
    worker.postMessage({ ty: 'init', canvas, devicePixelRatio: 1, tick: 'raf' } satisfies UiRequest, [canvas]);
    await engine.event('enginePrepared');
    const ready = engine.event('scopeReady');
    ready.catch(() => {});
    await engine.request({ ty: 'documentLoad', text });
    if ((await engine.command({ op: 'scope_log', since: Number.MAX_SAFE_INTEGER })).pending) await ready;
    const applied = await engine.command({ op: 'tx_apply', request_json: JSON.stringify({ label: 'preview', intents: JSON.parse(request.intents) }) });
    if (!applied.ok) return fail(applied.errors ?? [{ message: applied.error ?? 'rejected' }], version);
    const supplied = new Set<string>();
    const textures = async (source: string) => {
      if (!readAsset) return;
      for (const hash of await engine!.command({ op: 'image_demand', source })) {
        if (supplied.has(hash)) continue;
        const bytes = await bounded(readAsset(hash));
        if (!bytes) throw new Error(`Missing image asset ${hash}`);
        await engine!.command({ op: 'image_asset', hash, png: encodeBase64(bytes) });
        supplied.add(hash);
      }
    };
    const aliases: Record<string, string> = applied.aliases ?? {};
    const answers: PreviewShotAnswer[] = [];
    for (const shot of shots) {
      answers.push(await shoot(engine, aliases, size, say, shot, textures));
      // A deadline may leave usable shots. A document switch invalidates all of them.
      revision?.throwIfAborted();
    }
    return batch
      ? { ok: answers.every((a) => a.ok), version, shots: answers }
      : { ...answers[0], version };
  } catch (e) {
    return fail([{ message: say(e) }], version);
  } finally {
    clearTimeout(timer);
    engine?.close();
    worker?.terminate();
  }
}

async function shoot(
  engine: PreviewEngine,
  aliases: Record<string, string>,
  size: [number, number],
  say: (e: unknown) => string,
  shot: PreviewShot,
  textures: (source: string) => Promise<void>,
): Promise<PreviewShotAnswer> {
  try {
    const source = aliases[shot.source] ?? shot.source;
    const caughtUp = caughtUpRule();
    await engine.until(async () => {
      const r = await engine.command({ op: 'settled', nodes: [] });
      if (r?.ok === false) throw new Error(r.error ?? 'settled failed');
      return caughtUp(r);
    });
    await textures(source);
    const options: CaptureOptions = {
      ...(shot.region ? { region: shot.region } : {}),
      ...(shot.density !== undefined ? { density: shot.density } : {}),
    };
    const picture = await engine.fonts.capture(engine.deadline, () => capturePicture(
      (command) => engine.request({ ty: 'documentCall', ...documentArguments(command) }),
      source, engine.deadline, options,
    ));
    const { node, frame, pixels, ...image } = picture;
    const page = frame?.dims === '3d' ? null : await engine.command({ op: 'spatial_query', query_json: JSON.stringify({ in: node ?? source, report: size }) });
    const findings = page && page.ok !== false && (page.overlapCount || page.clippedCount || page.pastEdge?.length || page.largestEmpty);
    return { ok: true, image, ...(frame ? { frame } : {}), ...(pixels ? { pixels } : {}), ...(findings ? { layout: page } : {}) };
  } catch (e) {
    return { ok: false, errors: [{ message: say(e) }] };
  }
}

type Reply = Extract<UiEvent, { requestId: number }>;

/** Preview worker transport backed by shared `PendingRequests` and event waiters. */
interface PreviewReplies {
  scope_log: ScopeLogReply;
  tx_apply: ApplyReply;
  image_demand: string[];
  image_asset: unknown;
  settled: Settled & { ok?: boolean; error?: string };
  spatial_query: LayoutReport;
}

class PreviewEngine {
  private pending = new PendingRequests();
  private waiters = new Map<string, { resolve: () => void; reject: (e: Error) => void }>();
  private failed: Error | null = null;
  readonly fonts = new CaptureFonts();

  private readonly expire = () => this.fail(new Error('deadline'));

  constructor(private readonly worker: Worker, readonly deadline: AbortSignal, private readonly timeoutMs: number) {
    this.pending.attach(1);
    worker.onmessage = (e: MessageEvent<UiEvent>) => this.receive(e.data);
    worker.onerror = (e) => this.fail(new Error(e.message || 'the preview worker failed'));
    if (deadline.aborted) this.expire();
    else deadline.addEventListener('abort', this.expire, { once: true });
  }

  close() {
    this.deadline.removeEventListener('abort', this.expire);
    this.worker.onmessage = null;
    this.worker.onerror = null;
    this.fail(new Error('the preview ended'));
  }

  private wake(key: string) {
    const w = this.waiters.get(key);
    if (w) { this.waiters.delete(key); w.resolve(); }
  }

  private receive(data: UiEvent) {
    if (data.ty === 'runtimeError') return this.fail(new Error(data.error));
    if (data.ty === 'fontsLoaded') {
      this.fonts.update(data.pending ?? 0);
      return;
    }
    if ('requestId' in data && typeof data.requestId === 'number') {
      const r = data as Reply;
      const err = 'error' in r && r.ok === false ? (r.error || 'engine request failed') : undefined;
      this.pending.settle(r.requestId, 1, 'text' in r ? r.text : undefined, err);
      return;
    }
    this.wake(data.ty);
    if (data.ty === 'stateChanged' || data.ty === 'documentChanged') this.wake('step');
  }

  private fail(error: Error) {
    this.failed ??= error;
    this.fonts.update(0);
    this.pending.dispose(this.failed.message);
    for (const w of this.waiters.values()) w.reject(this.failed);
    this.waiters.clear();
  }

  event(key: 'workerIsReady' | 'enginePrepared' | 'scopeReady' | 'step'): Promise<void> {
    if (this.failed) return Promise.reject(this.failed);
    return new Promise((resolve, reject) => this.waiters.set(key, { resolve, reject }));
  }

  request(message: { ty: 'documentLoad'; text: string } | { ty: 'documentCall'; fn: string; args: unknown[] }): Promise<string> {
    if (this.failed) return Promise.reject(this.failed);
    return this.pending.request(
      (requestId) => this.worker.postMessage({ ...message, requestId } satisfies UiRequest),
      this.timeoutMs,
    );
  }

  async command<C extends Extract<DocumentCommand, { op: keyof PreviewReplies }>>(command: C): Promise<PreviewReplies[C['op']]> {
    return JSON.parse(await this.request({ ty: 'documentCall', ...documentArguments(command) }));
  }

  /** Re-check `done` on engine state events (25 ms fallback when silent) until it holds or fails. */
  async until(done: () => Promise<boolean>) {
    while (!(await done())) {
      if (this.failed) throw this.failed;
      let timer: ReturnType<typeof setTimeout> | undefined;
      try {
        await Promise.race([
          this.event('step'),
          new Promise<void>((resolve) => { timer = setTimeout(resolve, 25); }),
        ]);
      } finally {
        clearTimeout(timer);
        this.waiters.delete('step');
      }
    }
  }
}
