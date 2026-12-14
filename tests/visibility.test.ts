import { documentArguments } from '../src-ui/runtime/protocol.generated';
import { expect, test } from 'bun:test';
import { makeCodeTools } from '../src-ui/model/code-tools';

test('visibility sends a single query through the picking camera', async () => {
  const calls: unknown[] = [];
  const iron = makeCodeTools({
    async command(command) {
      if (command.op === 'version') return { version: 1, instance: 'A', scope: null };
      const { fn, args } = documentArguments(command); calls.push([fn, JSON.parse(String(args[0]))]); return { status: 'occluded' };
    },
    subscribe: () => () => {}, selection: () => [], undo() {},
    async picture() { throw Error(); }, async preview() { throw Error(); },
  });
  const view = { comp: '#1', camera: '#2', viewport: [800, 600] as [number, number] };
  expect((await iron.run(`return iron.visibility(${JSON.stringify(view)}, '#3', {grid: 90, near: 0.5})`)).returned).toEqual({status: 'occluded'});
  expect(calls).toEqual([['spatial_query', {in: '#1', camera: '#2', viewport: [800,600], scene3d: true, visibility: '#3', grid: 90, near: 0.5}]]);
});
