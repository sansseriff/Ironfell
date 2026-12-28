import type { EngineEvent } from './protocol.generated';
import type { UiEvent } from './protocol';
import type { Feeds } from './feeds';
import type { FontRequest } from './font_loader';
import type { CodeModels } from './code_models';
import type { ModelLoader } from './model_loader';
/** One outbound path for both browser hosts. Native uses the same serialized
 * Rust events on its channel; font byte acquisition remains host-specific. */
export function installWasmEvents(scope: object, emit: (event: UiEvent) => void, fonts: (requests: FontRequest[]) => void, models: () => ModelLoader, code: () => CodeModels, feeds: Feeds, until: () => number, traceInput: () => Float64Array) {
  Object.assign(scope, { rustBridge: {
    trace_input: traceInput,
    /** Mid-frame (bitter-lesson BL-11 step 3): what the code models answer (`pack.ts`), waited for a little. */
    take_live: () => code().answers(until()),
    /** What programs are told next (`tell.rs`). */
    ask_live: (batch: Uint8Array) => code().give(batch),
    /** What a feed is asked, and that it is one no more. */
    tell_feed: (node: string, seq: number, source: string, inputs: Uint8Array) => feeds.request(node, seq, source, inputs),
    end_feed: (node: string) => feeds.end(node),
    send_event_from_worker(json: string) {
      const event: EngineEvent = JSON.parse(json);
      if (event.ty === 'fonts') fonts(event.fonts);
      else if (event.ty === 'queries') {
        if (event.reset) { code().reset(); feeds.reset(); }
        models().request(event.requests, event.reset);
      } else emit(event as UiEvent);
    },
  } });
}
