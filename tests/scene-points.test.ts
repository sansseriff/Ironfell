import { expect, test } from "bun:test";
import { normaliseScene, ui } from "../src-ui/model/scene";
import { drain, write } from "../src-ui/runtime/answer_buffer";
import { PointPackets } from "../src-ui/runtime/wasm_events";

test("point batches snapshot model memory in paint order with separate bounds", () => {
  const xy = new Float32Array([3, 4, 8, 9]);
  const { scene, pointXY } = normaliseScene(
    [
      ui.points({ key: "a", xy, diameter: 4 }),
      ui.points({ key: "empty", xy: new Float32Array() }),
      ui.points({ key: "b", xy: xy.subarray(2) }),
    ],
    [],
  );
  xy.fill(0);
  expect(pointXY).toEqual(new Float32Array([3, 4, 8, 9, 8, 9]));
  expect(scene[0].bb).toEqual([1, 2, 10, 11]);
  expect(scene.map((row) => row.d)).toEqual(["", "", ""]);
  expect(
    JSON.parse(JSON.stringify(scene)).map((r: any) => r.pointCount),
  ).toEqual([2, 0, 1]);
});

test("one finite XY budget covers every batch", () => {
  const batch = (xy: unknown, key = "a", diameter = 3) => ({
    kind: "points",
    key,
    xy,
    diameter,
  });
  for (const xy of [[1, 2], new Float32Array(1), new Float32Array([0, NaN])])
    expect(() => normaliseScene([batch(xy)], [])).toThrow();
  expect(() =>
    normaliseScene([batch(new Float32Array(2), "a", 0)], []),
  ).toThrow();
  expect(() =>
    normaliseScene(
      [batch(new Float32Array(200000)), batch(new Float32Array(2), "b")],
      [],
    ),
  ).toThrow();
});

test("binary replies coexist with unaligned JSON and overflow leaves the queue intact", () => {
  const memory = new SharedArrayBuffer(512);
  const answer = (payload: unknown) => ({
    batch: 1,
    result: { node: "#1", ok: true, payload },
  });
  const plain = answer("α");
  const pointXY = new Float32Array([99, 1, 2, 3, 4]).subarray(1);
  const points = answer({ pointXY, data: { x: 3 } });
  for (const reply of [plain, points, plain])
    expect(write(memory, reply)).toBe(true);
  expect(write(memory, answer({ pointXY: new Float32Array(500) }))).toBe(false);
  expect(drain(memory)).toEqual([plain, points, plain]);
  expect(drain(memory)).toEqual([]);
});

test("only the matching query can take a snapshot and only once", () => {
  const packets = new PointPackets();
  const pointXY = new Float32Array([1, 2]);
  const header = packets.stage("#1", 3, { pointXY });
  expect(JSON.stringify(header)).toBe('{"__ironPointPacket":true}');
  expect(packets.take("#1", 2)).toBeUndefined();
  expect(packets.take("#2", 3)).toBeUndefined();
  expect(packets.take("#1", 3)).toBe(pointXY);
  expect(packets.take("#1", 3)).toBeUndefined();
  packets.stage("#1", 4, { pointXY });
  packets.clear();
  expect(packets.take("#1", 4)).toBeUndefined();
});
