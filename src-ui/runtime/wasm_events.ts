import type { EngineEvent } from './protocol.generated';
import type { UiEvent } from './protocol';
import type { FontRequest } from './font_loader';
import type { LiveAsk } from './live_models';
import type { CodeModels } from './code_models';
import type { ModelLoader } from './model_loader';
/** One outbound path for both browser hosts. Native uses the same serialized
 * Rust events on its channel; font byte acquisition remains host-specific. */
export function installWasmEvents(scope: object, emit: (event: UiEvent) => void, fonts: (requests: FontRequest[]) => void, models: () => ModelLoader, code: () => CodeModels, until: () => number, traceInput: () => Float64Array) {
  Object.assign(scope, { rustBridge: {
    trace_input: traceInput,
    /** Mid-frame (bitter-lesson BL-11 step 3): what the code models answer (`pack.ts`), waited for a little. */
    take_live: () => code().answers(until()),
    send_event_from_worker(json: string) {
      const event: EngineEvent = JSON.parse(json);
      if (event.ty === 'fonts') fonts(event.fonts);
      else if (event.ty === 'queries') {
        if (event.reset) code().reset();
        models().request(event.requests, event.reset);
      } else if (event.ty === 'live') code().ask(event.asks as LiveAsk[], event.rest, event.back);
      else emit(event as UiEvent);
    },
  } });
}
