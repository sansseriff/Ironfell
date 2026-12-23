/**
 * The sandbox a code model's program runs in (plans/specs/code-model-experiment.md
 * §2.4): a module worker with no DOM, network or storage. It compiles each
 * source once, runs `run(inputs, ui, state)` for each job of a batch in
 * order, and answers plain JSON: `{ data, scene }`, the scene flattened and
 * normalised into the records the scene group's template draws (`scene.ts`
 * says their shape).
 *
 * The kernel runtime (bitter-lesson `BL-4`): a batch is upstream first, and a
 * job's links name which inputs read an upstream model's `data`, so a model
 * downstream of one that just ran reads its new data in the same batch. A
 * model with no declared `state` is memoised on its input; one that declares
 * `state` keeps it between runs and gets a fresh one when its source or an
 * input named in `resetOn` changes.
 */
import { normaliseScene, tokensOf, ui, type Tokens } from '../model/scene';
import { StrokeInputs } from './stroke_inputs';
import { write } from './answer_buffer';

type Job = { node: string; source: string; input: unknown; links: { field: string; node: string; path: string[] }[]; action?: { name: string; args: unknown; preview: boolean } };
type Batch = { batch: number; jobs: Job[]; trace?: boolean };
/** What the opt-in trace (`model_trace.ts`) learns about one job. */
type Info = { memo: boolean; stateful: boolean; runMs: number; normaliseMs: number; bytes: number; inputBytes: number; inputHash: string; ports?: Record<string, string> };

const send = postMessage.bind(globalThis);
const steer = (name: string, instead: string) => () => {
  throw new Error(`${name} is not available in a code model: ${instead}`);
};
// Nothing a model may reach outside its inputs: no network, storage or messaging.
for (const name of ['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource', 'importScripts', 'indexedDB', 'caches', 'BroadcastChannel', 'postMessage', 'close']) {
  try { Object.defineProperty(globalThis, name, { value: steer(name, 'a model computes from its inputs only'), configurable: false }); } catch { /* not present */ }
}
for (const name of ['setInterval', 'setTimeout', 'requestAnimationFrame']) {
  try { Object.defineProperty(globalThis, name, { value: steer(name, 'a model is a function of its inputs; it reruns when they change'), configurable: false }); } catch { /* not present */ }
}
(globalThis as any).window = new Proxy({}, { get: steer('window', 'return scene items from run(); there is no DOM') });
(globalThis as any).document = new Proxy({}, { get: steer('document', 'return scene items from run(); there is no DOM') });

type Run = (inputs: unknown, ui: unknown, state: unknown) => unknown;
type Action = (args: unknown, inputs: unknown, state: unknown) => unknown;
type Model = { run: Run; state?: unknown; resetOn?: string[]; actions?: Record<string, Action> };
const compiled = new Map<string, Model>();

function compile(source: string): Model {
  const hit = compiled.get(source);
  if (hit) return hit;
  // `export default defineModel({ run })`, `export default function run`, or a bare `function run`.
  const body = source
    .replace(/export\s+default\s+function\s*(\w*)\s*\(/, (_m, n) => `__model = function ${n || 'run'}(`)
    .replace(/export\s+default\s+/, '__model = ')
    .replace(/^\s*export\s+/gm, '');
  // `defineModel(…)` registers the model wherever it is called, exported or not.
  const factory = new Function(`"use strict"; let __model; const defineModel = (m) => (__model = m); ${body}\n; return __model ?? (typeof run === 'function' ? run : undefined);`);
  const made = factory() as Run | Model | undefined;
  const model = typeof made === 'function' ? { run: made } : made;
  if (typeof model?.run !== 'function') throw new Error('a code model defines run(inputs, ui): function run(inputs, ui) { return { data, scene } }');
  if (model.resetOn !== undefined && !(Array.isArray(model.resetOn) && model.resetOn.every((k) => typeof k === 'string'))) {
    throw new Error("resetOn lists input names: defineModel({ state, resetOn: ['seed'], run })");
  }
  if (model.actions !== undefined && !(typeof model.actions === 'object' && model.actions && Object.values(model.actions).every((a) => typeof a === 'function'))) {
    throw new Error('actions maps names to functions: defineModel({ actions: { paint(args, inputs, state) { … } }, run })');
  }
  if (compiled.size > 64) compiled.clear();
  compiled.set(source, model);
  return model;
}

/** The inputs as the program sees them: `_kinds` marks the overrides
 *  records, which read `{}` until a drag writes one. `_ui` is Iron's, not the
 *  program's: the theme's token colours and the box layout gave the model
 *  (`uiOf`), wired as an input so a theme switch or a resize reruns it. */
function inputsOf(input: unknown): Record<string, unknown> {
  const rec = (input && typeof input === 'object' ? input : {}) as Record<string, unknown>;
  const kinds = (rec._kinds ?? {}) as Record<string, string>;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(rec)) {
    if (k === '_kinds' || k === '_ui') continue;
    out[k] = kinds[k] === 'overrides' && (typeof v !== 'object' || v === null || Array.isArray(v)) ? {} : v;
  }
  return out;
}

