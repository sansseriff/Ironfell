/**
 * The engine worker's side of the live models (`live_models.ts`). One run is
 * out at a time: what is asked meanwhile goes in the next, only its newest
 * inputs but every action, and its time in one step. It knows all each model was told, so a new worker
 * can be told again when one has to be stopped.
 */
import type { LiveAsk, LiveRun } from './live_models';
import { Packer } from './pack';

type Action = NonNullable<LiveAsk['actions']>[number];

/** How long one function of a model may run before it is stopped. */
const STUCK_MS = 250;
/** A first run waits for the worker to load, and what is no model's own has as long. */
const START_MS = 10_000;

export class LiveRunner {
  private told = new Map<string, LiveAsk>();
  /** Actions to run, each with the program it was called of: another in its place does not run them. */
  private acts = new Map<string, { source?: string; act: Action }[]>();
  private owners: Record<string, number> = {};
  private next = 0;
  private last = 0;
  private out: LiveRun | null = null;
  private asks = new Map<string, LiveAsk>();
  /** The actions of the run that is out. */
  private ran = new Map<string, { source?: string; act: Action }[]>();
  private rest = new Set<string>();
  private back: string[] = [];
  private answers: Uint8Array[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;
  private seen = { owner: 0, turns: -1 };
  /** For how many looks nothing has moved. */
  private still = 0;

  constructor(
    private post: (run: LiveRun) => void,
    private running: () => { owner: number; turns: number } | null,
    private replace: () => void,
    private ready: () => void,
  ) {}

  busy() { return this.out !== null; }

  ask(asks: LiveAsk[], rest: string[], back: string[]) { this.hear(asks, rest, back); this.go(); }

  /** Kept until the next run goes. */
  hear(asks: LiveAsk[], rest: string[], back: string[]) {
    this.back = back;
    for (const n of rest) { this.told.delete(n); this.asks.delete(n); this.acts.delete(n); this.rest.add(n); }
    for (const a of asks) {
      // Stopped while this was on the way: the engine asks it anew.
      if (a.source === undefined && !this.told.has(a.node)) continue;
      const all = this.told.get(a.node), waits = this.asks.get(a.node), dt = (waits?.dt ?? 0) + (a.dt ?? 0) || undefined;
      const { actions = [], ...said } = a, once = a.data === 'once' || waits?.data === 'once' ? 'once' as const : undefined;
      this.told.set(a.node, a.source !== undefined ? { ...said, dt: undefined, data: a.data === 'once' ? false : a.data } : { ...all!, input: Object.assign(all!.input, a.input), seq: a.seq, data: a.data === undefined || a.data === 'once' ? all!.data : a.data });
      const source = this.told.get(a.node)!.source;
      if (actions.length) this.acts.set(a.node, [...(this.acts.get(a.node) ?? []), ...actions.map((act) => ({ source, act }))]);
      this.asks.set(a.node, !waits || a.source !== undefined ? { ...said, dt, data: a.data || once } : { ...waits, input: { ...waits.input, ...a.input }, seq: a.seq, data: a.data || once || (a.data ?? waits.data), dt });
    }
  }

  go() {
    if (this.out || !(this.asks.size || this.rest.size)) return;
    for (const a of this.asks.values()) if (a.source !== undefined) a.owner = this.owners[a.node] ??= ++this.last;
    this.out = { run: ++this.next, asks: [...this.asks.values()].map((a) => ({ ...a, actions: this.called(a.node) })), rest: [...this.rest], back: this.back };
    this.ran = new Map(this.acts);
    this.acts.clear();
    this.asks.clear();
    this.rest.clear();
    this.post(this.out);
    this.watch(this.running() ? STUCK_MS : START_MS);
  }

  /** The actions `node`'s program is to run now. */
  private called(node: string): Action[] | undefined {
    const source = this.told.get(node)?.source, own = this.acts.get(node)?.filter((a) => a.source === source).map((a) => a.act);
    return own?.length ? own : undefined;
  }

  /** A model is stuck when the same function runs at two looks. */
  private watch(ms: number) {
    if (this.timer !== null) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      const run = this.out;
      if (!run) return;
      const now = this.running(), was = this.seen;
      this.seen = now ?? { owner: 0, turns: -1 };
      this.still = now && now.owner === was.owner && now.turns === was.turns ? this.still + 1 : 0;
      if (now && this.still * STUCK_MS < (now.owner ? STUCK_MS : START_MS)) return this.watch(STUCK_MS);
      this.stuck(now?.owner ?? 0);
      this.replace();
    }, ms);
  }

  answered(run: number, bytes: Uint8Array) {
    if (this.out?.run !== run) return;
    this.out = null;
    this.answers.push(bytes);
    if (this.timer !== null) { clearTimeout(this.timer); this.timer = null; }
    this.ready();
    this.go();
  }

  taken(): Uint8Array[] {
    const out = this.answers;
    this.answers = [];
    return out;
  }

  /** The worker failed outside any model's own errors. */
  crashed(why: string) { if (this.out) this.blame(this.running()?.owner ?? 0, `the code model's sandbox failed: ${why}`); }

  /** A function of `owner`'s never ended. */
  stuck(owner: number) { this.blame(owner, `the code model ran longer than ${STUCK_MS} ms and was stopped (an endless loop, or too much work in one function)`); }

  /** One model fails, named (every one that was asked, if none is known). */
  private blame(owner: number, failed: string) {
    const named = Object.keys(this.owners).filter((n) => this.owners[n] === owner), pack = new Packer();
    pack.start();
    for (const node of named.length ? named : (this.out?.asks ?? []).map((a) => a.node)) {
      pack.model({ node, seq: this.told.get(node)?.seq ?? 0, fresh: true, failed });
      this.told.delete(node);
      this.asks.delete(node);
      this.acts.delete(node);
      this.ran.delete(node);
    }
    this.answers.push(pack.taken().slice());
    this.ready();
  }

  /** A new worker: tell it everything again, with what had not been answered. */
  restart() {
    const lost = new Map<string, boolean>();
    for (const a of [...(this.out?.asks ?? []), ...this.asks.values()]) lost.set(a.node, a.data === 'once' || lost.get(a.node) === true);
    if (this.out) for (const [n, all] of this.ran) this.acts.set(n, [...all, ...(this.acts.get(n) ?? [])]);
    if (this.timer !== null) { clearTimeout(this.timer); this.timer = null; }
    this.out = null;
    this.asks.clear();
    this.rest.clear();
    for (const [n, a] of this.told) this.asks.set(n, { ...a, seq: lost.has(n) ? a.seq : 0, data: a.data || (lost.get(n) ? 'once' : a.data) });
    this.go();
  }

  reset() {
    if (this.timer !== null) { clearTimeout(this.timer); this.timer = null; }
    this.out = null;
    this.told.clear(); this.asks.clear(); this.acts.clear(); this.rest.clear();
    this.back = [];
    this.answers = [];
    this.owners = {};
  }
}
