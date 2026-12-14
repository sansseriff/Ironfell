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

import { ANSWER_BYTES, COUNTER_INDEX, canWait, counter, drain, type Answer } from './answer_buffer';

import type { EngineEvent } from './protocol.generated';
export type QueryRequest = Extract<EngineEvent, { ty: 'queries' }>['requests'][number];

/** How long a Model may take before the query fails. */
const TIMEOUT_MS = 60_000;
/** How long one code model's program may run before it is stopped. */
const CODE_TIMEOUT_MS = 250;

/**
 * Code models (`code:js`, plans/specs/code-model-experiment.md §2.4) run in
 * one sandboxed worker. Each frame's code requests go as **one** batch
 * (bitter-lesson `BL-4`), upstream first with their links, so a chain of
 * models answers in one round trip. The worker answers each model as it
 * finishes; a newer batch for a node supersedes an older one. A model that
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
  /** The newest batch per node: older answers are dropped. */
  private newest = new Map<string, number>();
  /** The job running now, and its deadline. */
  private running: { batch: number; node: string } | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  /** While `collect` runs: the answers it hands back, instead of `answer`. */
  private sink: [string, number, boolean, unknown][] | null = null;

  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void) {}

  private spawn(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL('./code_model_worker.ts', import.meta.url), { type: 'module' });
    this.worker = w;
    // A new buffer per worker: one stopped mid-write may hold the old one's lock.
    this.shared = canWait() ? new SharedArrayBuffer(ANSWER_BYTES) : null;
    if (this.shared) w.postMessage({ shared: this.shared });
    w.onmessage = (e: MessageEvent<{ batch: number; started?: string; poke?: true; result?: Answer['result'] }>) => {
      if (this.worker !== w) return;
      const { batch, started, result } = e.data;
      if (started !== undefined) {
        // Already answered through the buffer: it has finished.
        if (!this.batches.get(batch)?.some((j) => j.node === started)) return;
        this.stopTimer();
        this.running = { batch, node: started };
        this.timer = setTimeout(() => this.overrun(), CODE_TIMEOUT_MS);
        return;
      }
      this.drain();
      if (result) this.take(batch, result);
    };
    w.onerror = (e) => {
      e.preventDefault();
      if (this.worker !== w) return;
      const running = this.running?.node;
      this.restart(job => !running || job.node === running ? `the code model's sandbox failed: ${e.message}` : null);
    };
    return w;
  }

  private drain() {
    if (this.shared) for (const a of drain(this.shared)) this.take(a.batch, a.result);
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
    if (!jobs.length) this.batches.delete(batch);
    this.deliver(batch, job, result.ok, result.payload);
  }

  private stopTimer() {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
  }

  private deliver(batch: number, job: QueryRequest, ok: boolean, payload: unknown) {
    if (this.newest.get(job.node) !== batch) return;
    if (this.sink) this.sink.push([job.node, job.seq, ok, payload]);
    else this.answer(job.node, job.seq, ok, payload);
  }

  /** Jobs whose answer is still wanted. */
  private waiting(): boolean {
    for (const [id, jobs] of this.batches) for (const j of jobs) if (this.newest.get(j.node) === id) return true;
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
    this.restart((job) => job.node === this.running?.node
      ? `the code model ran longer than ${CODE_TIMEOUT_MS} ms and was stopped (an endless loop, or too much work per run)`
      : null);
  }

  /** Replace the worker: `failed` names the jobs that fail (with why); the
   *  rest still waiting go to the new worker, in order. */
  private restart(failed: (job: QueryRequest) => string | null) {
    this.stopTimer();
    this.drain();
    this.worker?.terminate();
    this.worker = null;
    this.shared = null;
    const again: QueryRequest[] = [];
    for (const [id, jobs] of this.batches) {
      for (const job of jobs) {
        if (this.newest.get(job.node) !== id) continue;
        const why = failed(job);
        if (why === null) again.push(job);
        else this.deliver(id, job, false, why);
      }
    }
    this.batches.clear();
    this.running = null;
    this.run(again);
  }

  run(jobs: QueryRequest[]) {
    if (!jobs.length) return;
    const id = ++this.next;
    for (const j of jobs) this.newest.set(j.node, id);
    this.batches.set(id, [...jobs]);
    try {
      this.spawn().postMessage({ batch: id, jobs: jobs.map((r) => ({ node: r.node, source: r.source ?? '', input: r.input, links: r.links ?? [], action: r.action })) });
    } catch (error) {
      // Do not re-enter the engine during its query callback or answer a replaced batch.
      queueMicrotask(() => {
        if (this.batches.has(id)) this.restart(() => String(error));
      });
    }
  }

  /** The document was replaced: forget every batch and replace the worker,
   *  busy or idle. It holds the old document's model state, memos and
   *  compiled programs, and its work must never delay (or, unwatched, hang)
   *  the new one's. */
  reset() {
    this.stopTimer();
    this.worker?.terminate();
    this.worker = null;
    this.shared = null;
    this.batches.clear();
    this.newest.clear();
    this.running = null;
  }

}

export class ModelLoader {
  private flights = new Map<string, AbortController>();
  private code: CodeRunner;

  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void) {
    this.code = new CodeRunner(answer);
  }

  /** The code models' answers for the engine's frame (`CodeRunner.collect`). */
  collect(until: number): [string, number, boolean, unknown][] {
    return this.code.collect(until);
  }

  /** `reset`: the document was replaced (`EngineEvent` `queries`); what is
   *  in flight belongs to the old one and is dropped before `requests` go. */
  request(requests: QueryRequest[], reset = false) {
    if (reset) {
      for (const c of this.flights.values()) c.abort();
      this.flights.clear();
      this.code.reset();
    }
    this.code.run(requests.filter((r) => r.model.startsWith('code:')));
    for (const r of requests) if (!r.model.startsWith('code:')) void this.run(r);
  }

  /** Abort everything in flight (the engine is going away). */
  dispose() {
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
