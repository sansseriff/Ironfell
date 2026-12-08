/**
 * The web host's Model service (plans/specs/reactivity.md §8, tier 1 of
 * plans/specs/model-interop.md): the engine asks (`EngineEvent` `queries`),
 * and this carries each request out and answers with the `query_result`
 * command. Nothing waits on it: the query shows `pending` until then.
 *
 * A Model is a URL. The request is a POST of the query's input as JSON; the
 * answer is the response's JSON, whatever its shape (an array of numbers
 * becomes a series, an object a record). A newer request for the same query
 * aborts the one in flight. Runs where the engine runs (the worker), so
 * Model data never crosses the UI thread.
 */

export type QueryRequest = { node: string; seq: number; model: string; source?: string; input: unknown };

/** How long a Model may take before the query fails. */
const TIMEOUT_MS = 60_000;
/** How long a code model's program may run before it is stopped. */
const CODE_TIMEOUT_MS = 250;

/**
 * Code models (`code:js`, plans/specs/code-model-experiment.md §2.4): the
 * request's `source` runs in a sandboxed worker of its own. A newer request
 * for a node supersedes an older one; one that overruns is stopped by
 * replacing the worker, and fails.
 */
class CodeRunner {
  private worker: Worker | null = null;
  private next = 0;
  private waiting = new Map<number, { r: QueryRequest; timer: ReturnType<typeof setTimeout> }>();
  /** The newest request id per node: older answers are dropped. */
  private newest = new Map<string, number>();

  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void) {}

  private spawn(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL('./code_model_worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (e: MessageEvent<{ id: number; ok: boolean; payload: unknown }>) => {
      const job = this.waiting.get(e.data.id);
      if (!job) return;
      clearTimeout(job.timer);
      this.waiting.delete(e.data.id);
      if (this.newest.get(job.r.node) !== e.data.id) return;
      this.answer(job.r.node, job.r.seq, e.data.ok, e.data.payload);
    };
    w.onerror = (e) => {
      e.preventDefault();
      this.fail(`the code model's sandbox failed: ${e.message}`);
    };
    this.worker = w;
    return w;
  }

  /** Stop the worker and fail everything it held. */
  private fail(message: string) {
    this.worker?.terminate();
    this.worker = null;
    for (const [id, job] of this.waiting) {
      clearTimeout(job.timer);
      if (this.newest.get(job.r.node) === id) this.answer(job.r.node, job.r.seq, false, message);
    }
    this.waiting.clear();
  }

  run(r: QueryRequest) {
    const id = ++this.next;
    this.newest.set(r.node, id);
    const timer = setTimeout(() => this.fail(`the code model ran longer than ${CODE_TIMEOUT_MS} ms and was stopped (an endless loop, or too much work per run)`), CODE_TIMEOUT_MS);
    this.waiting.set(id, { r, timer });
    this.spawn().postMessage({ id, node: r.node, source: r.source ?? '', input: r.input });
  }

  dispose() {
    for (const job of this.waiting.values()) clearTimeout(job.timer);
    this.waiting.clear();
    this.worker?.terminate();
    this.worker = null;
  }
}

export class ModelLoader {
  private flights = new Map<string, AbortController>();
  private code: CodeRunner;

  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void) {
    this.code = new CodeRunner(answer);
  }

  request(requests: QueryRequest[]) {
    for (const r of requests) {
      if (r.model.startsWith('code:')) this.code.run(r);
      else void this.run(r);
    }
  }

  /** Abort everything in flight (the engine is going away). */
  dispose() {
    for (const c of this.flights.values()) c.abort();
    this.flights.clear();
    this.code.dispose();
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
      this.answer(r.node, r.seq, true, payload);
    } catch (e) {
      // Overtaken by a newer request: the engine has dropped this one already.
      if (controller.signal.aborted && this.flights.get(r.node) !== controller) return;
      this.answer(r.node, r.seq, false, e instanceof Error ? e.message : String(e));
    } finally {
      clearTimeout(timer);
      if (this.flights.get(r.node) === controller) this.flights.delete(r.node);
    }
  }
}
