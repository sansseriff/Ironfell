/**
 * The web host's Model service (plans/specs/reactivity.md §8, tier 1 of
 * plans/specs/model-interop.md): the engine asks (`EngineEvent` `queries`),
 * and this carries each request out and answers with the `query_result`
 * command. Nothing waits on it: the query shows `pending` until then (code
 * models' answers may also be collected inside the frame, `CodeRunner.collect`).
 *
 * A Model is a URL. The request is a POST of the query's input as JSON; the
 * answer is the response's JSON, whatever its shape (an array of numbers
 * becomes a series, an object a record). A newer request for the same query
 * aborts the one in flight. Runs where the engine runs (the worker), so
 * Model data never crosses the UI thread.
 */

import { linkedData } from './columns';
import { ANSWER_BYTES, COUNTER_INDEX, canWait, counter, drain, running, type Answer } from './answer_buffer';
import { LiveRunner } from './live_runner';
import type { LiveAsk } from './live_models';
import { now, record, tracing, type TraceEvent } from './model_trace';

import type { EngineEvent } from './protocol.generated';
export type QueryRequest = Extract<EngineEvent, { ty: 'queries' }>['requests'][number];

/** How long a Model may take before the query fails. */
const TIMEOUT_MS = 60_000;
/** How long one code model's program may run before it is stopped. */
const CODE_TIMEOUT_MS = 250;
/** Module loading and the first dispatch can take longer than executing a program. */
const START_TIMEOUT_MS = 10_000;

/**
 * Code models (`code:js`, plans/specs/code-model-experiment.md §2.4) run in
 * one sandboxed worker. Each frame's code requests go as **one** batch
 * (bitter-lesson `BL-4`), upstream first with their links, so a chain of
 * models answers in one round trip. The worker answers each model as it
 * finishes; a newer request for a node supersedes an older one, except an
 * action's: what it sets is the person's. A model that
 * overruns is stopped by replacing the worker: it alone fails, named, and
 * the models still waiting are sent again to the new worker.
 *
 * Where the engine worker may block (`canWait`), the answers come through a
 * shared buffer (`answer_buffer.ts`, `BL-11` step 3), so the engine can
 * `collect` them inside the frame that asked; a message pokes it to drain
 * them between frames.
 */
class CodeRunner {
  private worker: Worker | null = null;
  private shared: SharedArrayBuffer | null = null;
  private next = 0;
  /** Each batch's jobs not answered yet, in order. */
  private batches = new Map<number, QueryRequest[]>();
  /** References only. Expand linked fields only if a restart actually happens. */
  private retrySources = new WeakMap<QueryRequest, Map<string, unknown>>();
  /** The newest request per node: older answers are dropped. */
  private newest = new Map<string, number>();
  /** The job running now, and its deadline. */
  private running: { batch: number; node: string } | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** While `collect` runs: the answers it hands back, instead of `answer`. */
  private sink: [string, number, boolean, unknown][] | null = null;

  /** The live models, in the same worker (`live_runner.ts`). */
  readonly live = new LiveRunner(
    (run) => { this.spawn().postMessage({ live: run }); },
    () => (this.shared ? running(this.shared) : null),
    () => this.restart(() => null),
    () => { if (!this.sink) this.packed(); },
  );

