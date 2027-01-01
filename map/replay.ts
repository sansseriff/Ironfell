// The JavaScript half of `recorded.json`: the bytes that Rust sent, given to the worker's own code (`LiveModels`) once more, with every signal watched.
//   replay(moments)  each moment, and after each 'told' a moment 'worker': which signals were written, which computed and effects ran, in order.
// It throws if the bytes that come back are other than those Rust got. It has to be the first in its process to load the worker's code: a test runs it in one of its own.
import { plugin } from 'bun';
import * as real from '../node_modules/alien-signals/esm/index.mjs';

export type Node = { id: number; kind: 'signal' | 'computed' | 'effect'; reads: Set<number>; value?: unknown };
export type Did = { id: number; what: 'written' | 'ran'; value?: unknown };
let nodes: Node[] = [], did: Did[] = [], running: Node[] = [];
const watched = (kind: Node['kind']) => { const n: Node = { id: nodes.length, kind, reads: new Set() }; nodes.push(n); return n; }, read = (n: Node) => { running.at(-1)?.reads.add(n.id); };
const run = <T>(n: Node, f: () => T): T => { running.push(n); n.reads.clear(); const mine: Did = { id: n.id, what: 'ran' }; did.push(mine); try { return (mine.value = n.value = f()) as T; } finally { running.pop(); } };
plugin({ name: 'watched signals', setup(build) { build.module('alien-signals', () => ({ loader: 'object', exports: {
  ...real,
  signal: (v: unknown) => { const n = watched('signal'), s = real.signal(v); n.value = v; return (...a: unknown[]) => { if (!a.length) { read(n); return s(); } n.value = a[0]; did.push({ id: n.id, what: 'written', value: a[0] }); s(a[0]); }; },
  computed: (f: () => unknown) => { const n = watched('computed'), c = real.computed(() => run(n, f)); return () => { read(n); return c(); }; },
  effect: (f: () => void) => { const n = watched('effect'); return real.effect(() => { run(n, f); }); },
} })); } });
const { LiveModels } = await import('../src-ui/runtime/live_models');

type Moment = { at: string; bytes?: string; [k: string]: unknown };
const bytes = (hex: string) => new Uint8Array(Buffer.from(hex, 'hex'));
export function replay(moments: Moment[]) {
  nodes = []; did = []; running = [];
  const models = new LiveModels(), out: Moment[] = [], answers: string[] = [], of: Record<string, [number, number]> = {};
  let last: string | undefined;
  for (const m of moments) {
    if (m.at === 'before' || m.at === 'told') {
      did = [];
      const batch = models.read(bytes(m.bytes!)), from = nodes.length;
      last = Buffer.from(models.run(batch)).toString('hex');
      if (m.at === 'before') { of[batch.turns.map((t) => t.node).join()] = [from, nodes.length]; continue; }
      answers.push(last);
      out.push({ ...m, batch }, { at: 'worker', node: batch.turns[0].node, did });
    } else {
      if (m.at === 'answer' && answers.shift() !== m.bytes) throw new Error('the worker says something else now than Rust was told: RECORD=1');
      out.push(m);
    }
  }
  if (!nodes.length) throw new Error('no signal is watched: the worker\'s code was loaded before map/replay.ts');
  return { moments: out, nodes: nodes.map((n) => ({ ...n, reads: [...n.reads] })), of };
}
