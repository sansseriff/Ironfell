/** An editor-independent browser engine shared by previews and persistent agents. */
import { PendingRequests } from './pending_requests';
import { CaptureFonts } from './capture_fonts';
import type { UiEvent, UiRequest } from './protocol';
import { documentArguments, type DocumentCommand } from './protocol.generated';
import type { Backend } from './backend_policy';
import type { ScopeReplyMap } from './scopes';
import type { ApplyReply, LayoutReport, Settled, DocumentIdentity } from '../model/code-tools';

type Reply = Extract<UiEvent, { requestId: number }>;

interface WorkerReplies extends ScopeReplyMap {
  version: DocumentIdentity;
  tx_apply: ApplyReply;
  image_demand: string[];
  image_asset: unknown;
  settled: Settled & { ok?: boolean; error?: string };
  spatial_query: LayoutReport;
}

export class DetachedEngine {
  onEvent?: (data: UiEvent) => void;

  async start(backend: Backend, module: WebAssembly.Module, size: [number, number]) {
    this.worker.postMessage({ ty: 'wasmData', backend, wasmData: module, variantFlags: 0 } satisfies UiRequest);
    await this.event('workerIsReady');
    const canvas = new OffscreenCanvas(...size);
    this.worker.postMessage({ ty: 'init', canvas, devicePixelRatio: 1, tick: 'raf' } satisfies UiRequest, [canvas]);
    await this.event('enginePrepared');
  }

  call(command: DocumentCommand) {
    return this.request({ ty: 'documentCall', ...documentArguments(command) });
  }

  post(message: UiRequest) {
    if (this.failed) throw this.failed;
    this.worker.postMessage(message);
  }

  private pending = new PendingRequests();
  private waiters = new Map<string, { resolve: () => void; reject: (e: Error) => void }>();
  private failed: Error | null = null;
  readonly fonts = new CaptureFonts();

  private readonly expire = () => this.fail(new Error('deadline'));

  private readonly worker: Worker;
  private readonly lifetime = new AbortController();
  readonly signal = this.lifetime.signal;
  constructor(private readonly deadline: AbortSignal, private readonly timeoutMs: number) {
    deadline.throwIfAborted();
    const worker = this.worker = new Worker(new URL('../worker.ts', import.meta.url), { type: 'module' });
    this.pending.attach(1);
    worker.onmessage = (e: MessageEvent<UiEvent>) => this.receive(e.data);
    worker.onerror = (e) => this.fail(new Error(e.message || 'document worker failed'));
    worker.onmessageerror = () => this.fail(new Error('could not decode document worker message'));
    deadline.addEventListener('abort', this.expire, { once: true });
  }

  close() {
    this.fail(new Error('document worker closed'));
  }

  private wake(key: string) {
    const w = this.waiters.get(key);
    if (w) { this.waiters.delete(key); w.resolve(); }
  }

  private receive(data: UiEvent) {
    if (this.failed) return;
    if (data.ty === 'runtimeError') return this.fail(new Error(data.error));
    if (data.ty === 'fontsLoaded') {
      this.fonts.update(data.pending ?? 0, data.families);
      return;
    }
    if ('requestId' in data && typeof data.requestId === 'number') {
      const r = data as Reply;
      if (r.ack === 'applied') this.onEvent?.(data);
      const err = 'error' in r && r.ok === false ? (r.error || 'engine request failed') : undefined;
      this.pending.settle(r.requestId, 1, 'text' in r ? r.text : undefined, err);
      return;
    }
    this.onEvent?.(data);
    this.wake(data.ty);
    if (data.ty === 'stateChanged' || data.ty === 'documentChanged') this.wake('step');
  }

  private fail(error: Error) {
    if (this.failed) return;
    this.failed = error;
    this.deadline.removeEventListener('abort', this.expire);
    this.worker.onmessage = this.worker.onerror = this.worker.onmessageerror = null;
    this.worker.terminate();
    this.onEvent = undefined;
    this.lifetime.abort(error);
    this.pending.dispose(this.failed.message);
    for (const w of this.waiters.values()) w.reject(this.failed);
    this.waiters.clear();
  }

  event(key: 'workerIsReady' | 'enginePrepared' | 'scopeReady' | 'step'): Promise<void> {
    if (this.failed) return Promise.reject(this.failed);
    return new Promise((resolve, reject) => this.waiters.set(key, { resolve, reject }));
  }

  request(message: { ty: 'documentSave' } | { ty: 'documentLoad'; text: string } | { ty: 'documentCall'; fn: string; args: unknown[] }): Promise<string> {
    if (this.failed) return Promise.reject(this.failed);
    return this.pending.request(
      (requestId) => this.worker.postMessage({ ...message, requestId } satisfies UiRequest),
      this.timeoutMs,
    );
  }

  async command<C extends Extract<DocumentCommand, { op: keyof WorkerReplies }>>(command: C): Promise<WorkerReplies[C['op']]> {
    return JSON.parse(await this.call(command));
  }

  /** Re-check `done` on engine state events (25 ms fallback when silent) until it holds or fails. */
  async until(done: () => Promise<boolean>) {
    while (!(await done())) {
      if (this.failed) throw this.failed;
      let timer: ReturnType<typeof setTimeout> | undefined;
      try {
        await Promise.race([
          this.event('step'),
          new Promise<void>((resolve) => { timer = setTimeout(resolve, 25); }),
        ]);
      } finally {
        clearTimeout(timer);
        this.waiters.delete('step');
      }
    }
  }
}
