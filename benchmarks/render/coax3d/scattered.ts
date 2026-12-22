// bun benchmarks/render/coax3d/scattered.ts
import assert from "node:assert/strict";
import { normaliseScene, ui } from "../../../src-ui/model/scene";
import {
  ANSWER_BYTES,
  write,
  drain,
} from "../../../src-ui/runtime/answer_buffer";

const N = 100_000,
  block = 32,
  blocks = N / block;
const buffer = new SharedArrayBuffer(ANSWER_BYTES);
const used = new Int32Array(buffer, 0, 3);
let bytes = 0;

function snapshot(xy: Float32Array, rev: number) {
  const answer = normaliseScene(
    [ui.points({ key: "gas", xy, diameter: 2 })],
    [],
  );
  return {
    ...answer,
    pointXY: answer.pointXY!,
    rev,
    base: null as number | null,
  };
}
type Packet = ReturnType<typeof snapshot>;
function send(payload: Packet) {
  if (
    !write(buffer, {
      batch: payload.rev,
      result: { node: "#1", ok: true, payload },
    })
  )
    throw Error("overflow");
  bytes += used[1];
  return drain(buffer)[0].result.payload as Packet;
}

class Reader {
  rev = -1;
  xy = new Float32Array(2 * N);
  bb: number[] = [];
  accept(p: Packet) {
    if (p.rev <= this.rev || (p.base !== null && this.rev !== p.base))
      return false;
    const data = p.pointXY;
    if (p.base === null) this.xy.set(data);
    else
      for (let i = 0; i < data.length; i += 3) {
        const j = data[i] * 2;
        this.xy[j] = data[i + 1];
        this.xy[j + 1] = data[i + 2];
      }
    this.bb = p.scene[0].bb;
    this.rev = p.rev;
    return true;
  }
}

// Fixed style. The model supplies unique changed slots in any order.
// Cache exact extrema per block so moving an extreme inward removes it.
class Publisher {
  xy = Float32Array.from({ length: 2 * N }, (_, i) =>
    i % 2 ? Math.floor(i / 1000) : (i % 1000) / 2,
  );
  rev = 0;
  extrema = new Float32Array(blocks * 4);
  dirty = new Uint8Array(blocks);
  header = snapshot(this.xy, 0).scene[0];
  constructor() {
    for (let b = 0; b < blocks; b++) this.refresh(b);
  }
  refresh(b: number) {
    let l = Infinity,
      t = Infinity,
      r = -Infinity,
      d = -Infinity;
    for (let i = b * block * 2; i < (b + 1) * block * 2; i += 2) {
      const x = this.xy[i],
        y = this.xy[i + 1];
      if (!Number.isFinite(x) || !Number.isFinite(y)) throw Error("nonfinite");
      l = Math.min(l, x);
      t = Math.min(t, y);
      r = Math.max(r, x);
      d = Math.max(d, y);
    }
    const e = this.extrema,
      j = b * 4;
    e[j] = l;
    e[j + 1] = t;
    e[j + 2] = r;
    e[j + 3] = d;
  }
  patch(ids: Uint32Array): Packet {
    const data = new Float32Array(ids.length * 3);
    for (let i = 0; i < ids.length; i++) {
      const id = ids[i];
      data[3 * i] = id;
      data[3 * i + 1] = this.xy[id * 2];
      data[3 * i + 2] = this.xy[id * 2 + 1];
      this.dirty[Math.floor(id / block)] = 1;
    }
    let l = Infinity,
      t = Infinity,
      r = -Infinity,
      d = -Infinity;
    const e = this.extrema;
    for (let b = 0; b < blocks; b++) {
      if (this.dirty[b]) {
        this.refresh(b);
        this.dirty[b] = 0;
      }
      const j = b * 4;
      l = Math.min(l, e[j]);
      t = Math.min(t, e[j + 1]);
      r = Math.max(r, e[j + 2]);
      d = Math.max(d, e[j + 3]);
    }
    return {
      rev: this.rev,
      base: this.rev - 1,
      pointXY: data,
      scene: [{ ...this.header, bb: [l - 1, t - 1, r + 1, d + 1] }],
      lines: [],
      rasters: [],
      warnings: [],
    };
  }
}

