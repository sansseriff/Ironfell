import { test } from 'bun:test';
import assert from 'node:assert/strict';
import { NativeAdapter, type NativeAdapterOptions } from '../src-ui/runtime/native_adapter';
import { MAX_PLANE_PNG_BYTES } from '../src-ui/runtime/image_decode';
import type { UiRequest } from '../src-ui/runtime/protocol';

const tick = (ms = 0) => new Promise(resolve => setTimeout(resolve, ms));

const FOUR_MIB_BASE64_LEN = Math.ceil(MAX_PLANE_PNG_BYTES / 3) * 4;
const FIVE_MIB_BASE64_LEN = Math.ceil((5 * 1024 * 1024) / 3) * 4;
const HASH = 'a'.repeat(64);
const MAX_BATCH_MESSAGES = 256;
const MAX_BATCH_BYTES = 6 * 1024 * 1024;
const MAX_PENDING_MESSAGES = 1024;
const MAX_PENDING_BYTES = 24 * 1024 * 1024;

function imageAssetRequest(requestId: number, base64Len: number): UiRequest {
  return {
    ty: 'documentCall',
    requestId,
    fn: 'image_asset',
    args: [HASH, 'A'.repeat(base64Len)],
  };
}

function roomExchangeRequest(requestId: number, frame: string): UiRequest {
  return {
    ty: 'documentCall',
    requestId,
    fn: 'room_exchange',
    args: ['scope-1', 1, [frame]],
  };
}

interface SentBatch {
  generation: number;
  sequence: number;
  messages: UiRequest[];
}

function makeFakeCore(options?: {
  onSendBatch?: (batch: SentBatch, channel: { onmessage?: (data: any) => void }) => void | Promise<void>;
}) {
  const batches: SentBatch[] = [];
  let closed: number | null = null;
  let activeChannel: { onmessage?: (data: any) => void } | null = null;
  const core = {
    Channel: class {
      onmessage?: (data: any) => void;
    },
    async invoke(cmd: string, args: any) {
      if (cmd === 'open_session') {
        activeChannel = args.channel;
        return 1;
      }
      if (cmd === 'close_session') { closed = args.generation; return; }
      assert.equal(cmd, 'send_batch');
      assert.equal(args.sequence, batches.length + 1);
      await options?.onSendBatch?.(args, activeChannel!);
      batches.push(args);
    },
  };
  return {
    core,
    batches,
    closedGeneration: () => closed,
    channel: () => activeChannel,
  };
}

/** Simulates `src-native/src/bridge.rs` with bounded mailbox, exact wire sizing,
 *  and single-shot `nativeCapacity` notifications on `pop()`. */
