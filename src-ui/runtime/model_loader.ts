/**
 * The web host's Model service (plans/specs/reactivity.md §8, tier 1 of
 * plans/specs/model-interop.md): the engine asks (`EngineEvent` `queries`),
 * and this carries each request out and answers with the `query_result`
 * command. Nothing waits on it: the query shows `pending` until then. Code
 * models are not asked here (`code_models.ts`).
 *
 * A Model is a URL. The request is a POST of the query's input as JSON; the
 * answer is the response's JSON, whatever its shape (an array of numbers
 * becomes a series, an object a record). A newer request for the same query
 * aborts the one in flight. A Model that goes on answering, a feed, is no URL
 * but a program (`feeds.ts`). Runs where the engine runs (the worker), so
 * Model data never crosses the UI thread.
 */
import { FEED, type Feeds } from './feeds';
import type { EngineEvent } from './protocol.generated';
export type QueryRequest = Extract<EngineEvent, { ty: 'queries' }>['requests'][number];

/** How long a Model may take before the query fails. */
const TIMEOUT_MS = 60_000;

export class ModelLoader {
  private flights = new Map<string, AbortController>();
  private disposed = false;

  /** `feeds`: what runs them, where they run. */
  constructor(private answer: (node: string, seq: number, ok: boolean, payload: unknown) => void, private feeds?: Feeds) {}

  /** `reset`: the document was replaced (`EngineEvent` `queries`); what is
   *  in flight belongs to the old one and is dropped before `requests` go.
   *  `gone`: feeds that were deleted. */
  request(requests: QueryRequest[], gone: string[] = [], reset = false) {
    if (this.disposed) return;
    if (reset) this.reset();
    this.feeds?.end(gone);
    for (const r of requests) {
      if (r.model !== FEED) { this.feeds?.end([r.node]); void this.run(r); }
      else if (this.feeds) this.feeds.request(r);
      else this.answer(r.node, r.seq, false, 'a feed runs in the web app only, so far');
    }
  }

  /** Abort everything in flight (the engine is going away). */
  dispose() {
    this.disposed = true;
    this.reset();
  }

  private reset() {
    for (const c of this.flights.values()) c.abort();
    this.flights.clear();
    this.feeds?.reset();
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
