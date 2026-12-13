import type { UiRequest } from './protocol';
import { documentArguments } from './protocol.generated';
import { makeDocumentApi } from '../model/api';
import { applyEdit } from '../model/edit';
import { ask } from '../model/agent';
import { makeModelTransport } from '../model/transport';
import { eventBatcher, MODEL_ASK_TIMEOUT_MS } from '../model/progress';
import { ModelLoader } from './model_loader';

/** Same UI protocol as the web adapters. Native display callbacks drive Bevy;
 * this adapter batches control traffic and never sends frame ticks. */
export class NativeAdapter {
  onmessage: ((event: { data: any }) => void) | null = null;
  private nativePointer = false;
  private generation = 0;
  private sequence = 0;
  private pending: UiRequest[] = [];
  private sending = false;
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

  constructor(core = (window as any).__TAURI__.core) {
    this.core = core;
    this.channel = new this.core.Channel();
    const early: any[] = [];
    this.channel.onmessage = (data: any) => this.generation ? this.receive(data) : early.push(data);
    this.core.invoke('open_session', { channel: this.channel }).then((generation: number) => {
      this.generation = generation;
      if (this.disposed) { void this.core.invoke('close_session', { generation }); return; }
      for (const data of early) this.receive(data);
      this.flush();
    }).catch((e: unknown) => this.fail(e));
  }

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
      if (data.ty === 'modelEdit') operation = applyEdit(this.documentApi(), data.xml, data.label);
      else {
        const controller = new AbortController();
        const requestId = data.requestId;
        this.asks.set(requestId, controller);
        const progress = eventBatcher(events => this.emit({ ty: 'modelAskProgress', requestId, events }));
        operation = ask(this.documentApi(), makeModelTransport(data), data.instruction, data, { onEvent: progress.push, signal: controller.signal })
          .finally(() => { progress.flush(); this.asks.delete(requestId); });
      }
      void operation.then((result) => this.receive({ ty: data.ty + 'Result', requestId: data.requestId, ok: result.ok, ack: data.ty === 'modelEdit' && result.ok ? 'applied' : 'completed', [data.ty === 'modelEdit' ? 'outcome' : 'result']: result }))
        .catch((e: unknown) => this.receive({ ty: data.ty + 'Result', requestId: data.requestId, ok: false, error: String(e) }));
      return;
    }
    // The host lifetime belongs to the native window; session disposal only
    // detaches this webview generation, so reload retains the authored document.
    if (['init', 'wasmData', 'releaseApp', 'stopRunning', 'startRunning'].includes(data.ty)) return;
    if (data.ty === 'mousemove' && this.pending.at(-1)?.ty === 'mousemove') this.pending[this.pending.length - 1] = structuredClone(data);
    else this.pending.push(structuredClone(data));
    if (this.pending.length > 1024) { this.fail('native control queue full'); return; }
    queueMicrotask(() => this.flush());
  }

  // Only Rust measures the wire payload. A capacity refusal consumes no
  // sequence and queues no messages, so splitting preserves delivery order.
  private async send(messages: UiRequest[]): Promise<void> {
    if (this.disposed) return;
    const sequence = this.sequence + 1;
    try {
      await this.core.invoke('send_batch', { generation: this.generation, sequence, messages });
      this.sequence = sequence;
    } catch (error) {
      if (!error || typeof error !== 'object' || !('capacity' in error)) throw error;
      if (messages.length > 1) {
        const mid = Math.floor(messages.length / 2);
        await this.send(messages.slice(0, mid));
        return this.send(messages.slice(mid));
      }
      const request = messages[0];
      if (!('requestId' in request)) throw error;
      const requestId = request.requestId;
      const ty = this.publicRequests.get(requestId)?.ty ?? request.ty;
      this.receive({ ty, requestId, ok: false, error: String(error.capacity) });
    }
  }

  private async flush() {
    if (!this.generation || this.sending || this.disposed || !this.pending.length) return;
    this.sending = true;
    try {
      while (this.pending.length && !this.disposed) {
        // Keep large image payloads out of ordinary control batches.
        const image = this.pending.findIndex(r => r.ty === 'documentCall' && r.fn === 'image_asset');
        const count = image < 0 ? 256 : Math.min(256, image || 1);
        await this.send(this.pending.splice(0, count));
      }
    } catch (e) { this.fail(e); }
    finally { this.sending = false; }
  }
  private emit(data: any) { if (!this.disposed) this.onmessage?.({ data }); }
  private receive(data: any) {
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
  private documentApi() {
    return makeDocumentApi(command => { const { fn, args } = documentArguments(command); return this.query(fn, args); });
  }
  private fail(error: unknown) {
    console.error('Native adapter failed', error);
    this.emit({ty:'runtimeError', error:String(error)});
    this.dispose();
  }
  dispose() {
    if (this.disposed) return;
    for (const controller of this.asks.values()) controller.abort();
    this.asks.clear();
    this.models.dispose();
    for (const [requestId, pending] of this.publicRequests) { clearTimeout(pending.timer); this.emit({ty:pending.ty, requestId, ok:false, error:'native session disposed'}); }
    this.publicRequests.clear();
    this.disposed = true; this.pending = [];
    for (const query of this.queries.values()) { clearTimeout(query.timer); query.reject(new Error('native session disposed')); }
    this.queries.clear();
    if (this.generation) void this.core.invoke('close_session', { generation: this.generation });
    this.channel.onmessage = () => {};
    this.onmessage = null;
  }
}