function makeBoundedHost(limits?: {
  maxBatch?: number;
  maxBatchBytes?: number;
  maxPending?: number;
  maxPendingBytes?: number;
}) {
  const maxBatch = limits?.maxBatch ?? MAX_BATCH_MESSAGES;
  const maxBatchBytes = limits?.maxBatchBytes ?? MAX_BATCH_BYTES;
  const maxPending = limits?.maxPending ?? MAX_PENDING_MESSAGES;
  const maxPendingBytes = limits?.maxPendingBytes ?? MAX_PENDING_BYTES;

  const inbox: { message: UiRequest; bytes: number }[] = [];
  const acceptedBatches: SentBatch[] = [];
  let inboxBytes = 0;
  let peakInboxMessages = 0;
  let peakInboxBytes = 0;
  let mailboxFullCount = 0;
  let capacitySignals = 0;
  let waitingCapacity: { count: number; bytes: number } | null = null;
  let sequence = 0;
  let generation = 0;
  let closed: number | null = null;
  let channel: { onmessage?: (data: any) => void } | null = null;

  const core = {
    Channel: class {
      onmessage?: (data: any) => void;
    },
    async invoke(cmd: string, args: any) {
      if (cmd === 'open_session') {
        generation += 1;
        sequence = 0;
        inbox.length = 0;
        inboxBytes = 0;
        waitingCapacity = null;
        channel = args.channel;
        return generation;
      }
      if (cmd === 'close_session') {
        if (args.generation === generation) {
          closed = args.generation;
          channel = null;
          inbox.length = 0;
          inboxBytes = 0;
          waitingCapacity = null;
        }
        return;
      }
      assert.equal(cmd, 'send_batch');
      if (!channel || args.generation !== generation) {
        throw { kind: 'fatal', message: 'stale native session' };
      }
      if (args.sequence !== sequence + 1) {
        throw { kind: 'fatal', message: 'out-of-order control batch' };
      }
      const messages: UiRequest[] = args.messages;
      if (messages.length > maxBatch) {
        throw { kind: 'batchTooLarge', message: 'too many control messages' };
      }
      const decoded: { message: UiRequest; bytes: number }[] = [];
      let queuedBytes = 0;
      for (const message of messages) {
        const size = Buffer.byteLength(JSON.stringify(message), 'utf8');
        if (messages.length === 1 && (size + 2 > maxBatchBytes || size > maxPendingBytes)) {
          throw { kind: 'messageTooLarge', message: 'control message exceeds maximum size' };
        }
        queuedBytes += size;
        if (queuedBytes + 2 + decoded.length > maxBatchBytes) {
          throw { kind: 'batchTooLarge', message: 'control batch too large' };
        }
        decoded.push({ message, bytes: size });
      }
      if (inbox.length + decoded.length > maxPending || inboxBytes + queuedBytes > maxPendingBytes) {
        waitingCapacity = { count: decoded.length, bytes: queuedBytes };
        mailboxFullCount += 1;
        throw { kind: 'mailboxFull', message: 'native control mailbox full' };
      }
      sequence = args.sequence;
      inboxBytes += queuedBytes;
      inbox.push(...decoded);
      waitingCapacity = null;
      peakInboxMessages = Math.max(peakInboxMessages, inbox.length);
      peakInboxBytes = Math.max(peakInboxBytes, inboxBytes);
      acceptedBatches.push({ generation: args.generation, sequence: args.sequence, messages });
    },
  };

  function pop(): UiRequest | undefined {
    const next = inbox.shift();
    if (!next) return undefined;
    inboxBytes -= next.bytes;
    if (
      waitingCapacity
      && inbox.length + waitingCapacity.count <= maxPending
      && inboxBytes + waitingCapacity.bytes <= maxPendingBytes
    ) {
      waitingCapacity = null;
      capacitySignals += 1;
      channel?.onmessage?.({ ty: 'nativeCapacity' });
    }
    return next.message;
  }

  return {
    core,
    pop,
    acceptedBatches,
    closedGeneration: () => closed,
    pendingMessages: () => inbox.length,
    pendingBytes: () => inboxBytes,
    peakInboxMessages: () => peakInboxMessages,
    peakInboxBytes: () => peakInboxBytes,
    mailboxFullCount: () => mailboxFullCount,
    capacitySignals: () => capacitySignals,
  };
}

function makeAdapter(core: any, options?: NativeAdapterOptions) {
  return new NativeAdapter(core, options);
}

