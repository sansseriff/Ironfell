// A feed (plans/specs/shared-memory.md §4) between the engine and its worker: what runs in the worker, and what holds its frames.
import { afterEach, beforeEach, expect, jest, test } from 'bun:test';
import { FeedRunner, type FromFeed, type ToFeed } from '../src-ui/runtime/feed_runner';
import { Feeds } from '../src-ui/runtime/feeds';
import { Packer } from '../src-ui/runtime/pack';
import { unpackValue } from '../src-ui/runtime/unpack';

/** As `tell_value` writes it. */
const told = (v: unknown) => { const p = new Packer(); p.start(0); p.value(v); return p.taken().slice(5); };
const counts = 'defineFeed(({ x }) => { let n = 0; return () => (x() === null ? undefined : { n: ++n, x: x() }); })';

/** Workers whose messages wait till they are let through, one at a time, either way. */
let workers: FakeWorker[] = [];
class FakeWorker {
  onmessage: ((e: { data: FromFeed }) => void) | null = null;
  onerror: ((e: { message: string; preventDefault(): void }) => void) | null = null;
  in: ToFeed[] = []; out: FromFeed[] = []; ended = false; hangs = false;
  runner = new FeedRunner();
  constructor() { workers.push(this); }
  postMessage(m: ToFeed) { this.in.push(m); }
  terminate() { this.ended = true; }
  hear() { if (!this.hangs && this.in.length) this.out.push(this.runner.hear(this.in.shift()!)); }
  say() { if (this.out.length) this.onmessage!({ data: this.out.shift()! }); }
}
const real = globalThis.Worker;
beforeEach(() => { workers = []; globalThis.Worker = FakeWorker as unknown as typeof Worker; jest.useFakeTimers(); });
afterEach(() => { globalThis.Worker = real; jest.useRealTimers(); });

function engine() {
  const taken: { node: string; seq: number; frame?: any }[] = [], failed: [string, number, string][] = [];
  let woken = 0;
  const feeds = new Feeds(() => { woken++; }, (...f) => failed.push(f));
  const tick = (seen = true) => feeds.give((node, seq, bytes) => { if (seen) taken.push({ node, seq, frame: bytes.length ? unpackValue(bytes) : undefined }); return seen; });
  const run = () => { for (let i = 0; i < 9; i++) for (const w of workers) { w.hear(); w.say(); } };
  return { feeds, taken, failed, tick, run, woken: () => woken };
}

test('it makes the next frame once the last was taken, and none while nobody sees it', () => {
  const { feeds, taken, tick, run } = engine();
  feeds.request('#1', 1, counts, told({ x: 5 }));
  run(); tick(); run(); run(); tick();
  expect(taken).toEqual([{ node: '#1', seq: 1, frame: { n: 1, x: 5 } }, { node: '#1', seq: 1, frame: { n: 2, x: 5 } }]);
  for (let i = 0; i < 5; i++) { run(); tick(false); }
  jest.advanceTimersByTime(600_000);
  tick(); run(); tick();
  expect(taken.slice(2).map((t) => t.frame.n)).toEqual([3, 4]);
});

test('a frame that nobody saw is no obstacle to who asks with another input', () => {
  const { feeds, taken, tick, run, woken } = engine();
  feeds.request('#1', 1, counts, told({ x: 1 }));
  run(); tick(); run(); tick(false);
  const was = woken();
  feeds.request('#1', 2, counts, told({ x: 2 }));
  expect(woken()).toBe(was + 1);
  tick(); run(); tick();
  expect(taken.map((t) => [t.seq, t.frame.x])).toEqual([[1, 1], [1, 1], [2, 2]]);
});

test('an input keeps its kind', () => {
  const { feeds, taken, tick, run } = engine();
  feeds.request('#1', 1, 'defineFeed(({ a, b }) => () => ({ a: a().constructor.name, b: b().constructor.name, same: a() }))', told({ a: Float32Array.of(1, 2), b: [1, 2] }));
  run(); tick();
  expect(taken[0].frame).toEqual({ a: 'Float32Array', b: 'Array', same: Float32Array.of(1, 2) });
});

test('nothing is an answer: it rests until an input changes', () => {
  const { feeds, taken, tick, run } = engine();
  feeds.request('#1', 1, counts, told({ x: null }));
  run(); tick(); run(); tick();
  expect(taken).toEqual([{ node: '#1', seq: 1, frame: undefined }]);
  jest.advanceTimersByTime(600_000);
  feeds.request('#1', 2, counts, told({ x: 1 }));
  run(); tick();
  expect(taken[1]).toEqual({ node: '#1', seq: 2, frame: { n: 1, x: 1 } });
});

