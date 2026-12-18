import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ModelLoader, type QueryRequest } from '../src-ui/runtime/model_loader';
import { traceAck, type TraceEvent } from '../src-ui/runtime/model_trace';

/** The opt-in model trace (bitter-lesson mission M2): off, it records nothing
 *  and the worker is not asked to report; on, it records what the engine
 *  asked, each batch and how many are outstanding, the worker's report, which
 *  answers were delivered or dropped as superseded, and the engine's reply. */

const trace = (globalThis as any).__ironModelTrace as { start(): void; stop(): void; take(): TraceEvent[] };
const job = (node: string, seq: number, input: unknown = { L: seq }): QueryRequest => ({ node, seq, model: 'code:js', source: 'function run(){ return {} }', input });

type Posted = { batch: number; trace?: boolean; jobs: { node: string }[] };
function withWorker(body: (workers: { posted: Posted[]; onmessage: ((e: { data: unknown }) => void) | null }[]) => Promise<void> | void) {
  const workers: { posted: Posted[]; onmessage: ((e: { data: unknown }) => void) | null }[] = [];
  const original = (globalThis as { Worker?: unknown }).Worker;
  (globalThis as { Worker?: unknown }).Worker = class {
    posted: Posted[] = [];
    onmessage: ((e: { data: unknown }) => void) | null = null;
    onerror = null;
    constructor() { workers.push(this); }
    postMessage(m: Posted) { this.posted.push(m); }
    terminate() {}
  };
  return Promise.resolve(body(workers)).finally(() => {
    (globalThis as { Worker?: unknown }).Worker = original;
    trace.stop();
    trace.take();
  });
}

test('off, the trace records nothing and asks the worker for no reports', () => withWorker((workers) => {
  const loader = new ModelLoader(() => {});
  loader.request([job('#B', 1)]);
  assert.equal(workers[0].posted[0].trace, undefined);
  assert.deepEqual(trace.take(), []);
  loader.dispose();
}));

test('on, it records requests, batches, the worker report, delivery and supersession', () => withWorker(async (workers) => {
  trace.start();
  const answers: [string, number][] = [];
  const loader = new ModelLoader((node, seq) => answers.push([node, seq]));
  loader.request([job('#B', 1)]);
  loader.request([job('#B', 2), { ...job('#J', 7, { d: { big: [1, 2] } }), links: [{ field: 'd', node: '#B', path: ['data'] }] }]);
  const w = workers[0];
  const [first, second] = w.posted;
  assert.equal(first.trace, true, 'the worker is asked to report each job');
  const report = { t: 1, node: '#B', memo: false, stateful: false, runMs: 2, normaliseMs: 1, totalMs: 3, bytes: 100, inputBytes: 8, inputHash: 'h:8', linked: [] };
  w.onmessage?.({ data: { batch: first.batch, trace: report } });
  w.onmessage?.({ data: { batch: first.batch, result: { node: '#B', ok: true, payload: { data: 1 } } } });
  w.onmessage?.({ data: { batch: second.batch, result: { node: '#B', ok: true, payload: { data: 2 } } } });
  assert.deepEqual(answers, [['#B', 2]], 'the superseded answer is dropped, the newer delivered');
  const events = trace.take();
  const kinds = events.map((e) => e.k);
  assert.deepEqual(kinds, ['request', 'batch', 'request', 'request', 'batch', 'eval', 'deliver', 'deliver', 'answer']);
  const [r1, b1, , r3, b2, ev, d1, d2] = events as any[];
  assert.deepEqual(r1.scalars, { L: 1 }, 'a scalar input is kept');
  assert.equal(r3.scalars, undefined, 'a structured input is not');
  assert.deepEqual(r3.links, ['#B']);
  assert.equal(b1.outstanding, 1);
  assert.equal(b2.outstanding, 2, 'both batches are in the worker');
  assert.deepEqual(b2.nodes, ['#B', '#J']);
  assert.equal(ev.batch, first.batch);
  assert.equal(ev.bytes, 100);
  assert.deepEqual([d1.dropped, d2.dropped], [true, false]);
  loader.dispose();
}));

test('the engine reply says whether it took the answer', async () => {
  trace.start();
  traceAck('#B', 3, Promise.resolve('{"taken":false}'));
  traceAck('#J', 4, Promise.reject(new Error('queue full')));
  await new Promise((r) => setTimeout(r, 0));
  const acks = trace.take() as any[];
  trace.stop();
  assert.deepEqual(acks.map((a) => [a.node, a.seq, a.taken, a.error ?? null]), [['#B', 3, false, null], ['#J', 4, null, 'Error: queue full']]);
});
