/**
 * The web engine's code models: one sandboxed worker, and the runner that
 * tells it things (`live_runner.ts`). Where the engine worker may block
 * (`canWait`) the answers come through shared memory, so the engine can have
 * them in the frame that asked; a message pokes it to look between frames.
 */
import { ANSWER_BYTES, canWait, drain, running, waitPast, written } from './answer_buffer';
import type { FromWorker } from './code_model_worker';
import type { LiveAsk } from './live_models';
import { LiveRunner } from './live_runner';

export class CodeModels {
  private worker: Worker | null = null;
  private shared: SharedArrayBuffer | null = null;
  private waiting = false;
  private runner = new LiveRunner(
    (run) => { try { this.spawn().postMessage(run); } catch (e) { this.failed(e instanceof Error ? e.message : String(e)); } },
    () => (this.shared ? running(this.shared) : null),
    () => this.replace(),
    () => { if (!this.waiting) this.ready(); },
  );

  /** `ready`: they have answered between frames. */
  constructor(private ready: () => void) {}

  private spawn(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL('./code_model_worker.ts', import.meta.url), { type: 'module' });
    // Publish the pair only after setup succeeds. A failed handshake must
    // never expose a buffer that no worker can notify.
    try {
      const shared = canWait() ? new SharedArrayBuffer(ANSWER_BYTES) : null;
      if (shared) w.postMessage({ shared });
      this.shared = shared;
      this.worker = w;
    } catch (error) {
      w.terminate();
      throw error;
    }
    w.onmessage = (e: MessageEvent<FromWorker>) => {
      this.drain();
      if ('run' in e.data) this.runner.answered(e.data.run, e.data.bytes);
    };
    w.onmessageerror = () => this.failed('could not decode an answer');
    w.onerror = (e) => { e.preventDefault(); this.failed(e.message); };
    return w;
  }

  private drain() {
    if (this.shared) for (const a of drain(this.shared)) this.runner.answered(a.run, a.bytes);
  }

  /** What is asked, which models are no longer shown, and which are not to run yet. */
  ask(asks: LiveAsk[], rest: string[], back: string[]) { this.runner.ask(asks, rest, back); }

  /** What they answered, in order, waited for until `until` (`performance.now()` ms). */
  answers(until: number): Uint8Array[] {
    this.waiting = true;
    try {
      while (this.shared) {
        const seen = written(this.shared);
        this.drain();
        const left = until - performance.now();
        if (!this.runner.busy() || left <= 0) break;
        waitPast(this.shared, seen, left);
      }
      return this.runner.taken();
    } finally { this.waiting = false; }
  }

  /** The document was replaced: its models' state, programs and work go. */
  reset() { this.retire(); this.runner.reset(); }

  private failed(why: string) { this.runner.crashed(why); this.replace(); }
  private replace() { this.drain(); this.retire(); this.runner.restart(); }

  private retire() {
    const w = this.worker;
    this.worker = this.shared = null;
    if (!w) return;
    w.onmessage = w.onerror = w.onmessageerror = null;
    w.terminate();
  }
}