/** What `_ui` carries: token colours for `'@name'` scene colours, and `ui.size`. */
function uiOf(input: unknown): { tokens: Tokens; size: { width: number; height: number } } {
  const u = ((input && typeof input === 'object' ? (input as Record<string, unknown>)._ui : null) ?? {}) as { tokens?: unknown; size?: unknown };
  const sz = Array.isArray(u.size) ? u.size : [];
  const num = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : 0);
  return { tokens: tokensOf(u.tokens), size: { width: num(sz[0]), height: num(sz[1]) } };
}

/** Per node: the last answer of a stateless model, keyed by source and
 *  input; the state of a stateful one, and what resets it. */
const memo = new Map<string, { key: string; payload: unknown; bytes: number }>();
const strokes = new StrokeInputs();
const states = new Map<string, { source: string; reset: string; state: unknown }>();

function freshState(model: Model): unknown {
  const s = typeof model.state === 'function' ? (model.state as () => unknown)() : model.state;
  return s === undefined ? {} : structuredClone(s);
}

function runJob(job: Job, inputs: Record<string, unknown>, info?: Info): { ok: boolean; payload: unknown } {
  const started = performance.now();
  const model = compile(job.source);
  const stateful = model.state !== undefined;
  const own = uiOf(job.input);
  // Stateful producers cannot hit the memo. Only their reset inputs need a key.
  const key = stateful && !info ? '' : JSON.stringify(inputs) + JSON.stringify((job.input as Record<string, unknown> | null)?._ui ?? null);
  if (info) {
    info.stateful = stateful; info.inputBytes = key.length; info.inputHash = hash(key);
    // Per input port, so the trace can say which port changed between runs.
    info.ports = Object.fromEntries(Object.entries(inputs).map(([k, v]) => [k, hash(JSON.stringify(v) ?? '')]));
  }
  let state: unknown;
  if (stateful) {
    const reset = JSON.stringify((model.resetOn ?? []).map((k) => inputs[k]));
    let held = states.get(job.node);
    if (!held || held.source !== job.source || held.reset !== reset) {
      held = { source: job.source, reset, state: freshState(model) };
      states.set(job.node, held);
    }
    state = held.state;
  }
  // An action (bitter-lesson BL-5) changes the model's state, and may set
  // inputs (`set`), which the engine writes as one undo step; then the model
  // runs again, so what it draws follows.
  let writes: object | undefined;
  if (job.action) {
    const act = model.actions && Object.hasOwn(model.actions, job.action.name) && model.actions[job.action.name];
    if (typeof act !== 'function') throw new Error(`the model has no action ${JSON.stringify(job.action.name)}; it has ${Object.keys(model.actions ?? {}).join(', ') || 'none'} (defineModel({ actions: { ${job.action.name}(args, inputs, state) { … } }, run }))`);
    const r = act(job.action.args, inputs, state) as { set?: unknown } | undefined;
    writes = strokes.apply(job, job.action, r?.set);
    memo.delete(job.node);
  }
  const preview = strokes.current(job);
  if (preview || writes) inputs = { ...inputs, ...(preview ?? writes) };
  const extra = job.action ? { action: job.action.name, ...(writes ? { writes } : {}) } : {};
  if (!stateful) {
    states.delete(job.node);
    const hit = memo.get(job.node);
    if (hit && hit.key === job.source + '\u0000' + key) {
      if (info) { info.memo = true; info.bytes = hit.bytes; }
      return { ok: true, payload: { ...(hit.payload as object), ...extra } };
    }
  }
  // ui.size: the box layout gave it (0 where nothing set one); the rest is the shared ui.
  const result = model.run(inputs, Object.assign(Object.create(ui), { size: own.size }), state) as { data?: unknown; scene?: unknown; size?: unknown } | undefined;
  const ran = info ? performance.now() : 0;
  const data = result && typeof result === 'object' && ('data' in result || 'scene' in result || 'size' in result) ? (result.data ?? {}) : (result ?? {});
  const { scene, rasters, lines, warnings, pointXY } = normaliseScene(result && typeof result === 'object' && 'scene' in result ? result.scene : [], Object.keys(inputs), model.actions ?? {}, own.tokens);
  const rawSize = result && typeof result === 'object' ? result.size : undefined;
  const size = Array.isArray(rawSize) && rawSize.length >= 2 && Number.isFinite(rawSize[0]) && Number.isFinite(rawSize[1]) && rawSize[0] > 0 && rawSize[1] > 0
    ? { w: Number(rawSize[0]), h: Number(rawSize[1]) }
    : rawSize && typeof rawSize === 'object' && Number.isFinite((rawSize as any).width) && Number.isFinite((rawSize as any).height) && (rawSize as any).width > 0 && (rawSize as any).height > 0
      ? { w: Number((rawSize as any).width), h: Number((rawSize as any).height) }
      : undefined;
  // Through JSON: what Rust reads, and an early error for what is not data.
  const normalised = performance.now();
  const text = JSON.stringify({ data, scene, rasters, lines, ...(size ? { size } : {}), ms: normalised - started, warnings });
  const payload = JSON.parse(text);
  if (pointXY?.length) payload.pointXY = pointXY;
  const bytes = text.length + (pointXY?.byteLength ?? 0);
  if (info) { info.runMs = ran - started; info.normaliseMs = normalised - ran; info.bytes = bytes; }
  if (stateful || job.action || preview) memo.delete(job.node);
  else memo.set(job.node, { key: job.source + '\u0000' + key, payload, bytes });
  return { ok: true, payload: { ...payload, ...extra } };
}

