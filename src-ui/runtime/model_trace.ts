/**
 * Opt-in trace of the code-model path (bitter-lesson mission M2, "See what
 * recomputed during a drag"): what the engine asked, what each batch held,
 * what the worker actually evaluated or answered from its memo, how big each
 * answer was, which answers reached the engine and whether it took them.
 *
 * Off unless a driver calls `__ironModelTrace.start()`; while off, every hook
 * is one boolean test. Times are epoch ms (`performance.timeOrigin +
 * performance.now()`), the clock the worker and the native host also report
 * in, so their events line up.
 */

export type TraceEvent =
  /** The engine asked (`EngineEvent` `queries`). `reset`: the document was
   *  replaced. `scalars`: the input, when it is a record of plain scalars
   *  (a physics model's sliders), else absent. */
  | { k: 'request'; t: number; node: string; seq: number; model: string; links: string[]; reset: boolean; scalars?: Record<string, unknown> }
  /** One batch posted to the worker; `outstanding` counts batches posted and not yet fully answered, this one included. */
  | { k: 'batch'; t: number; batch: number; nodes: string[]; outstanding: number }
  /** The worker ran (or answered from its memo) one job. `bytes`: the answer's JSON length. */
  | { k: 'eval'; t: number; batch: number; node: string; memo: boolean; stateful: boolean; runMs: number; normaliseMs: number; totalMs: number; bytes: number; inputBytes: number; inputHash: string; ports?: Record<string, string>; linked: string[] }
  /** An answer left the loader for the engine, or was dropped as superseded by a newer batch. */
  | { k: 'deliver'; t: number; batch: number; node: string; seq: number; dropped: boolean; collected: boolean }
  /** The loader handed an answer to the host: `sendMs` is the synchronous cost of that call (the native adapter clones, stringifies and encodes it there). */
  | { k: 'answer'; t: number; node: string; seq: number; ok: boolean; sendMs: number }
  /** The engine's reply to `query_result`: whether it took the answer (a newer request drops it). */
  | { k: 'ack'; t: number; node: string; seq: number; taken: boolean | null; error?: string };

const events: TraceEvent[] = [];
let on = false;

export const now = () => performance.timeOrigin + performance.now();

export function tracing(): boolean {
  return on;
}

export function record(event: TraceEvent) {
  if (on) events.push(event);
}

/** Record the engine's reply to an answer the host sent (`query_result`). */
export function traceAck(node: string, seq: number, sent: Promise<string>) {
  if (!on) return;
  sent.then(
    (text) => {
      let taken: boolean | null = null;
      try { taken = JSON.parse(text)?.taken ?? null; } catch { /* not JSON */ }
      record({ k: 'ack', t: now(), node, seq, taken });
    },
    (e) => record({ k: 'ack', t: now(), node, seq, taken: null, error: String(e) }),
  );
}

(globalThis as any).__ironModelTrace = {
  start() { events.length = 0; on = true; },
  stop() { on = false; },
  /** The events since `start` (or the last `take`), removing them. */
  take(): TraceEvent[] { return events.splice(0, events.length); },
  get on() { return on; },
};
