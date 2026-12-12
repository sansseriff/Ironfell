import type { EngineEvent } from './protocol.generated';
import type { UiEvent } from './protocol';
import type { FontRequest } from './font_loader';
import type { QueryRequest } from './model_loader';
/** One outbound path for both browser hosts. Native uses the same serialized
 * Rust events on its channel; font byte acquisition remains host-specific. */
export function installWasmEvents(scope: object, emit: (event: UiEvent) => void, fonts: (requests: FontRequest[]) => void, queries: (requests: QueryRequest[], reset: boolean) => void, collect: () => unknown[]) {
  Object.assign(scope, { rustBridge: {
    /** Mid-frame (bitter-lesson BL-11 step 3): the code models' answers, for the engine to resolve. */
    collect_queries(): string {
      return JSON.stringify(collect());
    },
    send_event_from_worker(json: string) {
      const event: EngineEvent = JSON.parse(json);
      if (event.ty === 'fonts') fonts(event.fonts);
      else if (event.ty === 'queries') queries(event.requests, event.reset);
      else emit(event as UiEvent);
    },
  } });
}
