import type { UiRequest } from './protocol';
import { documentArguments } from './protocol.generated';
import { makeDocumentApi } from '../model/api';
import { applyEdit } from '../model/edit';
import { ask } from '../model/agent';
import { makeModelTransport } from '../model/transport';
import { eventBatcher, MODEL_ASK_TIMEOUT_MS } from '../model/progress';
import { ModelLoader } from './model_loader';

const MAX_BATCH_MESSAGES = 256;
// Fits a valid 4 MiB PNG in base64 (~5.34 MiB) plus its JSON request envelope.
const MAX_BATCH_BYTES = 6 * 1024 * 1024;
const MAX_QUEUE_MESSAGES = 2048;
const MAX_QUEUE_BYTES = 64 * 1024 * 1024;
const CAPACITY_RETRY_MS = 1000;

type BatchErrorKind = 'batchTooLarge' | 'messageTooLarge' | 'mailboxFull' | 'fatal';

export interface NativeAdapterOptions {
  maxQueueMessages?: number;
  maxQueueBytes?: number;
  capacityRetryMs?: number;
}

interface QueuedMessage {
  message: UiRequest;
  bytes: number;
}

function isImageTransfer(request: UiRequest): boolean {
  return request.ty === 'documentCall' && request.fn === 'image_asset';
}

function parseBatchError(error: unknown): { kind: BatchErrorKind; message: string } | null {
  if (!error || typeof error !== 'object' || !('kind' in error)) return null;
  const { kind, message } = error as { kind?: unknown; message?: unknown };
  if (kind === 'batchTooLarge' || kind === 'messageTooLarge' || kind === 'mailboxFull' || kind === 'fatal') {
    return { kind, message: typeof message === 'string' ? message : String(message ?? kind) };
  }
  return null;
}

/** Same UI protocol as the web adapters. Native display callbacks drive Bevy;
 * this adapter batches control traffic and never sends frame ticks. */
export class NativeAdapter {
  onmessage: ((event: { data: any }) => void) | null = null;
  private nativePointer = false;
  private generation = 0;
  private sequence = 0;
  private readonly queue: QueuedMessage[] = [];
  private queueBytes = 0;
  private inFlight = 0;
  private flushing = false;
  private flushScheduled = false;
  private capacityEpoch = 0;
  private capacityWake: (() => void) | null = null;
  private capacityTimer: ReturnType<typeof setTimeout> | null = null;
  private readonly maxQueueMessages: number;
  private readonly maxQueueBytes: number;
  private readonly capacityRetryMs: number;
  private disposed = false;
  private requestId = -1;
  private publicRequests = new Map<number, { ty: string; timer: ReturnType<typeof setTimeout> }>();
  private queries = new Map<number, { resolve: (text: string) => void; reject: (e: Error) => void; timer: ReturnType<typeof setTimeout> }>();
  private core: any;
  private channel: any;
  private asks = new Map<number, AbortController>();
  /** Models and code models run here, in the webview, as on the web; their
   *  answers go back as the same `query_result` call (bitter-lesson `BL-3`). */
  private models = new ModelLoader((node, seq, ok, payload) => {
    this.query('query_result', [node, seq, ok, payload]).catch((e) => console.warn('query_result', e));
  });

  constructor(core = (window as any).__TAURI__.core, options?: NativeAdapterOptions) {
    this.core = core;
    this.maxQueueMessages = options?.maxQueueMessages ?? MAX_QUEUE_MESSAGES;
    this.maxQueueBytes = options?.maxQueueBytes ?? MAX_QUEUE_BYTES;
    this.capacityRetryMs = options?.capacityRetryMs ?? CAPACITY_RETRY_MS;
    this.channel = new this.core.Channel();
    const early: any[] = [];
    this.channel.onmessage = (data: any) => this.generation ? this.receive(data) : early.push(data);
    this.core.invoke('open_session', { channel: this.channel }).then((generation: number) => {
      this.generation = generation;
      if (this.disposed) { void this.core.invoke('close_session', { generation }); return; }
      for (const data of early) this.receive(data);
      this.scheduleFlush();
    }).catch((e: unknown) => this.fail(e));
  }

  get bufferedMessages(): number { return this.queue.length; }
  get bufferedBytes(): number { return this.queueBytes; }

