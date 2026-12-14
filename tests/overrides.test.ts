import { describe, expect, test } from 'bun:test';
import { discovery } from '../src-ui/model/discovery';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';

function harness() {
  const sent: any[] = [];
  const host = {
    call: async (fn: string, args: unknown[]) => fn === 'tx_apply'
      ? (sent.push(JSON.parse(String(args[0])).intents), { ok: true, version: 2, models: [], aliases: { $n1: '#9' } })
      : { version: 1, nodes: [], truncated: false, total: 0 },
    subscribe: (_: unknown, cb: (v: any) => void) => (cb({ done: true, seq: 1, models: [] }), () => {}),
    picture: async () => { throw new Error('unused'); }, preview: async () => { throw new Error('unused'); }, selection: () => [], undo: () => {},
  } as unknown as CodeHost;
  return { tools: makeCodeTools(host), sent };
}

describe('tx.setOverrides', () => {
  test('emits constant record intents for arbitrary safe keys, empty clears, and $aliases', async () => {
    const { tools, sent } = harness();
    const r = await tools.run(`const tx = await iron.tx(), ov = tx.createOverrides('#1', 'moves'),
      entries = { 'via-1': { x: 100, y: -0 }, 'r1/pad': { x: 2.5 }, bind: { x: 1 }, record: {}, 'α 1': { z: 3 } };
      tx.setOverrides(ov, entries); entries['via-1'].x = 999; tx.setOverrides('#5', {}); return await tx.commit('overrides');`);
    expect(r.ok).toBe(true);
    expect(sent[0][1]).toEqual({ op: 'set', id: '$n1', props: { 'let.value': { record: { 'via-1': { x: 100, y: 0 }, 'r1/pad': { x: 2.5 }, bind: { x: 1 }, record: {}, 'α 1': { z: 3 } } } } });
    expect(sent[0][2]).toEqual({ op: 'set', id: '#5', props: { 'let.value': { record: {} } } });
    expect(discovery.describe('tx.setOverrides')).toContain('constant record');
  });

  test('rejects invalid keys, non-plain objects, and lossy or non-finite values', async () => {
    const { tools } = harness();
    for (const expr of [
      'null', '[]', '"str"', '{ "": { x: 1 } }', '{ "a\\nb": { x: 1 } }', 'JSON.parse(\'{"__proto__":{"x":1}}\')',
      '{ constructor: { x: 1 } }', '{ prototype: { x: 1 } }', '{ "via-1": null }', '{ "via-1": [1] }',
      '{ "via-1": { "": 1 } }', '{ "via-1": JSON.parse(\'{"__proto__":1}\') }', '{ "via-1": { x: NaN } }',
      '{ "via-1": { x: Infinity } }', '{ "via-1": { x: undefined } }', '{ "via-1": { x: null } }', '{ "via-1": { x: "10" } }', '{ "via-1": { x: true } }',
    ]) expect((await tools.run(`const tx = await iron.tx(); tx.setOverrides('#5', ${expr});`)).ok, expr).toBe(false);
  });
});
