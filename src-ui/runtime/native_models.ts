/**
 * The live models inside the native app (`src-native/src/models.rs`), which
 * runs this file twice in JavaScriptCore on a thread of its own: once as the
 * runner, once as the models it runs. They are what the web has on the two
 * sides of its model worker. A model that never ends is stopped by the app,
 * which then calls `stuck` here and gives the runner new `models`.
 */
import './native_shims';
import { pulse } from '../model/live';
import { LiveModels, type LiveRun } from './live_models';
import { LiveRunner } from './live_runner';
import { seal } from './sandbox';

/** The app's memory: whose function runs, and how many have begun. */
declare const beats: Int32Array;
/** Takes one packet of answers (`pack.ts`). */
declare const answer: (bytes: Uint8Array) => void;

function asModels() {
  seal();
  pulse.beat = (owner) => { beats[0] = owner; beats[1]++; };
  const live = new LiveModels();
  return { run: (text: string) => { const bytes = live.run(JSON.parse(text)); pulse.beat(0); return bytes; } };
}

function asRunner() {
  // The app watches the time.
  Object.assign(globalThis, { setTimeout: () => 0, clearTimeout: () => {} });
  let next: LiveRun | null = null;
  const runner = new LiveRunner((run) => { next = run; }, () => ({ owner: beats[0], turns: beats[1] }), () => {}, () => {});
  const give = () => runner.taken().forEach(answer);
  /** The models are new: what the last ones were told is told again. */
  const again = () => { beats[0] = 0; runner.restart(); };
  return {
    ask(text: string) { const { asks, rest, back } = JSON.parse(text); runner.hear(asks, rest, back); },
    /** Everything asked goes in one run. */
    turn() {
      runner.go();
      give();
      while (next) {
        const run: LiveRun = next;
        next = null;
        runner.answered(run.run, (globalThis as any).models.run(JSON.stringify(run)));
        give();
      }
    },
    stuck() { runner.stuck(beats[0]); again(); },
    crashed(why: string) { runner.crashed(why); again(); },
    reset() { next = null; runner.reset(); },
  };
}

Object.assign(globalThis, { asModels: () => Object.assign(globalThis, asModels()), asRunner: () => Object.assign(globalThis, asRunner()) });