test('one that failed goes on when an input changes, also when it failed as it was set up', () => {
  const { feeds, taken, failed, tick, run } = engine();
  const source = `defineFeed(({ x }) => { if (x() === 1) throw new Error('at first'); return () => { if (x() === 3) throw new Error('later'); return { x: x() }; }; })`;
  [1, 2, 3, 4].forEach((x) => { feeds.request('#1', x, source, told({ x })); run(); tick(); run(); });
  expect(failed.map((f) => f.slice(1))).toEqual([[1, 'at first'], [3, 'later']]);
  expect(new Set(taken.map((t) => t.frame.x))).toEqual(new Set([2, 4]));
  expect(workers.length).toBe(1);
});

test('one that never ends is stopped, and begins again when an input changes', () => {
  const { feeds, taken, failed, tick, run } = engine();
  feeds.request('#1', 1, counts, told({ x: 1 }));
  run(); tick(); run(); tick();
  workers[0].hangs = true;
  run(); feeds.request('#1', 2, counts, told({ x: 2 }));
  jest.advanceTimersByTime(59_000);
  expect(workers[0].ended).toBe(false);
  jest.advanceTimersByTime(2_000);
  expect([workers[0].ended, failed]).toEqual([true, [['#1', 2, 'it gave no frame for 60 s and was stopped']]]);
  feeds.request('#1', 3, counts, told({ x: 3 }));
  run(); tick();
  expect(taken.at(-1)).toEqual({ node: '#1', seq: 3, frame: { n: 1, x: 3 } });
});

test('what changes while it is at work goes with the next question, as one', () => {
  const { feeds, taken, failed, tick, run } = engine();
  const source = `defineFeed(({ x }) => () => { if (x() === 1) return; if (x() === 2) throw new Error('two'); return { x: x() }; })`;
  // That it rests, or fails, for an input that was replaced meanwhile is said, and not taken for an answer to the new one.
  for (const [i, x] of [1, 2].entries()) {
    feeds.request('#1', 200 * i + 1, source, told({ x }));
    workers[0].hear();
    for (let k = 2; k < 100; k++) feeds.request('#1', 200 * i + k, source, told({ x: 10 * k }));
    expect(workers[0].in.length).toBe(0);
    workers[0].say(); tick();
    expect(workers[0].in.length).toBe(1);
    run(); tick();
    expect(taken.splice(0)).toEqual([...(i ? [] : [{ node: '#1', seq: 1, frame: undefined }]), { node: '#1', seq: 200 * i + 99, frame: { x: 990 } }]);
    feeds.request('#1', 200 * i + 100, source, told({ x: 1 }));
    run(); tick(); run(); tick(); taken.length = 0;
  }
  expect(failed).toEqual([['#1', 201, 'two']]);
});

test('whatever the order, at rest it has answered what it was asked last, and nothing of what is gone', () => {
  let s = 7;
  const dice = (n: number) => (s = (s * 48271) % 2147483647) % n;
  for (let round = 0; round < 400; round++) {
    const { feeds, taken, tick, run } = engine();
    workers = [];
    let seq = 0, last: { x: number | null; source: string } | null = null;
    for (let i = 0; i < 40; i++) {
      switch (dice(8)) {
        case 0: case 1: { const x = dice(5) || null, source = dice(4) ? last?.source ?? counts : `${counts}//${dice(3)}`; last = { x, source }; feeds.request('#1', ++seq, source, told({ x })); break; }
        case 2: tick(); break;
        case 3: tick(false); break;
        case 4: if (!dice(4)) { feeds.end('#1'); last = null; } break;
        default: { const w = workers.at(-1); if (dice(2)) w?.hear(); else if (!w?.ended) w?.say(); }
      }
    }
    taken.length = 0;
    for (let i = 0; i < 4; i++) { for (const w of workers) if (!w.ended) { while (w.in.length) w.hear(); while (w.out.length) w.say(); } tick(); }
    expect(workers.filter((w) => !w.ended).length).toBe(last ? 1 : 0);
    if (last?.x) expect(taken.at(-1)).toMatchObject({ seq, frame: { x: last.x } });
    if (!last) expect(taken).toEqual([]);
  }
});
