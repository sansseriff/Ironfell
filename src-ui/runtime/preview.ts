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
import { PRESENTATION_SIZE, type Box, type CaptureFrame, type CaptureOptions, type CapturePixels } from '../model/capture-frame';
import { readyPicture } from './ready_picture';
import { encodeBase64 } from './image_decode';
type AssetReader = (hash: string) => Promise<Uint8Array | null>;
import { snapshotVersion } from './scope_storage';
import { caughtUpRule } from '../model/code-tools';
import { DetachedEngine } from './detached_engine';

/** `op` indexes the intent a `tx_apply` error is about. */
export type PreviewError = { op?: number | null; message: string };

export interface PreviewRequest {
  /** The transaction's intents, as `tx_apply` reads them (JSON). */
  intents: string;
  /** A composition id, name, or an alias (`$n3`) the intents make. */
  composition: string;
  /** The theme to picture it in (`CaptureOptions.theme`); default light. */
  theme?: 'light' | 'dark';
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
  /** The theme to picture it in (`CaptureOptions.theme`); default light. */
  theme?: 'light' | 'dark';
  /** As the reader of this narrative (id, name or alias) sees it after `step` of its steps; 0: before the first. */
  narrative?: string;
  step?: number;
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

/** A preview's layout report viewport unless given: the presentation frame. */
export const PREVIEW_DEFAULT: [number, number] = PRESENTATION_SIZE;
const MIN_EDGE = 64;
const MAX_EDGE = 2048;
export const PREVIEW_DEADLINE_MS = 45_000;
export const PREVIEW_SHOT_MS = 15_000;
export const PREVIEW_MAX_SHOTS = 8;

export function previewSize(width?: number, height?: number): [number, number] {
  const edge = (v: number | undefined, d: number) => Math.round(Math.min(MAX_EDGE, Math.max(MIN_EDGE, Number.isFinite(v) ? v! : d)));
  return [edge(width, PREVIEW_DEFAULT[0]), edge(height, PREVIEW_DEFAULT[1])];
}

const SINGLE_KEYS = new Set(['intents', 'composition', 'theme', 'width', 'height']);
const BATCH_KEYS = new Set(['intents', 'shots', 'width', 'height']);
const SHOT_KEYS = new Set(['source', 'region', 'density', 'theme', 'narrative', 'step']);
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
      : `unknown option ${JSON.stringify(k)} (a preview takes intents, ${batch ? 'shots' : 'composition, theme'}, width, height)`);
  }
  const badTheme = (t: unknown) => t !== undefined && t !== 'light' && t !== 'dark';
  if (!batch) {
    const { composition, theme } = request as PreviewRequest;
    if (typeof composition !== 'string' || !composition) problems.push('composition: pass a composition id, name or alias');
    if (badTheme(theme)) problems.push("theme: pass 'light' or 'dark'");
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
      problems.push(`${at}: unknown option ${JSON.stringify(k)} (a shot takes source, region, density, theme, narrative, step${k === 'time' ? '; time is not supported yet' : ''})`);
    }
    if (typeof shot.source !== 'string' || !shot.source) problems.push(`${at}.source: pass a composition id, name or alias`);
    const r = shot.region;
    if (r !== undefined && !(Array.isArray(r) && r.length === 4 && r.every(Number.isFinite) && r[0] < r[2] && r[1] < r[3])) {
      problems.push(`${at}.region: pass [x0, y0, x1, y1], finite, x0 < x1, y0 < y1`);
    }
    const d = shot.density;
    if (d !== undefined && !(typeof d === 'number' && Number.isFinite(d) && d > 0)) problems.push(`${at}.density: pass a finite number > 0`);
    if ((shot.narrative === undefined) !== (shot.step === undefined) || (shot.step !== undefined && !(Number.isInteger(shot.step) && shot.step >= 0))) problems.push(`${at}: narrative and step go together; step is how many of its steps have been read, from 0`);
    if (badTheme(shot.theme)) problems.push(`${at}.theme: pass 'light' or 'dark'`);
  });
  return problems;
}

let queue: Promise<unknown> = Promise.resolve();

/** Run one preview after any already running; `snapshot` is read when its turn comes.
 *  Invalid requests fail immediately without queueing or reading the document. */
