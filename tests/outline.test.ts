import { expect, test } from 'bun:test';
import { makeCodeTools } from '../src-ui/model/code-tools';

test('iron.view reads the engine view with a conservative commit version', async () => {
  const calls: unknown[] = [];
  const tools = makeCodeTools({
    async command({ op: fn }) { calls.push(fn); return { version: 7, instance: 'A', scope: null }; },
    async view(query) { calls.push(query); return '<document version="8"/>'; },
    subscribe: () => () => {}, selection: () => [], undo() {},
    async picture() { throw Error(); }, async preview() { throw Error(); },
  });
  const answer = await tools.run("return iron.view('#1', {connections: ['#2'], expand: ['#3']})");
  expect(calls).toEqual(['version', {scope: '#1', depth: 3, fidelity: 'summary', omit_defaults: true, connections: ['#2'], expand: ['#3']}]);
  expect(answer.returned).toEqual({ text: '<document version="8"/>', version: 7 });
});
