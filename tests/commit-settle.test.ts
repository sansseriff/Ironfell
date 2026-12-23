import { describe, expect, test } from 'bun:test';
import { makeCodeTools, waitForModels, type CodeHost } from '../src-ui/model/code-tools';

type Answer = { done: boolean; seq: number; models: { id: string; status: string; busy: boolean; published: number | null }[] };

/** A host whose `settled` subscription answers `answers` in turn, a tick apart. */
function harness(answers: Answer[]) {
  const asked: string[][] = [];
  let shown = 0, version = 1;
  const host = {
    command: async ({ op: fn }) => fn === 'tx_apply' ? { ok: true, version: version = 2, layout_pages: {}, aliases: {}, models: ['#7'] }
      : fn === 'version' ? { version, instance: 'A', scope: null } : { version, nodes: [], truncated: false, total: 0 },
    subscribe: (q: { nodes: string[] }, cb: (v: unknown) => void) => {
      asked.push(q.nodes);
      let live = true;
      const next = (i: number) => { if (live && i < answers.length) { shown = i + 1; cb(answers[i]); setTimeout(() => next(i + 1), 1); } };
      next(0);
      return () => { live = false; };
    },
    picture: async () => { throw new Error('unused'); }, preview: async () => { throw new Error('unused'); }, selection: () => [],
  } as unknown as CodeHost;
  return { tools: makeCodeTools(host), asked, shown: () => shown };
}
const model = (busy: boolean, published: number | null) => ({ id: '#7', status: busy ? 'pending' : 'ready', busy, published });

describe('tx.commit settles what its writes reach', () => {
  test('a setParam waits for the model reading the param', async () => {
    const h = harness([{ done: false, seq: 4, models: [model(true, 3)] }, { done: true, seq: 5, models: [model(false, 5)] }]);
    const r = await h.tools.run(`const tx = await iron.tx(); tx.setParam('#3', 2); return await tx.commit('resize');`);
    expect(r.ok).toBe(true);
    expect(h.asked).toEqual([['#7']]);
    expect((r as any).returned.codeModels).toEqual([model(false, 5)]);
    expect((r as any).returned.timedOut).toBe(false);
    expect(h.shown()).toBe(2);
  });

  test('a model a clock keeps busy has caught up once it publishes a request made after the commit', async () => {
    const h = harness([
      { done: false, seq: 4, models: [model(true, 4)] },
      { done: false, seq: 5, models: [model(true, 4)] },
      { done: false, seq: 6, models: [model(true, 5)] },
      { done: false, seq: 7, models: [model(true, 6)] },
    ]);
    const r = await h.tools.run(`const tx = await iron.tx(); tx.setParam('#3', 2); return await tx.commit();`);
    expect(r.ok).toBe(true);
    expect(h.shown()).toBe(3);
  });

  test('a write no model reads does not wait', async () => {
    const h = harness([{ done: true, seq: 4, models: [] }, { done: true, seq: 4, models: [model(true, 0)] }]);
    const r = await h.tools.run(`const tx = await iron.tx(); tx.setParam('#3', 2); return await tx.commit();`);
    expect((r as any).returned.codeModels).toEqual([]);
    expect(h.shown()).toBe(1);
  });
});

test('a deadline preserves busy evidence and releases the subscription', async () => {
  let stopped = 0;
  const pending = model(true, 2);
  const result = await waitForModels({ subscribe(_, cb) {
    cb({ done: false, seq: 3, models: [pending] });
    return () => { stopped++; };
  } }, ['#7'], 5);
  expect(result).toEqual({ timedOut: true, codeModels: [pending] });
  expect(stopped).toBe(1);
});

test('an immediate answer releases its subscription too', async () => {
  let stopped = 0;
  const result = await waitForModels({ subscribe(_, cb) {
    cb({ done: true, seq: 3, models: [] });
    return () => { stopped++; };
  } }, ['#7']);
  expect(result.timedOut).toBe(false);
  expect(stopped).toBe(1);
});

test('a replacement cancels model settlement without retrying a successful write', async () => {
  const lifetime = new AbortController();
  let writes = 0, stops = 0;
  const host = {
    documentSignal: () => lifetime.signal,
    command: async ({ op: fn }) => {
      if (fn === 'version') return { version: 1, instance: 'A', scope: null };
      if (fn !== 'tx_apply') return { version: 1, nodes: [], total: 0 };
      writes++;
      return { ok: true, version: 2, layout_pages: {}, aliases: {}, models: ['#7'] };
    },
    subscribe: () => {
      queueMicrotask(() => lifetime.abort());
      return () => { stops++; };
    },
  } as unknown as CodeHost;
  const r = await makeCodeTools(host).run("const tx = await iron.tx(); tx.setParam('#3', 2); return await tx.commit();");
  expect(r).toMatchObject({ ok: true, returned: { ok: true, version: 2, stale: true, codeModels: [] } });
  expect([writes, stops]).toEqual([1, 1]);
});