  /** `packed`: live models have answered (`live.taken`) between frames. */
  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void, private packed: () => void) {}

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
    w.onmessage = (e: MessageEvent<{ live?: number; bytes?: Uint8Array; batch: number; started?: string; poke?: true; result?: Answer['result']; trace?: Omit<Extract<TraceEvent, { k: 'eval' }>, 'k' | 'batch'> }>) => {
      if (this.worker !== w) return;
      const { batch, started, result, trace, live, bytes } = e.data;
      if (live !== undefined) { this.drain(); this.live.answered(live, bytes!); return; }
      if (trace) { record({ k: 'eval', batch, ...trace }); return; }
      if (started !== undefined) {
        // Already answered through the buffer: it has finished.
        if (!this.batches.get(batch)?.some((j) => j.node === started)) return;
        this.stopTimer();
        this.running = { batch, node: started };
        this.timer = setTimeout(() => {
          if (this.worker === w && this.running?.batch === batch && this.running.node === started) this.overrun();
        }, CODE_TIMEOUT_MS);
        return;
      }
      this.drain();
      if (result) this.take(batch, result);
    };
    w.onmessageerror = () => {
      if (this.worker === w) this.restart(() => 'could not decode code model worker message');
    };
    w.onerror = (e) => {
      e.preventDefault();
      if (this.worker !== w) return;
      const running = this.running;
      this.live.crashed(e.message);
      this.restart((job, id) => !running || (job.node === running.node && id === running.batch) ? `the code model's sandbox failed: ${e.message}` : null);
    };
    return w;
  }

  private drain() {
    if (this.shared) for (const a of drain(this.shared)) if ('live' in a) this.live.answered(a.live, a.bytes); else this.take(a.batch, a.result);
  }

  /** A job's answer, once: later copies and superseded batches are dropped. */
  private take(batch: number, result: Answer['result']) {
    const jobs = this.batches.get(batch);
    const i = jobs?.findIndex((j) => j.node === result.node) ?? -1;
    if (!jobs || i < 0) return;
    if (this.running?.batch === batch && this.running.node === result.node) {
      this.stopTimer();
      this.running = null;
    }
    const [job] = jobs.splice(i, 1);
    // On a restart the remaining jobs lose the worker's in-batch data.
    if (result.ok) for (const next of jobs) {
      if (!next.links?.some(link => link.node === result.node)) continue;
      let sources = this.retrySources.get(next);
      if (!sources) this.retrySources.set(next, sources = new Map());
      sources.set(result.node, result.payload);
    }
    if (!jobs.length) this.batches.delete(batch);
    if (!this.batches.size) this.stopTimer();
    else this.watchStart();
    this.deliver(batch, job, result.ok, result.payload);
  }

  /** One deadline while waiting for the first start, or the next one after
   * an answer. New submissions must not prolong an already silent worker. */
  private watchStart() {
    const worker = this.worker;
    if (!worker || this.timer !== null) return;
    this.timer = setTimeout(() => {
      if (this.worker === worker && !this.running) this.restart(() => 'code model worker did not start in time');
    }, START_TIMEOUT_MS);
  }

  private stopTimer() {
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }

  private deliver(batch: number, job: QueryRequest, ok: boolean, payload: unknown) {
    const dropped = !this.wanted(job);
    if (tracing()) record({ k: 'deliver', t: now(), batch, node: job.node, seq: job.seq, dropped, collected: !dropped && !!this.sink });
    if (dropped) return;
    if (this.newest.get(job.node) === job.seq) this.newest.delete(job.node);
    if (this.sink) this.sink.push([job.node, job.seq, ok, payload]);
    else if (tracing()) {
      const t = now();
      this.answer(job.node, job.seq, ok, payload);
      record({ k: 'answer', t, node: job.node, seq: job.seq, ok, sendMs: now() - t });
    } else this.answer(job.node, job.seq, ok, payload);
  }

  /** Whether a job's answer is still wanted: its node's newest, or a
   *  person's action, whose `set` counts however many requests passed it (a
   *  stroke's last move and its release go in one batch). */
  private wanted(job: QueryRequest): boolean {
    return this.newest.get(job.node) === job.seq || (!!job.action && !job.action.preview);
  }

  /** Jobs whose answer is still wanted. */
  private waiting(): boolean {
    if (this.live.busy()) return true;
    for (const jobs of this.batches.values()) for (const j of jobs) if (this.wanted(j)) return true;
    return false;
  }

  /**
   * The answers ready now, waiting until `until` (`performance.now()` ms)
   * for the rest (`BL-11` step 3). Returns `[node, seq, ok, payload]` for
   * the engine to resolve itself: it is mid-frame, so nothing here calls it.
   */
  collect(until: number): [string, number, boolean, unknown][] {
    const out: [string, number, boolean, unknown][] = [];
    if (!this.shared) return out;
    const count = counter(this.shared);
    this.sink = out;
    try {
      for (;;) {
        const seen = Atomics.load(count, COUNTER_INDEX);
        this.drain();
        if (!this.waiting()) break;
        const left = until - performance.now();
        if (left <= 0) break;
        Atomics.wait(count, COUNTER_INDEX, seen, left);
      }
    } finally {
      this.sink = null;
    }
    return out;
  }

  private overrun() {
    const running = this.running;
    this.restart((job, id) => job.node === running?.node && id === running.batch
      ? `the code model ran longer than ${CODE_TIMEOUT_MS} ms and was stopped (an endless loop, or too much work per run)`
      : null);
  }

  /** Replace the worker: `failed` names the jobs that fail (with why); the
   *  rest still waiting go to the new worker, in order. */
  private restart(failed: (job: QueryRequest, id: number) => string | null) {
    this.drain();
    this.retire();
    const again: QueryRequest[][] = [];
    for (const [id, jobs] of this.batches) {
      const retry: QueryRequest[] = [];
      for (const job of jobs) {
        if (!this.wanted(job)) continue;
        const why = failed(job, id);
        if (why !== null) {
          this.deliver(id, job, false, why);
          continue;
        }
        const sources = this.retrySources.get(job);
        for (const link of job.links ?? []) if (sources?.has(link.node)) {
          job.input = { ...job.input as object, [link.field]: linkedData(sources.get(link.node), link.path) };
        }
        retry.push(job);
      }
      if (retry.length) again.push(retry);
    }
    this.batches.clear();
    this.live.restart();
    for (const jobs of again) this.run(jobs);
  }

  run(jobs: QueryRequest[]) {
    if (!jobs.length) return;
    const id = ++this.next;
    for (const j of jobs) this.newest.set(j.node, j.seq);
    try {
      const worker = this.spawn();
      const trace = tracing();
      worker.postMessage({ batch: id, ...(trace ? { trace } : {}), jobs: jobs.map((r) => ({ node: r.node, source: r.source ?? '', input: r.input, links: r.links ?? [], action: r.action })) });
      this.batches.set(id, jobs.map(job => ({ ...job })));
      if (trace) record({ k: 'batch', t: now(), batch: id, nodes: jobs.map((j) => j.node), outstanding: this.batches.size });
      this.watchStart();
    } catch (error) {
      // A synchronous clone/send error belongs to these jobs alone. Never
      // re-enter the engine during its query callback. deliver checks reset
      // and supersession even for jobs that were never posted.
      queueMicrotask(() => {
        for (const job of jobs) this.deliver(id, job, false, String(error));
      });
    }
  }

  /** The document was replaced: forget every batch and replace the worker,
   *  busy or idle. It holds the old document's model state, memos and
   *  compiled programs, and its work must never delay (or, unwatched, hang)
   *  the new one's. */
  reset() {
    this.retire();
    this.batches.clear();
    this.newest.clear();
    this.live.reset();
  }

  private retire() {
    this.stopTimer();
    const worker = this.worker;
    this.worker = null;
    this.shared = null;
    this.running = null;
    if (worker) {
      worker.onmessage = worker.onerror = worker.onmessageerror = null;
      worker.terminate();
    }
  }

}