function check(reader: Reader, expected: Packet) {
  assert.equal(reader.rev, expected.rev);
  assert.deepEqual(reader.bb, expected.scene[0].bb);
  assert.deepEqual(reader.xy, expected.pointXY);
}
function exercise() {
  const p = new Publisher(),
    a = new Reader(),
    b = new Reader();
  const ids = Uint32Array.of(N - 1, 0);
  p.xy.set([-100, -200]);
  p.xy.set([900, 800], 2 * N - 2);
  p.refresh(0);
  p.refresh(blocks - 1);
  const start = send(snapshot(p.xy, 0));
  a.accept(start);
  b.accept(start);
  assert.deepEqual(b.bb, [-101, -201, 901, 801]);
  p.xy.set([0, 0]);
  p.xy.set([499, 199], 2 * N - 2);
  p.rev++;
  const first = send(p.patch(ids));
  assert(a.accept(first));
  assert.deepEqual(a.bb, [-1, -1, 500, 200]);
  check(a, snapshot(p.xy, 1));
  p.xy[24] = 1234;
  p.rev++;
  const second = send(p.patch(Uint32Array.of(12)));
  assert(a.accept(second));
  assert(!b.accept(second));
  check(b, start);
  const current = snapshot(p.xy, 2);
  assert(b.accept(send(current)));
  assert(!b.accept(first));
  check(a, current);
  check(b, current);
  p.rev++;
  p.xy[25] = -50;
  const third = send(p.patch(Uint32Array.of(12)));
  for (const reader of [a, b]) {
    assert(reader.accept(third));
    check(reader, snapshot(p.xy, 3));
  }
}

// Seeded permutation, rotate through it each tick.
const order = Uint32Array.from({ length: N }, (_, i) => i);
let seed = 73;
for (let i = N - 1; i > 0; i--) {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
  const j = Math.floor((seed / 2 ** 32) * (i + 1));
  [order[i], order[j]] = [order[j], order[i]];
}
const twice = new Uint32Array(N * 2);
twice.set(order);
twice.set(order, N);
function run(count: number, mode: string, round: number) {
  const p = new Publisher(),
    a = new Reader(),
    b = new Reader();
  const initial = send(snapshot(p.xy, 0));
  a.accept(initial);
  b.accept(initial);
  function tick() {
    const i = (p.rev * 7919) % N,
      ids = twice.subarray(i, i + count);
    p.rev++;
    for (let k = 0; k < count; k++) p.xy[ids[k] * 2] += 0.25;
    const packet = send(mode === "full" ? snapshot(p.xy, p.rev) : p.patch(ids));
    if (!a.accept(packet) || !b.accept(packet)) throw Error("unexpected miss");
  }
  for (let i = 0; i < 24; i++) tick();
  bytes = 0;
  const n = 160,
    before = process.cpuUsage(),
    start = performance.now();
  for (let i = 0; i < n; i++) tick();
  const wall = performance.now() - start,
    cpu = process.cpuUsage(before);
  const expected = snapshot(p.xy, p.rev);
  check(a, expected);
  check(b, expected);
  console.log(
    JSON.stringify({
      round,
      count,
      mode,
      cpuUs: (cpu.user + cpu.system) / n,
      wallUs: (wall * 1000) / n,
      bytes: bytes / n,
    }),
  );
}
exercise();
for (let round = 0; round < 5; round++)
  for (const count of [1, 960, 5000, 50000, 100000])
    for (const mode of round % 2 ? ["patch", "full"] : ["full", "patch"])
      run(count, mode, round);
