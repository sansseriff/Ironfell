import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { NativeAdapter } from '../src-ui/runtime/native_adapter';
import { MAX_PLANE_PNG_BYTES } from '../src-ui/runtime/image_decode';
import type { UiRequest } from '../src-ui/runtime/protocol';

const tick = (ms = 0) => new Promise(resolve => setTimeout(resolve, ms));

const FOUR_MIB_BASE64_LEN = Math.ceil(MAX_PLANE_PNG_BYTES / 3) * 4;
const HASH = 'a'.repeat(64);

function imageAssetRequest(requestId: number, base64Len: number): UiRequest {
  return {
    ty: 'documentCall',
    requestId,
    fn: 'image_asset',
    args: [HASH, 'A'.repeat(base64Len)],
  };
}

interface SentBatch {
  generation: number;
  sequence: number;
  messages: UiRequest[];
}

function makeFakeCore(options?: { onSendBatch: (batch: SentBatch) => void }) {
  const batches: SentBatch[] = [];
  let closed: number | null = null;
  const core = {
    Channel: class {},
    async invoke(cmd: string, args: any) {
      if (cmd === 'open_session') return 1;
      if (cmd === 'close_session') { closed = args.generation; return; }
      assert.equal(cmd, 'send_batch');
      assert.equal(args.sequence, batches.length + 1);
      options?.onSendBatch(args);
      batches.push(args);
    },
  };
  return { core, batches, closedGeneration: () => closed };
}

test('valid 4 MiB PNG in base64 fits and is isolated from surrounding control batches', async () => {
  const host = makeFakeCore();
  const events: any[] = [];
  const adapter = new NativeAdapter(host.core);
  adapter.onmessage = e => events.push(e.data);

  try {
    adapter.postMessage({ ty: 'mousemove', x: 10, y: 20 });
    adapter.postMessage({ ty: 'command', id: 'undo' });
    adapter.postMessage(imageAssetRequest(1, FOUR_MIB_BASE64_LEN));
    adapter.postMessage(imageAssetRequest(2, FOUR_MIB_BASE64_LEN));
    adapter.postMessage({ ty: 'keydown', key: 'a' });

    await tick();

    assert.equal(host.batches.length, 4);
    assert.deepEqual(host.batches[0].messages.map(m => m.ty), ['mousemove', 'command']);
    assert.equal(host.batches[0].sequence, 1);
    assert.equal(host.batches[1].messages.length, 1);
    assert.equal((host.batches[1].messages[0] as any).requestId, 1);
    assert.equal(host.batches[1].sequence, 2);
    assert.equal(host.batches[2].messages.length, 1);
    assert.equal((host.batches[2].messages[0] as any).requestId, 2);
    assert.equal(host.batches[2].sequence, 3);
    assert.deepEqual(host.batches[3].messages.map(m => m.ty), ['keydown']);
    assert.equal(host.batches[3].sequence, 4);

    assert.equal(events.some(e => e.ty === 'runtimeError'), false);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }
});

test('capacity refusal isolates the rejected request and preserves sequence and order', async () => {
  const host = makeFakeCore({
    onSendBatch({ messages }) {
      if (messages.some(m => 'requestId' in m && m.requestId === 2)) throw { capacity: 'too large' };
    },
  });
  const events: any[] = [];
  const adapter = new NativeAdapter(host.core);
  adapter.onmessage = e => events.push(e.data);
  try {
    for (const requestId of [1, 2, 3]) adapter.postMessage({ ty: 'documentLoad', requestId, text: '{}' });
    await tick();
    assert.deepEqual(host.batches.map(b => [b.sequence, b.messages.map(m => 'requestId' in m && m.requestId)]), [[1, [1]], [2, [3]]]);
    assert.deepEqual(events, [{ ty: 'documentLoaded', requestId: 2, ok: false, error: 'too large' }]);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }
});

test('fatal session errors still emit runtimeError and dispose the adapter', async () => {
  const host = makeFakeCore({
    onSendBatch() {
      throw new Error('stale native session');
    },
  });
  const events: any[] = [];
  const adapter = new NativeAdapter(host.core);
  adapter.onmessage = e => events.push(e.data);

  adapter.postMessage({ ty: 'documentCall', requestId: 1, fn: 'version', args: [] });
  await tick();

  assert.equal(events.some(e => e.ty === 'runtimeError' && String(e.error).includes('stale native session')), true);
  assert.equal(events.some(e => e.ty === 'documentCall' && e.requestId === 1 && e.ok === false), true);
  assert.equal(host.closedGeneration(), 1);
});
