import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ModelLoader, type QueryRequest } from '../src-ui/runtime/model_loader';

/** A document replaced (`queries` with `reset`): what the old one asked is
 *  dropped, even an answer that comes back after the reset. */

const url = (node: string, seq: number): QueryRequest => ({ node, seq, model: 'https://model.test/', input: { k: seq } });
const tick = () => new Promise((r) => setTimeout(r, 0));

test('a reset drops a URL model answer in flight, even one that ignores the abort', async () => {
  const replies: (() => void)[] = [];
  const original = globalThis.fetch;
  // Answers only when told to, and ignores its abort signal, as a response
  // already read would.
  globalThis.fetch = (async (_url: string, init: { body: string }) => {
    await new Promise<void>((r) => replies.push(r));
    return new Response(init.body, { status: 200 });
  }) as typeof fetch;
  try {
    const answers: [string, number][] = [];
    const loader = new ModelLoader((node, seq) => answers.push([node, seq]));
    loader.request([url('#2', 1)]);
    loader.request([url('#2', 2)], true);
    for (const reply of replies) reply();
    await tick();
    assert.deepEqual(answers, [['#2', 2]], 'only the new document\'s answer');
    loader.dispose();
  } finally {
    globalThis.fetch = original;
  }
});
