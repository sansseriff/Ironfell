import { expect, test } from "bun:test";
import { normaliseScene, ui } from "../src-ui/model/scene";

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
