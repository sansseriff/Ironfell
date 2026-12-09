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

export type QueryRequest = { node: string; seq: number; model: string; source?: string; input: unknown; links?: { field: string; node: string; path: string[] }[] };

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
 */
class CodeRunner {
  private worker: Worker | null = null;
  private next = 0;
  /** Each batch's jobs not answered yet, in order. */
  private batches = new Map<number, QueryRequest[]>();
  /** The newest batch per node: older answers are dropped. */
  private newest = new Map<string, number>();
  /** The job running now, and its deadline. */
  private running: { batch: number; node: string } | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;

  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void) {}

  private spawn(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL('./code_model_worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (e: MessageEvent<{ batch: number; started?: string; result?: { node: string; ok: boolean; payload: unknown } }>) => {
      const { batch, started, result } = e.data;
      this.stopTimer();
      if (started !== undefined) {
        this.running = { batch, node: started };
        this.timer = setTimeout(() => this.overrun(), CODE_TIMEOUT_MS);
        return;
      }
      this.running = null;
      const jobs = this.batches.get(batch);
      const i = jobs?.findIndex((j) => j.node === result!.node) ?? -1;
      if (!jobs || i < 0) return;
      const [job] = jobs.splice(i, 1);
      if (!jobs.length) this.batches.delete(batch);
      this.deliver(batch, job, result!.ok, result!.payload);
    };
    w.onerror = (e) => {
      e.preventDefault();
      this.restart((job) => job.node === this.running?.node ? `the code model's sandbox failed: ${e.message}` : null);
    };
    this.worker = w;
    return w;
  }

  private stopTimer() {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
  }

  private deliver(batch: number, job: QueryRequest, ok: boolean, payload: unknown) {
    if (this.newest.get(job.node) === batch) this.answer(job.node, job.seq, ok, payload);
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
    this.worker?.terminate();
    this.worker = null;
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
    this.spawn().postMessage({ batch: id, jobs: jobs.map((r) => ({ node: r.node, source: r.source ?? '', input: r.input, links: r.links ?? [] })) });
  }

  dispose() {
    this.stopTimer();
    this.batches.clear();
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
    this.code.run(requests.filter((r) => r.model.startsWith('code:')));
    for (const r of requests) if (!r.model.startsWith('code:')) void this.run(r);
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
