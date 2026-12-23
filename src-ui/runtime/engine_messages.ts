import type { UiRequest, UiEvent } from './protocol';
export type Glue = typeof import('iron-wasm/ironfell.js');
export async function dispatchEngineMessage(
  glue: Glue | null, handle: bigint, data: UiRequest, emit: (reply: UiEvent) => void,
): Promise<void> {
  try {
    if (!glue || handle === 0n) throw new Error('engine is not attached');
    const reply = JSON.parse(glue.engine_message(handle, JSON.stringify(data)));
    if (reply) emit(reply);
  } catch (e) {
    const ty = ({documentSave:'documentSaved', documentLoad:'documentLoaded'} as Record<string,string>)[data.ty] ?? data.ty;
    if ('requestId' in data) emit({ ty, requestId: data.requestId, ok: false, error: String(e) } as UiEvent);
    else console.error('Engine message failed', data.ty, e);
  }
}
