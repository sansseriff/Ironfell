// The web's code models around their worker: it is made when first needed, replaced with the document or when it
// fails, and nothing a retired one says is heard. What the runner tells it is live-runner.test.ts's.
import { afterEach, beforeEach, expect, test } from 'bun:test';
import { drain, write } from '../src-ui/runtime/answer_buffer';
import { CodeModels } from '../src-ui/runtime/code_models';
import { runOf } from '../src-ui/runtime/unpack';

class Fake {
  static made: Fake[] = [];
  static refuse: 'start' | 'send' | null = null;
  onmessage: ((e: { data: unknown }) => void) | null = null;
  onerror: ((e: { preventDefault(): void; message: string }) => void) | null = null;
  onmessageerror: (() => void) | null = null;
  runs: Uint8Array[] = [];
  ended = 0;
  constructor() { if (Fake.refuse === 'start') throw new Error('no worker'); Fake.made.push(this); }
  postMessage(m: any) { if (Fake.refuse === 'send') throw new Error('no send'); if (m instanceof Uint8Array) this.runs.push(m.slice()); }
  terminate() { this.ended++; }
  answer(text: string, run = runOf(this.runs.at(-1)!)) { this.onmessage?.({ data: { run, bytes: new TextEncoder().encode(text) } }); }
}
const real = globalThis.Worker;
let models: CodeModels, ready = 0;
beforeEach(() => { globalThis.Worker = Fake as never; Fake.made = []; Fake.refuse = null; ready = 0; models = new CodeModels(() => ready++); });
afterEach(() => { models.reset(); globalThis.Worker = real; });
let run = 0;
/** A batch of nothing, as `tell.rs` writes it. */
const give = () => models.give(new Uint8Array(new Uint32Array([++run, 0, 0]).buffer));
const said = () => models.answers(0).map((b) => new TextDecoder().decode(b));

test('one worker, made when first asked, and an answer between frames says so', () => {
  expect(Fake.made.length).toBe(0);
  give();
  expect(Fake.made.length).toBe(1);
  Fake.made[0].answer('one');
  give();
  Fake.made[0].answer('two');
  expect([said(), ready, Fake.made.length]).toEqual([['one', 'two'], 2, 1]);
});

test('a document replaced takes its worker with it, busy or idle, and a late answer is nothing', () => {
  give();
  const [old] = Fake.made, late = old.onmessage!;
  models.reset();
  expect(old.ended).toBe(1);
  give();
  late({ data: { run: run - 1, bytes: new TextEncoder().encode('late') } });
  Fake.made[1].answer('new');
  expect(said()).toEqual(['new']);
  models.reset();
  expect([Fake.made[1].ended, Fake.made.length]).toEqual([1, 2]);
});

test('a worker that cannot start, be told, or be understood is lost once, and the next batch gets another', () => {
  for (const how of ['start', 'send', 'error', 'decode'] as const) {
    Fake.refuse = how === 'start' || how === 'send' ? how : null;
    give();
    const w = Fake.made.at(-1);
    if (how === 'error') w!.onerror!({ preventDefault() {}, message: 'startup failed' });
    if (how === 'decode') w!.onmessageerror!();
    const told = said();
    expect([how, told.length, /sandbox failed: .*(no worker|no send|startup failed|could not decode)/.test(told[0])]).toEqual([how, 1, true]);
    Fake.refuse = null;
    give();
    Fake.made.at(-1)!.answer(how);
    expect(said()).toEqual([how]);
    models.reset();
  }
});

test('answers in shared memory come out in order and once, and one too big leaves the others', () => {
  const memory = new SharedArrayBuffer(128), of = (...b: number[]) => Uint8Array.from(b);
  expect([write(memory, 1, of(1, 2, 3)), write(memory, 2, of(4)), write(memory, 3, new Uint8Array(500)), write(memory, 4, of())]).toEqual([true, true, false, true]);
  expect(drain(memory).map((a) => [a.run, [...a.bytes]])).toEqual([[1, [1, 2, 3]], [2, [4]], [4, []]]);
  expect(drain(memory)).toEqual([]);
});
