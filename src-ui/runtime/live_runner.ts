/**
 * The engine's side of the worker that runs programs: one batch is out at a
 * time, which Rust sees to (plans/specs/crossing.md §6). A function that
 * never ends takes the worker with it. Which one it was is all that is known
 * here: Rust knows what the next worker is to be told.
 */
import { Packer } from './pack';
import { runOf } from './unpack';

/** How long one function of a program may run before it is stopped. */
const STUCK_MS = 250;
/** A first batch waits for the worker to load, and what is no program's own has as long. */
const START_MS = 10_000;

export class LiveRunner {
  private out: number | null = null;
  private answers: Uint8Array[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private seen = { owner: 0, turns: -1 };
  /** For how many looks nothing has moved. */
  private still = 0;

  constructor(
    private post: (batch: Uint8Array) => void,
    private running: () => { owner: number; turns: number } | null,
    private replace: () => void,
    private ready: () => void,
  ) {}

  busy() { return this.out !== null; }

  /** A batch, as `tell.rs` writes it. */
  give(batch: Uint8Array) {
    this.out = runOf(batch);
    this.post(batch);
    this.watch(this.running() ? STUCK_MS : START_MS);
  }

  /** A program is stuck when the same function runs at two looks. */
  private watch(ms: number) {
    this.rest();
    this.timer = setTimeout(() => {
      this.timer = null;
      if (this.out === null) return;
      const now = this.running(), was = this.seen;
      this.seen = now ?? { owner: 0, turns: -1 };
      this.still = now && now.owner === was.owner && now.turns === was.turns ? this.still + 1 : 0;
      if (now && this.still * STUCK_MS < (now.owner ? STUCK_MS : START_MS)) return this.watch(STUCK_MS);
      this.stuck(now?.owner ?? 0);
      this.replace();
    }, ms);
  }
  private rest() { if (this.timer !== null) { clearTimeout(this.timer); this.timer = null; } }

  answered(run: number, bytes: Uint8Array) {
    if (this.out !== run) return;
    this.out = null;
    this.answers.push(bytes);
    this.rest();
    this.ready();
  }

  taken(): Uint8Array[] {
    const out = this.answers;
    this.answers = [];
    return out;
  }

  /** The worker failed outside any program's own errors. */
  crashed(why: string) { this.lost(this.running()?.owner ?? 0, `the code model's sandbox failed: ${why}`); }

  /** A function of `owner`'s never ended. */
  stuck(owner: number) { this.lost(owner, `the code model ran longer than ${STUCK_MS} ms and was stopped (an endless loop, or too much work in one function)`); }

  private lost(owner: number, why: string) {
    // Between batches it had nothing to lose but what Rust can tell again.
    const run = this.out ?? 0;
    this.out = run;
    this.answered(run, new Packer().lost(run, owner, why));
  }

  reset() { this.rest(); this.out = null; this.answers = []; }
}