/** A request's input when it is a record of plain scalars (for the trace). */
function scalarsOf(input: unknown): { scalars?: Record<string, unknown> } {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return {};
  const values = Object.entries(input).filter(([k]) => k !== '_ui' && k !== '_kinds');
  return values.every(([, v]) => v === null || typeof v !== 'object') ? { scalars: Object.fromEntries(values) } : {};
}

export class ModelLoader {
  private flights = new Map<string, AbortController>();
  private code: CodeRunner;
  private disposed = false;

  /** `packed`: live models have answered between frames: `packets` has it. */
  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void, packed = () => {}) {
    this.code = new CodeRunner(answer, packed);
  }

  /** Live models are asked, and `rest` are no longer shown. */
  live(asks: LiveAsk[], rest: string[]) { if (!this.disposed) this.code.live.ask(asks, rest); }
  /** What live models answered since the last call, in order. */
  packets(): Uint8Array[] { return this.code.live.taken(); }

  /** The code models' answers for the engine's frame (`CodeRunner.collect`). */
  collect(until: number): [string, number, boolean, unknown][] {
    return this.code.collect(until);
  }

  /** `reset`: the document was replaced (`EngineEvent` `queries`); what is
   *  in flight belongs to the old one and is dropped before `requests` go. */
  request(requests: QueryRequest[], reset = false) {
    if (this.disposed) return;
    if (reset) this.reset();
    if (tracing()) for (const r of requests) record({ k: 'request', t: now(), node: r.node, seq: r.seq, model: r.model, links: (r.links ?? []).map((l) => l.node), reset, ...scalarsOf(r.input) });
    this.code.run(requests.filter((r) => r.model.startsWith('code:')));
    for (const r of requests) if (!r.model.startsWith('code:')) void this.run(r);
  }

  /** Abort everything in flight (the engine is going away). */
  dispose() {
    this.disposed = true;
    this.reset();
  }

  private reset() {
    for (const c of this.flights.values()) c.abort();
    this.flights.clear();
    this.code.reset();
  }

  private async run(r: QueryRequest) {
    this.flights.get(r.node)?.abort();
    const controller = new AbortController();
    this.flights.set(r.node, controller);
    const timer = setTimeout(() => controller.abort(new Error('timed out')), TIMEOUT_MS);
    try {
      const response = await fetch(r.model, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(r.input),
        signal: controller.signal,
      });
      if (!response.ok) throw new Error(`${response.status} ${response.statusText}`.trim());
      const payload = await response.json();
      // Overtaken (a newer request, or the document replaced) while reading.
      if (this.flights.get(r.node) !== controller) return;
      this.answer(r.node, r.seq, true, payload);
    } catch (e) {
      // Overtaken by a newer request or a reset: the engine has dropped this one already.
      if (controller.signal.aborted && this.flights.get(r.node) !== controller) return;
      this.answer(r.node, r.seq, false, e instanceof Error ? e.message : String(e));
    } finally {
      clearTimeout(timer);
      if (this.flights.get(r.node) === controller) this.flights.delete(r.node);
    }
  }
}
