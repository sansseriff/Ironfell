import { expect, test } from 'bun:test';
import { normaliseScene } from '../src-ui/model/scene';
import { linkedData, packAnswer } from '../src-ui/runtime/columns';
import { drain, write } from '../src-ui/runtime/answer_buffer';
import { PointPackets } from '../src-ui/runtime/wasm_events';

test('mesh copies, named data and points travel outside JSON in one immutable packet', () => {
  const xyz = new Float32Array([9, 0,0,0, 1,0,0, 0,1,0]).subarray(1);
  const indices = new Uint32Array([0,1,2]);
  const geometry = { positions: xyz, indices, uvs: [0,0,1,0,0,1] };
  const { scene, columns } = normaliseScene(['a','b'].map(key => ({ kind:'mesh3d', shape:'indexed', key, geometry })), []);
  const xy = new Float32Array([7,8]);
  const { payload } = packAnswer({ data: { sleeve: geometry }, scene }, xy, true, columns);
  expect(payload.__ironColumns.streams).toHaveLength(3);
  expect(payload.pointXY.length).toBe(20);
  xyz.fill(100);
  indices.fill(100);
  xy.fill(100);
  const reply = { batch: 3, result: { node:'#1', ok:true, payload } };
  const tiny = new SharedArrayBuffer(64);
  expect(write(tiny, reply)).toBe(false);
  const memory = new SharedArrayBuffer(8192);
  expect(write(memory, reply)).toBe(true);
  for (const copy of [structuredClone(reply), ...drain(memory)]) {
    expect(linkedData(copy.result.payload)).toEqual({ sleeve: { positions:[0,0,0,1,0,0,0,1,0], indices:[0,1,2], uvs:[0,0,1,0,0,1] } });
    const bridge = new PointPackets();
    const header = JSON.stringify(bridge.stage('#1', 10, copy.result.payload));
    expect(header).not.toContain('pointXY');
    expect(bridge.take('#1', 10)!.slice(0,2)).toEqual(new Float32Array([7,8]));
  }
});

test('one index buffer must be valid for each shape and columns cannot be forged', () => {
  const indices = [0, 1, 3];
  expect(() => normaliseScene([4,3].map(n => ({ kind:'mesh3d', shape:'indexed', key:String(n), geometry:{ positions:Array(n*3).fill(1), indices } })), [])).toThrow(/vertex index/);
  expect(() => packAnswer({ data:{ __ironColumn:1 }, scene:[] })).toThrow(/reserved/);
});

test('numeric views retain their values, invalid fields fail before publication', () => {
  const data = { indices: new Uint16Array([1,2]), value: new Float64Array([Math.PI]), samples: new Float32Array([5,6]), n: 4 };
  for (const binary of [true, false]) {
    const { payload } = packAnswer({ data, scene: [] }, undefined, binary);
    expect(linkedData(payload, ['n'])).toBe(4);
    expect(linkedData(payload, ['samples','1'])).toBe(6);
    expect(linkedData(payload)).toEqual({ indices: [1,2], value: [Math.PI], samples: [5,6], n: 4 });
    expect(() => packAnswer({ data: { x: new Float32Array([NaN]) }, scene: [] }, undefined, binary)).toThrow(/x\[0\]/);
  }
});