test('valid 4 MiB PNG in base64 fits and is isolated from surrounding control batches', async () => {
  const host = makeFakeCore();
  const events: any[] = [];
  const adapter = makeAdapter(host.core);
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

test('oversized batch splits to isolate impossible single payload while preserving sequence and order', async () => {
  const host = makeFakeCore({
    onSendBatch({ messages }) {
      if (messages.some(m => 'requestId' in m && m.requestId === 2)) {
        if (messages.length > 1) throw { kind: 'batchTooLarge', message: 'control batch too large' };
        throw { kind: 'messageTooLarge', message: 'control message exceeds maximum size' };
      }
    },
  });
  const events: any[] = [];
  const adapter = makeAdapter(host.core);
  adapter.onmessage = e => events.push(e.data);
  try {
    for (const requestId of [1, 2, 3]) adapter.postMessage({ ty: 'documentLoad', requestId, text: '{}' });
    await tick();
    assert.deepEqual(host.batches.map(b => [b.sequence, b.messages.map(m => 'requestId' in m && m.requestId)]), [[1, [1]], [2, [3]]]);
    assert.deepEqual(events, [{ ty: 'documentLoaded', requestId: 2, ok: false, error: 'control message exceeds maximum size' }]);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }
});

test('impossible single payload without requestId is rejected without killing the session', async () => {
  const host = makeBoundedHost();
  const events: any[] = [];
  const adapter = makeAdapter(host.core);
  adapter.onmessage = e => events.push(e.data);
  try {
    adapter.postMessage({ ty: 'keydown', key: 'a' });
    adapter.postMessage({ ty: 'paste', text: 'x'.repeat(FIVE_MIB_BASE64_LEN) });
    adapter.postMessage({ ty: 'keydown', key: 'b' });
    await tick();

    const delivered: string[] = [];
    for (let msg = host.pop(); msg; msg = host.pop()) {
      delivered.push(msg.ty === 'keydown' ? `key:${msg.key}` : msg.ty);
    }
    assert.deepEqual(delivered, ['key:a', 'key:b']);
    assert.equal(events.some(e => e.ty === 'runtimeError'), false);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }
});

test('fatal session errors still emit runtimeError and dispose the adapter', async () => {
  const host = makeFakeCore({
    onSendBatch() {
      throw { kind: 'fatal', message: 'stale native session' };
    },
  });
  const events: any[] = [];
  const adapter = makeAdapter(host.core);
  adapter.onmessage = e => events.push(e.data);

  adapter.postMessage({ ty: 'documentCall', requestId: 1, fn: 'version', args: [] });
  await tick();

  assert.equal(events.some(e => e.ty === 'runtimeError' && String(e.error).includes('stale native session')), true);
  assert.equal(events.some(e => e.ty === 'documentCall' && e.requestId === 1 && e.ok === false), true);
  assert.equal(host.closedGeneration(), 1);
});

test('temporary mailbox congestion pauses and resumes in order without dropping messages or killing session', async () => {
  const host = makeBoundedHost();
  const events: any[] = [];
  const adapter = makeAdapter(host.core, { capacityRetryMs: 5000 });
  adapter.onmessage = e => events.push(e.data);

  try {
    // Fill mailbox with four valid 4 MiB PNGs (~21.36 MiB / 24 MiB).
    for (let id = 1; id <= 4; id++) adapter.postMessage(imageAssetRequest(id, FOUR_MIB_BASE64_LEN));
    // Fifth image hits temporary byte congestion; subsequent pointer, keyboard, room and sixth image must stay behind it in order.
    adapter.postMessage(imageAssetRequest(5, FOUR_MIB_BASE64_LEN));
    adapter.postMessage({ ty: 'mousemove', x: 12, y: 34 });
    adapter.postMessage({ ty: 'leftBtDown', x: 12, y: 34 });
    adapter.postMessage({ ty: 'keydown', key: 'k' });
    adapter.postMessage(roomExchangeRequest(100, 'frame-1'));
    adapter.postMessage(imageAssetRequest(6, FOUR_MIB_BASE64_LEN));

    await tick(10);

    // First 4 images accepted; 5th is paused on MailboxFull without error or session loss.
    assert.equal(host.pendingMessages(), 4);
    assert.equal(host.mailboxFullCount(), 1);
    assert.equal(adapter.bufferedMessages, 6);
    assert.equal(events.length, 0);
    assert.equal(host.closedGeneration(), null);

    // Popping image 1 frees enough bytes for image 5 and emits one nativeCapacity signal.
    const delivered: string[] = [];
    const tag = (m: UiRequest) => {
      if (m.ty === 'documentCall' && m.fn === 'image_asset') return `img:${m.requestId}`;
      if (m.ty === 'documentCall' && m.fn === 'room_exchange') return `room:${m.requestId}`;
      if (m.ty === 'mousemove') return `move:${m.x},${m.y}`;
      if (m.ty === 'leftBtDown') return `down:${m.x},${m.y}`;
      if (m.ty === 'keydown') return `key:${m.key}`;
      return m.ty;
    };

    delivered.push(tag(host.pop()!));
    await tick(10);

    // Image 5 plus the interleaved control/room batch fit now; image 6 pauses on MailboxFull.
    assert.equal(host.capacitySignals(), 1);
    assert.equal(adapter.bufferedMessages, 1);
    assert.equal(events.length, 0);

    // Drain remaining mailbox items; image 6 resumes on capacity and finishes cleanly.
    while (host.pendingMessages() > 0 || adapter.bufferedMessages > 0) {
      const next = host.pop();
      if (next) delivered.push(tag(next));
      await tick(1);
    }

    assert.deepEqual(delivered, [
      'img:1', 'img:2', 'img:3', 'img:4', 'img:5',
      'move:12,34', 'down:12,34', 'key:k', 'room:100', 'img:6',
    ]);
    assert.deepEqual(host.acceptedBatches.map(b => b.sequence), [1, 2, 3, 4, 5, 6, 7]);
    assert.equal(events.length, 0);
    assert.equal(host.closedGeneration(), null);
    assert.equal(adapter.bufferedMessages, 0);
    assert.equal(adapter.bufferedBytes, 0);
    assert.equal(host.pendingMessages(), 0);
    assert.equal(host.pendingBytes(), 0);
  } finally {
    adapter.dispose();
  }
});

test('lost-wakeup race: nativeCapacity arriving before send_batch rejection still resumes immediately', async () => {
  let firstAttempt = true;
  const host = makeFakeCore({
    onSendBatch(_batch, channel) {
      if (firstAttempt) {
        firstAttempt = false;
        // Host signals capacity BEFORE send_batch rejection reaches JS.
        channel.onmessage?.({ ty: 'nativeCapacity' });
        throw { kind: 'mailboxFull', message: 'native control mailbox full' };
      }
    },
  });
  const events: any[] = [];
  // Long fallback retry verifies wakeup came from the epoch counter, not the timer.
  const adapter = makeAdapter(host.core, { capacityRetryMs: 10_000 });
  adapter.onmessage = e => events.push(e.data);

  try {
    adapter.postMessage({ ty: 'keydown', key: 'x' });
    await tick(10);

    assert.equal(host.batches.length, 1);
    assert.equal(host.batches[0].sequence, 1);
    assert.deepEqual(host.batches[0].messages, [{ ty: 'keydown', key: 'x' }]);
    assert.equal(events.length, 0);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }
});

test('burst of valid images interleaved with pointer, keyboard and room messages preserves order, liveness and bounded memory', async () => {
  const maxQueueMessages = 2048;
  const maxQueueBytes = 64 * 1024 * 1024;
  const host = makeBoundedHost();
  const events: any[] = [];
  const adapter = makeAdapter(host.core, { maxQueueMessages, maxQueueBytes, capacityRetryMs: 5000 });
  adapter.onmessage = e => events.push(e.data);

  const expected: string[] = [];
  const delivered: string[] = [];
  let peakAdapterMessages = 0;
  let peakAdapterBytes = 0;
  const recordPeak = () => {
    peakAdapterMessages = Math.max(peakAdapterMessages, adapter.bufferedMessages);
    peakAdapterBytes = Math.max(peakAdapterBytes, adapter.bufferedBytes);
  };
  const tag = (m: UiRequest) => {
    if (m.ty === 'documentCall' && m.fn === 'image_asset') return `img:${m.requestId}`;
    if (m.ty === 'documentCall' && m.fn === 'room_exchange') return `room:${m.requestId}`;
    if (m.ty === 'mousemove') return `move:${m.x}`;
    if (m.ty === 'leftBtDown') return `down:${m.x}`;
    if (m.ty === 'leftBtUp') return 'up';
    if (m.ty === 'keydown') return `downKey:${m.key}`;
    if (m.ty === 'keyup') return `upKey:${m.key}`;
    return m.ty;
  };

  try {
    // 8 valid 4 MiB PNGs (~42.7 MiB total) interleaved with pointer bursts, clicks, keys and room exchanges.
    for (let i = 1; i <= 8; i++) {
      // Consecutive pointer moves coalesce cleanly before the click.
      adapter.postMessage({ ty: 'mousemove', x: i * 10 + 1, y: 1 });
      adapter.postMessage({ ty: 'mousemove', x: i * 10 + 2, y: 2 });
      adapter.postMessage({ ty: 'mousemove', x: i * 10 + 3, y: 3 });
      expected.push(`move:${i * 10 + 3}`);
      adapter.postMessage({ ty: 'leftBtDown', x: i * 10 + 3, y: 3 });
      expected.push(`down:${i * 10 + 3}`);
      adapter.postMessage({ ty: 'keydown', key: `k${i}` });
      expected.push(`downKey:k${i}`);
      adapter.postMessage(roomExchangeRequest(100 + i, `frame-${i}`));
      expected.push(`room:${100 + i}`);
      adapter.postMessage(imageAssetRequest(i, FOUR_MIB_BASE64_LEN));
      expected.push(`img:${i}`);
      adapter.postMessage({ ty: 'keyup', key: `k${i}` });
      expected.push(`upKey:k${i}`);
      adapter.postMessage({ ty: 'leftBtUp' });
      expected.push('up');
      recordPeak();
    }

    await tick(10);
    recordPeak();
    assert.ok(host.mailboxFullCount() >= 1, 'expected byte backpressure during 8-image burst');

    // Drain incrementally like editor frames until all traffic completes.
    while (host.pendingMessages() > 0 || adapter.bufferedMessages > 0) {
      for (let step = 0; step < 3; step++) {
        const next = host.pop();
        if (!next) break;
        delivered.push(tag(next));
      }
      await tick(1);
      recordPeak();
    }

    assert.deepEqual(delivered, expected);
    assert.ok(host.peakInboxMessages() <= MAX_PENDING_MESSAGES);
    assert.ok(host.peakInboxBytes() <= MAX_PENDING_BYTES);
    assert.ok(peakAdapterMessages <= maxQueueMessages);
    assert.ok(peakAdapterBytes <= maxQueueBytes);
    assert.equal(adapter.bufferedMessages, 0);
    assert.equal(adapter.bufferedBytes, 0);
    assert.equal(host.pendingMessages(), 0);
    assert.equal(host.pendingBytes(), 0);
    assert.equal(events.length, 0);
    assert.equal(host.closedGeneration(), null);

    // Count-capacity burst (>1024 discrete messages) also drains in strict order without session loss.
    const countExpected: string[] = [];
    const countDelivered: string[] = [];
    for (let i = 1; i <= 1300; i++) {
      adapter.postMessage({ ty: 'keydown', key: `n${i}` });
      countExpected.push(`downKey:n${i}`);
      recordPeak();
    }
    await tick(10);
    assert.equal(host.pendingMessages(), MAX_PENDING_MESSAGES);
    assert.equal(adapter.bufferedMessages, 1300 - MAX_PENDING_MESSAGES);

    while (host.pendingMessages() > 0 || adapter.bufferedMessages > 0) {
      for (let step = 0; step < 64; step++) {
        const next = host.pop();
        if (!next) break;
        countDelivered.push(tag(next));
      }
      await tick(1);
      recordPeak();
    }

    assert.deepEqual(countDelivered, countExpected);
    assert.ok(host.peakInboxMessages() <= MAX_PENDING_MESSAGES);
    assert.ok(peakAdapterMessages <= maxQueueMessages);
    assert.equal(adapter.bufferedMessages, 0);
    assert.equal(adapter.bufferedBytes, 0);
    assert.equal(events.length, 0);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }
});

test('adapter queue ceiling rejects excess requests without killing session and dispose clears backpressure wait', async () => {
  const host = makeBoundedHost({ maxBatch: 2, maxPending: 2 });
  const events: any[] = [];
  const adapter = makeAdapter(host.core, { maxQueueMessages: 2, capacityRetryMs: 5000 });
  adapter.onmessage = e => events.push(e.data);

  try {
    // Fill host mailbox (2) plus adapter queue (2).
    adapter.postMessage({ ty: 'documentCall', requestId: 1, fn: 'version', args: [] });
    adapter.postMessage({ ty: 'documentCall', requestId: 2, fn: 'version', args: [] });
    await tick(5);
    assert.equal(host.pendingMessages(), 2);

    adapter.postMessage({ ty: 'documentCall', requestId: 3, fn: 'version', args: [] });
    adapter.postMessage({ ty: 'documentCall', requestId: 4, fn: 'version', args: [] });
    // 5th exceeds the adapter's 2-message queue bound: rejected individually without killing session.
    adapter.postMessage({ ty: 'documentCall', requestId: 5, fn: 'version', args: [] });

    await tick(5);
    assert.deepEqual(events, [{ ty: 'documentCall', requestId: 5, ok: false, error: 'native control queue full' }]);
    assert.equal(host.closedGeneration(), null);
    assert.equal(adapter.bufferedMessages, 2);

    const delivered: number[] = [];
    while (host.pendingMessages() > 0 || adapter.bufferedMessages > 0) {
      const next = host.pop();
      if (next && 'requestId' in next) delivered.push(next.requestId);
      await tick(1);
    }
    assert.deepEqual(delivered, [1, 2, 3, 4]);
    assert.equal(host.closedGeneration(), null);
  } finally {
    adapter.dispose();
  }

  // Disposing while paused on MailboxFull closes cleanly with no runtimeError.
  const host2 = makeBoundedHost({ maxBatch: 1, maxPending: 1 });
  const events2: any[] = [];
  const adapter2 = makeAdapter(host2.core, { capacityRetryMs: 5000 });
  adapter2.onmessage = e => events2.push(e.data);
  adapter2.postMessage({ ty: 'keydown', key: 'a' });
  adapter2.postMessage({ ty: 'keydown', key: 'b' });
  await tick(5);
  assert.equal(host2.mailboxFullCount(), 1);
  adapter2.dispose();
  await tick(5);
  assert.equal(host2.closedGeneration(), 1);
  assert.equal(events2.some(e => e.ty === 'runtimeError'), false);
});
