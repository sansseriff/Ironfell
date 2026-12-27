import type { EngineEvent } from './protocol.generated';
import type { UiEvent } from './protocol';
import type { FontRequest } from './font_loader';
import type { CodeModels } from './code_models';
import type { ModelLoader } from './model_loader';
/** One outbound path for both browser hosts. Native uses the same serialized
 * Rust events on its channel; font byte acquisition remains host-specific. */
export function installWasmEvents(scope: object, emit: (event: UiEvent) => void, fonts: (requests: FontRequest[]) => void, models: () => ModelLoader, code: () => CodeModels, until: () => number, traceInput: () => Float64Array) {
  Object.assign(scope, { rustBridge: {
    trace_input: traceInput,
    /** Mid-frame (bitter-lesson BL-11 step 3): what the code models answer (`pack.ts`), waited for a little. */
    take_live: () => code().answers(until()),
    /** What programs are told next (`tell.rs`). */
    ask_live: (batch: Uint8Array) => code().give(batch),
    send_event_from_worker(json: string) {
      const event: EngineEvent = JSON.parse(json);
      if (event.ty === 'fonts') fonts(event.fonts);
      else if (event.ty === 'queries') {
        if (event.reset) code().reset();
        models().request(event.requests, event.gone, event.reset);
      } else emit(event as UiEvent);
    },
  } });
}
