/**
 * The sandbox a code model's program runs in (plans/specs/code-model-experiment.md
 * §2.4): a module worker with no DOM, network or storage. It compiles each
 * source once, runs `run(inputs, ui)` on each request, and answers plain
 * JSON: `{ data, scene }`, the scene flattened and normalised into the
 * records the scene group's template draws (`scene.ts` says their shape).
 */
import { normaliseScene, ui } from '../model/scene';

type Request = { id: number; node: string; source: string; input: unknown };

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

type Program = (inputs: unknown, ui: unknown) => unknown;
const compiled = new Map<string, Program>();

function compile(source: string): Program {
  const hit = compiled.get(source);
  if (hit) return hit;
  // `export default defineModel({ run })`, `export default function run`, or a bare `function run`.
  const body = source
    .replace(/export\s+default\s+defineModel\s*\(/, '__model = defineModel(')
    .replace(/export\s+default\s+function\s*(\w*)\s*\(/, (_m, n) => `__model = function ${n || 'run'}(`)
    .replace(/export\s+default\s+/, '__model = ')
    .replace(/^\s*export\s+/gm, '');
  const factory = new Function('defineModel', `"use strict"; let __model; ${body}\n; return __model ?? (typeof run === 'function' ? run : undefined);`);
  const made = factory((m: { run: Program }) => m) as Program | { run: Program } | undefined;
  const run = typeof made === 'function' ? made : made?.run;
  if (typeof run !== 'function') throw new Error('a code model defines run(inputs, ui): function run(inputs, ui) { return { data, scene } }');
  if (compiled.size > 64) compiled.clear();
  compiled.set(source, run);
  return run;
}

/** The inputs as the program sees them: `_kinds` marks the overrides
 *  records, which read `{}` until a drag writes one. */
function inputsOf(input: unknown): Record<string, unknown> {
  const rec = (input && typeof input === 'object' ? input : {}) as Record<string, unknown>;
  const kinds = (rec._kinds ?? {}) as Record<string, string>;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(rec)) {
    if (k === '_kinds') continue;
    out[k] = kinds[k] === 'overrides' && (typeof v !== 'object' || v === null || Array.isArray(v)) ? {} : v;
  }
  return out;
}

self.onmessage = (e: MessageEvent<Request>) => {
  const { id, source, input } = e.data;
  const started = performance.now();
  try {
    const inputs = inputsOf(input);
    const result = compile(source)(inputs, ui) as { data?: unknown; scene?: unknown } | undefined;
    const data = result && typeof result === 'object' && ('data' in result || 'scene' in result) ? (result.data ?? {}) : (result ?? {});
    const { scene, warnings } = normaliseScene(result && typeof result === 'object' && 'scene' in result ? result.scene : [], Object.keys(inputs));
    // Through JSON: what Rust reads, and an early error for what is not data.
    const payload = JSON.parse(JSON.stringify({ data, scene, ms: performance.now() - started, warnings }));
    send({ id, ok: true, payload });
  } catch (error) {
    const message = error instanceof Error ? `${error.name}: ${error.message}${error.stack ? `\n${error.stack.split('\n').slice(1, 3).join('\n')}` : ''}` : String(error);
    send({ id, ok: false, payload: message });
  }
};