export function runPreview(snapshot: () => Promise<string>, request: PreviewRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewAnswer>;
export function runPreview(snapshot: () => Promise<string>, request: PreviewBatchRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewBatchAnswer>;
export function runPreview(snapshot: () => Promise<string>, request: PreviewRequest | PreviewBatchRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewAnswer | PreviewBatchAnswer>;
export function runPreview(snapshot: () => Promise<string>, request: PreviewRequest | PreviewBatchRequest, deadlineMs?: number, readAsset?: AssetReader, revision?: AbortSignal): Promise<PreviewAnswer | PreviewBatchAnswer> {
  const batch = isBatch(request);
  const problems = previewProblems(request);
  if (problems.length) {
    const errors = problems.map((message) => ({ message }));
    return Promise.resolve(batch ? { ok: false, shots: [], errors } : { ok: false, errors });
  }
  let started = false;
  const run = queue.then(() => {
    started = true;
    return previewOnce(snapshot, request, batch, deadlineMs, readAsset, revision);
  });
  queue = run.catch(() => {});
  if (!revision) return run;
  // A queued request can retire immediately even while a different document renders.
  return new Promise((resolve, reject) => {
    const cancel = () => {
      if (started) return; // the active worker disposes itself before returning
      const errors = [{ message: 'document changed during preview' }];
      resolve(batch ? { ok: false, shots: [], errors } : { ok: false, errors });
    };
    if (revision.aborted) cancel();
    else revision.addEventListener('abort', cancel, { once: true });
    run.finally(() => revision.removeEventListener('abort', cancel)).then(resolve, reject);
  });
}

async function previewOnce(
  snapshot: () => Promise<string>,
  request: PreviewRequest | PreviewBatchRequest,
  batch: boolean,
  deadlineMs?: number,
  readAsset?: AssetReader,
  revision?: AbortSignal,
): Promise<PreviewAnswer | PreviewBatchAnswer> {
  const size = previewSize(request.width, request.height);
  const shots: PreviewShot[] = batch ? (request as PreviewBatchRequest).shots : [{ source: (request as PreviewRequest).composition, theme: (request as PreviewRequest).theme }];
  const timeoutMs = deadlineMs ?? PREVIEW_DEADLINE_MS + (shots.length - 1) * PREVIEW_SHOT_MS;
  const controller = new AbortController();
  const deadline = revision ? AbortSignal.any([controller.signal, revision]) : controller.signal;
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  let expire!: () => void;
  const expired = new Promise<never>((_, reject) => {
    expire = () => reject(new Error('deadline'));
    deadline.addEventListener('abort', expire, { once: true });
  });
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
  let engine: DetachedEngine | null = null;
  try {
    deadline.throwIfAborted();
    const text = await bounded(snapshot());
    version = snapshotVersion(text);
    const { prefetchWasm, forgetWasm } = await bounded(import('./wasm_loader'));
    const compiling = prefetchWasm();
    const module = await bounded(compiling).catch((e) => {
      if (controller.signal.aborted) forgetWasm(compiling);
      throw e;
    });
    engine = new DetachedEngine(deadline, timeoutMs);
    await engine.start(module, size);
    const ready = engine.event('scopeReady');
    ready.catch(() => {});
    await engine.request({ ty: 'documentLoad', text });
    if ((await engine.command({ op: 'scope_log', since: Number.MAX_SAFE_INTEGER })).pending) await ready;
    const { instance } = await engine.command({ op: 'version' });
    const applied = await engine.command({ op: 'tx_apply', instance, request: { label: 'preview', intents: JSON.parse(request.intents), expect_version: null } });
    if (!applied.ok) return fail(applied.errors ?? [{ message: applied.error ?? 'rejected' }], version);
    const textures = textureLoader(engine, readAsset && (hash => bounded(readAsset(hash))));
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
    deadline.removeEventListener('abort', expire);
    engine?.close();
    controller.abort();
  }
}

async function shoot(
  engine: DetachedEngine,
  aliases: Record<string, string>,
  size: [number, number],
  say: (e: unknown) => string,
  shot: PreviewShot,
  textures: (source: string) => Promise<void>,
): Promise<PreviewShotAnswer> {
  try {
    const source = aliases[shot.source] ?? shot.source;
    const options: CaptureOptions = {
      ...(shot.region ? { region: shot.region } : {}),
      ...(shot.density !== undefined ? { density: shot.density } : {}),
      theme: shot.theme ?? 'light',
    };
    if (shot.narrative !== undefined) {
      const source = aliases[shot.narrative] ?? shot.narrative, text = await engine.command({ op: 'narrative_read', source });
      if (!text.ok) throw new Error(text.error);
      if (shot.step! > text.steps.length) throw new Error(`the narrative has no step ${shot.step}`);
      const read = await engine.command({ op: 'narrative_at', source, step: text.steps[shot.step! - 1]?.id ?? '', far: 1 });
      if (!read.ok) throw new Error(read.error);
      if (read.errors.length) throw new Error(read.errors.join('; '));
    } else await engine.command({ op: 'narrative_stop', source: '' });
    const picture = await detachedPicture(engine, source, options, textures);
    const { node, frame, pixels, version: _scratchVersion, ...image } = picture;
    const page = frame?.dims === '3d' ? null : await engine.command({ op: 'spatial_query', query: { in: node ?? source, report: size } });
    const findings = page && page.ok !== false && (page.overlapCount || page.clippedCount || page.pastEdge?.length || page.largestEmpty);
    return { ok: true, image, ...(frame ? { frame } : {}), ...(pixels ? { pixels } : {}), ...(findings ? { layout: page } : {}) };
  } catch (e) {
    return { ok: false, errors: [{ message: say(e) }] };
  }
}

export function textureLoader(engine: DetachedEngine, readAsset?: AssetReader) {
  const supplied = new Set<string>();
  return async (source: string) => {
    if (!readAsset) return;
    for (const hash of await engine.command({ op: 'image_demand', source })) {
      if (supplied.has(hash)) continue;
      const bytes = await readAsset(hash);
      if (!bytes) throw new Error(`Missing image asset ${hash}`);
      await engine.command({ op: 'image_asset', hash, png: encodeBase64(bytes) });
      supplied.add(hash);
    }
  };
}

export async function detachedPicture(engine: DetachedEngine, source: string, options: CaptureOptions, textures: (source: string) => Promise<void>) {
  // This engine is not the app's: it shows whichever theme the picture asks for
  // (light unless told), and its tokens switch before the readiness reads below.
  engine.post({ ty: 'theme', dark: options.theme === 'dark' });
  return readyPicture({
    call: command => engine.call(command),
    fonts: engine.fonts,
    textures,
    models: async () => {
      const caughtUp = caughtUpRule();
      await engine.until(async () => {
        const r = await engine.command({ op: 'settled_page', source });
        if (r?.ok === false) throw new Error(r.error ?? 'settled failed');
        return caughtUp(r);
      });
    },
  }, source, options, engine.signal);
}