  postMessage(data: UiRequest) {
    if (this.disposed) return;
    if (data.ty === 'modelAskCancel') { this.asks.get(data.askId)?.abort(); return; }
    if (data.ty === "mousemove" && this.nativePointer) return;
    if ('requestId' in data && data.requestId >= 0 && !this.publicRequests.has(data.requestId)) {
      const replies: Record<string, string> = { documentSave: 'documentSaved', documentLoad: 'documentLoaded', modelEdit: 'modelEditResult', modelAsk: 'modelAskResult' };
      const ty = replies[data.ty] ?? data.ty;
      const timer = setTimeout(() => { this.publicRequests.delete(data.requestId); this.emit({ty, requestId: data.requestId, ok:false, error:'native request timed out'}); }, data.ty === 'modelAsk' ? MODEL_ASK_TIMEOUT_MS : 15000);
      this.publicRequests.set(data.requestId, { ty, timer });
    }
    if (data.ty === 'modelEdit' || data.ty === 'modelAsk') {
      let operation: Promise<any>;
      if (data.ty === 'modelEdit') operation = applyEdit(this.documentApi(data.instance), data.xml, data.label);
      else {
        const controller = new AbortController();
        const requestId = data.requestId;
        this.asks.set(requestId, controller);
        const progress = eventBatcher(events => this.emit({ ty: 'modelAskProgress', requestId, events }));
        operation = ask(this.documentApi(data.instance), makeModelTransport(data), data.instruction, data, { onEvent: progress.push, signal: controller.signal })
          .finally(() => { progress.flush(); this.asks.delete(requestId); });
      }
      void operation.then((result) => this.receive({ ty: data.ty + 'Result', requestId: data.requestId, ok: result.ok, ack: data.ty === 'modelEdit' && result.ok ? 'applied' : 'completed', [data.ty === 'modelEdit' ? 'outcome' : 'result']: result }))
        .catch((e: unknown) => this.receive({ ty: data.ty + 'Result', requestId: data.requestId, ok: false, error: String(e) }));
      return;
    }
    // The host lifetime belongs to the native window; session disposal only
    // detaches this webview generation, so reload retains the authored document.
    if (['init', 'wasmData', 'releaseApp', 'stopRunning', 'startRunning'].includes(data.ty)) return;
    const cloned = structuredClone(data);
    const bytes = new TextEncoder().encode(JSON.stringify(cloned)).byteLength;
    if (cloned.ty === 'mousemove' && this.bufferedMessages > this.inFlight) {
      const tail = this.queue[this.queue.length - 1];
      if (tail?.message.ty === 'mousemove') {
        this.queueBytes += bytes - tail.bytes;
        this.queue[this.queue.length - 1] = { message: cloned, bytes };
        this.scheduleFlush();
        return;
      }
    }
    if (this.bufferedMessages === 0 && bytes > this.maxQueueBytes) {
      this.rejectRequest(cloned, 'control message exceeds maximum size');
      return;
    }
    if (this.bufferedMessages >= this.maxQueueMessages || this.queueBytes + bytes > this.maxQueueBytes) {
      if ('requestId' in cloned) {
        this.rejectRequest(cloned, 'native control queue full');
        return;
      }
      this.fail('native control queue full');
      return;
    }
    this.queue.push({ message: cloned, bytes });
    this.queueBytes += bytes;
    this.scheduleFlush();
  }

  private shiftQueue(count: number) {
    for (const entry of this.queue.splice(0, count)) this.queueBytes -= entry.bytes;
  }

  private selectBatchCount(limit: number): number {
    if (isImageTransfer(this.queue[0].message)) return 1;
    let i = 0, bytes = 2;
    for (; i < Math.min(limit, this.queue.length); i++) {
      const entry = this.queue[i];
      bytes += entry.bytes + (i ? 1 : 0);
      if (i && (isImageTransfer(entry.message) || bytes > MAX_BATCH_BYTES)) break;
    }
    return i;
  }

  private rejectRequest(request: UiRequest, error: string) {
    if (!('requestId' in request)) {
      console.warn('Native adapter rejected oversized message', request.ty, error);
      return;
    }
    const requestId = request.requestId;
    const ty = this.publicRequests.get(requestId)?.ty ?? request.ty;
    this.receive({ ty, requestId, ok: false, error });
  }

  private waitForCapacity(epochBefore: number): Promise<void> {
    if (this.disposed || this.capacityEpoch !== epochBefore) return Promise.resolve();
    return new Promise<void>(resolve => {
      const done = () => {
        if (this.capacityTimer !== null) { clearTimeout(this.capacityTimer); this.capacityTimer = null; }
        if (this.capacityWake === done) this.capacityWake = null;
        resolve();
      };
      this.capacityWake = done;
      this.capacityTimer = setTimeout(done, this.capacityRetryMs);
    });
  }