/** FNV-1a of a memo key, so the trace can tell repeated inputs apart without carrying them. */
function hash(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
  return (h >>> 0).toString(16) + ':' + s.length;
}

/** The value at `path` in an upstream model's data. */
function at(data: unknown, path: string[]): unknown {
  let v = data;
  for (const k of path) v = v && typeof v === 'object' ? (v as Record<string, unknown>)[k] : undefined;
  return v;
}

/** Where answers go first, when the engine can wait for them (`BL-11` step 3). */
let shared: SharedArrayBuffer | null = null;

// An unreadable input has no usable batch ID. Report it through the
// worker error channel so the host retires this generation.
self.onmessageerror = () => { throw new Error('could not decode code model request'); };

self.onmessage = (e: MessageEvent<Batch | { shared: SharedArrayBuffer }>) => {
  if ('shared' in e.data) { shared = e.data.shared; return; }
  const { batch, jobs, trace } = e.data;
  /** The data of each model that ran in this batch, for the links downstream. */
  const fresh = new Map<string, unknown>();
  for (const job of jobs) {
    send({ batch, started: job.node });
    let result: { node: string; ok: boolean; payload: unknown };
    try {
      const inputs = inputsOf(job.input);
      const linked: string[] | undefined = trace ? [] : undefined;
      for (const l of job.links) if (fresh.has(l.node)) { inputs[l.field] = at(fresh.get(l.node), l.path); linked?.push(l.field); }
      const t0 = trace ? performance.now() : 0;
      const info: Info | undefined = trace ? { memo: false, stateful: false, runMs: 0, normaliseMs: 0, bytes: 0, inputBytes: 0, inputHash: '' } : undefined;
      const r = runJob(job, inputs, info);
      if (info) send({ batch, trace: { t: performance.timeOrigin + performance.now(), node: job.node, ...info, totalMs: performance.now() - t0, linked } });
      fresh.set(job.node, (r.payload as { data: unknown }).data);
      result = { node: job.node, ...r };
    } catch (error) {
      const message = error instanceof Error ? `${error.name}: ${error.message}${error.stack ? `\n${error.stack.split('\n').slice(1, 3).join('\n')}` : ''}` : String(error);
      result = { node: job.node, ok: false, payload: message };
    }
    // Through the buffer when it fits (a message pokes the engine to drain it), else as a message.
    if (shared && write(shared, { batch, result })) send({ batch, poke: true });
    else send({ batch, result });
  }
};
