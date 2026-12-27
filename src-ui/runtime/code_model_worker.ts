/**
 * The sandbox the web's code models run in: a module worker with no page,
 * network or storage. It is told what changed and answers with what that
 * changes, as bytes (`live_models.ts`). In the native app `native_models.ts`
 * does the same in JavaScriptCore.
 */
import { pulse } from '../model/live';
import { heard, write } from './answer_buffer';
import { LiveModels } from './live_models';
import { seal } from './sandbox';

/** `poke`: the answer is in the shared buffer. */
export type FromWorker = { poke: true } | { run: number; bytes: Uint8Array };

const send = postMessage.bind(globalThis) as (m: FromWorker) => void;
seal();

/** Where answers go first, when the engine can wait for them (`BL-11` step 3). */
let shared: SharedArrayBuffer | null = null;
const models = new LiveModels();

// An unreadable message names no run. The host replaces the worker.
self.onmessageerror = () => { throw new Error('could not decode what a code model is told'); };
self.onmessage = (e: MessageEvent<{ shared: SharedArrayBuffer } | Uint8Array>) => {
  if ('shared' in e.data) { shared = e.data.shared; pulse.beat = heard(shared); return; }
  const batch = models.read(e.data), { run } = batch, bytes = models.run(batch);
  pulse.beat(0);
  if (shared && write(shared, run, bytes)) send({ poke: true });
  else send({ run, bytes: bytes.slice() });
};