  private scheduleFlush() {
    if (this.flushScheduled || this.flushing || this.disposed || !this.generation || !this.bufferedMessages) return;
    this.flushScheduled = true;
    queueMicrotask(() => {
      this.flushScheduled = false;
      void this.flush();
    });
  }

  // Single bounded queue and single sequence owner: items stay at the head of
  // `this.queue` until Rust accepts them, so batch splits and temporary mailbox
  // backpressure resume strictly in order without dropping valid messages.
  private async flush() {
    if (!this.generation || this.flushing || this.disposed || !this.bufferedMessages) return;
    this.flushing = true;
    let limit = MAX_BATCH_MESSAGES;
    try {
      while (this.bufferedMessages && !this.disposed) {
        const count = this.selectBatchCount(limit);
        const messages = this.queue.slice(0, count).map(entry => entry.message);
        const sequence = this.sequence + 1;
        const epochBefore = this.capacityEpoch;
        this.inFlight = count;
        try {
          await this.core.invoke('send_batch', { generation: this.generation, sequence, messages });
          this.inFlight = 0;
          if (this.disposed) return;
          this.sequence = sequence;
          this.shiftQueue(count);
          limit = MAX_BATCH_MESSAGES;
        } catch (error) {
          this.inFlight = 0;
          if (this.disposed) return;
          const parsed = parseBatchError(error);
          if (!parsed || parsed.kind === 'fatal') throw error;
          if (parsed.kind === 'mailboxFull') {
            limit = count;
            await this.waitForCapacity(epochBefore);
            continue;
          }
          if (count > 1) {
            limit = Math.floor(count / 2);
            continue;
          }
          const rejected = this.queue[0].message;
          this.shiftQueue(1);
          limit = MAX_BATCH_MESSAGES;
          this.rejectRequest(rejected, parsed.message);
        }
      }
    } catch (e) {
      if (!this.disposed) this.fail(e);
    } finally {
      this.inFlight = 0;
      this.flushing = false;
      if (this.bufferedMessages && !this.disposed) this.scheduleFlush();
    }
  }
  private emit(data: any) { if (!this.disposed) this.onmessage?.({ data }); }
  private receive(data: any) {
    if (data.ty === 'nativeCapacity') {
      this.capacityEpoch++;
      this.capacityWake?.();
      return;
    }
    if (data.ty === "enginePrepared") this.nativePointer = data.pointerSource === "native";
    if (data.ty === 'queries') { this.models.request(data.requests, data.reset); return; }
    const pending = this.publicRequests.get(data.requestId);
    if (pending) { clearTimeout(pending.timer); this.publicRequests.delete(data.requestId); }
    const query = this.queries.get(data.requestId);
    if (query) {
      this.queries.delete(data.requestId); clearTimeout(query.timer);
      if (data.ok) query.resolve(data.text); else query.reject(new Error(data.error));
    } else this.emit(data);
  }
  private query(fn: string, args: unknown[] = []): Promise<string> {
    if (this.disposed) return Promise.reject(new Error('session disposed'));
    return new Promise((resolve, reject) => {
      const requestId = this.requestId--;
      const timer = setTimeout(() => { this.queries.delete(requestId); reject(new Error('native document call timed out')); }, 15000);
      this.queries.set(requestId, { resolve, reject, timer });
      this.postMessage({ ty: 'documentCall', requestId, fn, args });
    });
  }
  private documentApi(instance: string) {
    return makeDocumentApi(instance, command => { const { fn, args } = documentArguments(command); return this.query(fn, args); });
  }
  private fail(error: unknown) {
    const parsed = parseBatchError(error);
    const message = parsed ? parsed.message : error instanceof Error ? error.message : String(error);
    console.error('Native adapter failed', error);
    this.emit({ty:'runtimeError', error:message});
    this.dispose();
  }
  dispose() {
    if (this.disposed) return;
    for (const controller of this.asks.values()) controller.abort();
    this.asks.clear();
    this.models.dispose();
    for (const [requestId, pending] of this.publicRequests) { clearTimeout(pending.timer); this.emit({ty:pending.ty, requestId, ok:false, error:'native session disposed'}); }
    this.publicRequests.clear();
    this.disposed = true;
    this.capacityWake?.();
    this.queue.length = 0;
    this.queueBytes = 0;
    this.inFlight = 0;
    for (const query of this.queries.values()) { clearTimeout(query.timer); query.reject(new Error('native session disposed')); }
    this.queries.clear();
    if (this.generation) void this.core.invoke('close_session', { generation: this.generation });
    this.channel.onmessage = () => {};
    this.onmessage = null;
  }
}
