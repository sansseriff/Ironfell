/**
 * The programs inside the native app: `src-native/src/models.rs` runs this
 * file in JavaScriptCore on a thread of its own, as the web runs
 * `code_model_worker.ts`. A function that never ends is stopped by the app,
 * which then begins again with a new context.
 */
import './native_shims';
import { pulse } from '../model/live';
import { LiveModels } from './live_models';
import { seal } from './sandbox';

/** The app's memory: whose function runs, and how many have begun. */
declare const beats: Int32Array;
/** Takes what was answered (`pack.ts`). */
declare const answer: (bytes: Uint8Array) => void;

seal();
pulse.beat = (owner) => { beats[0] = owner; beats[1]++; };
const live = new LiveModels();
Object.assign(globalThis, { run: (batch: Uint8Array) => { const bytes = live.run(live.read(batch)); pulse.beat(0); answer(bytes); } });
