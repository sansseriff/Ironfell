import type { EngineEvent } from './protocol.generated';
import type { UiEvent } from './protocol';
import type { FontRequest } from './font_loader';
import type { LiveAsk } from './live_models';
import type { ModelLoader, QueryRequest } from './model_loader';
// Only live for the synchronous JSON dispatch or collect call. Match both
// node and Store request sequence before handing the snapshot to Wasm.
export class PointPackets {
  private pending = new Map<string, Float32Array>();
  stage(node: string, seq: number, payload: unknown) {
    const xy = (payload as { pointXY?: unknown } | null)?.pointXY;
    if (!(xy instanceof Float32Array)) return payload;
    this.pending.set(node + '/' + seq, xy);
    return { ...payload as object, pointXY: undefined, __ironPointPacket: true };
  }
  take(node: string, seq: number) {
    const key = node + '/' + seq;
    const xy = this.pending.get(key);
    this.pending.delete(key);
    return xy;
  }
  clear() { this.pending.clear(); }
}

/** One outbound path for both browser hosts. Native uses the same serialized
 * Rust events on its channel; font byte acquisition remains host-specific. */
export function installWasmEvents(scope: object, emit: (event: UiEvent) => void, fonts: (requests: FontRequest[]) => void, models: () => ModelLoader, until: () => number, packets: PointPackets, traceInput: () => Float64Array) {
  Object.assign(scope, { rustBridge: {
    trace_input: traceInput,
    /** Mid-frame (bitter-lesson BL-11 step 3): the code models' answers, for the engine to resolve. */
    collect_queries(): string {
      packets.clear();
      const replies = models().collect(until());
      for (const row of replies) row[3] = packets.stage(row[0], row[1], row[3]);
      return JSON.stringify(replies);
    },
    take_points(node: string, seq: number) {
      return packets.take(node, seq);
    },
    /** What the live models answered since the last call (`pack.ts`). */
    take_live: () => models().packets(),
    send_event_from_worker(json: string) {
      const event: EngineEvent = JSON.parse(json);
      if (event.ty === 'fonts') fonts(event.fonts);
      else if (event.ty === 'queries') models().request(event.requests, event.reset);
      else if (event.ty === 'live') models().live(event.asks as LiveAsk[], event.rest);
      else emit(event as UiEvent);
    },
  } });
}
