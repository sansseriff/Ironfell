// What a live model answers, as bytes. The packets are kept in a fixture that `query/live.rs` reads in its own
// test, with what the store should hold after each: `UPDATE=1 bun test tests/live-pack.test.ts` writes it anew.
import { expect, test } from 'bun:test';
import { readFileSync, writeFileSync } from 'fs';
import { compile, wire } from '../src-ui/model/live';
import { Packer } from '../src-ui/runtime/pack';

const file = `${import.meta.dir}/fixtures/live/packets.json`;
const source = `defineModel(({ n, w, words }, ui) => ({
  size: () => [w(), 40],
  outputs: { total: () => n() * w(), names: () => words(), table: () => ({ a: [1, null, n()], b: [], c: ['x', true, false, null] }), columns: () => Float32Array.of(n(), 0.5) },
  scene: [
    ui.rect({ key: 'box', x: 0, y: 0, width: w, height: 10, fill: '#112233', meta: { of: 'box' } }),
    ui.each(() => words(), (x) => x, (x, key) => ui.text({ x: 0, y: 20, content: () => key + ' ' + n() })),
    ui.points({ key: 'dots', xy: () => Float32Array.of(0, 0, n(), 1) }),
    ui.raster({ key: 'map', x: 0, y: 0, cols: 2, rows: 1, values: () => [n(), NaN] }),
    ui.polyline3({ key: 'wire', points: () => [[0, 0, 0], [w(), 1, 2]] }),
    ui.mesh3d({ key: 'tri', shape: 'indexed', pos: [0, 0, 0], geometry: () => ({ positions: [0, 0, 0, 1, 0, 0, 0, w(), 0], indices: [0, 1, 2] }) }),
  ],
}))`;

test('the packets the store reads are the ones the worker writes', () => {
  const m = wire(compile(source), { n: 1, w: 30, words: ['μ', 'b'] }), pack = new Packer();
  const packets: string[] = [], shown: any[] = [];
  let outputs = {}, size: any;
  const step = (change: object, seq: number) => {
    m.set(change as any);
    const f = m.flush();
    if (f.errors) throw new Error(f.errors[0]);
    const [w, h] = m.size.value as number[];
    pack.start();
    pack.model({ node: '#7j', seq, fresh: seq === 1, change: f, outputs: Object.keys(f.outputs).length ? f.outputs : undefined, size: { w, h } });
    packets.push(Buffer.from(pack.taken()).toString('hex'));
    // What a store that took them holds: the outputs and the size, and each shape by its id.
    Object.assign(outputs, f.outputs);
    size = { h, w };
    shown.push(JSON.parse(JSON.stringify({ data: outputs, size, scene: [...m.records.values()].map(({ id, key, kind, inert, meta, drag, ...leaves }) => ({ about: { id, key, kind, inert, meta, drag }, leaves })) }, (_, v) => (ArrayBuffer.isView(v) ? Array.from(v as any) : v))));
  };
  step({}, 1);
  step({ n: 2 }, 2);
  step({ w: 31.5 }, 0);
  step({ words: ['b', 'c', 'μ'] }, 3);
  step({ words: [], n: 1 }, 4);
  const now = JSON.stringify([...packets, JSON.stringify(shown)], null, 1) + '\n';
  if (process.env.UPDATE) writeFileSync(file, now);
  expect(now).toBe(readFileSync(file, 'utf8'));
  // One number changed: what it is in, and nothing else.
  expect(packets[1].length / 2).toBeLessThan(420);
});
