/**
 * The live models of a document (`code:js`, plans/specs/one-graph.md §3.3),
 * inside the model worker. Each stays set up between asks, a model reads its
 * upstream's outputs directly, and a run answers with what changed in all of
 * them (`pack.ts`), asked for or not.
 */
import { computed, signal } from 'alien-signals';
import { compile, settle, wire, write, type Options, type Setup, type Wired } from '../model/live';
import { inputsOf } from './model_inputs';
import { Packer, type ModelAnswer } from './pack';

type Link = { field: string; node: string; path: string[] };
export type LiveAsk = {
  node: string;
  seq: number;
  /** Set it up with all of `input`, not some of it. */
  source?: string;
  input: Record<string, unknown>;
  links?: Link[];
  /** Whether it sends its outputs: always, never, or this once. */
  data?: boolean | 'once';
  /** With `source`: the number its functions are timed under. */
  owner?: number;
  /** The seconds that have passed for it, when its clock runs. */
  dt?: number;
  /** A button with nothing to say calls with no arguments. */
  actions?: { name: string; args: { phase?: 'move' | 'end' | 'cancel' } | null; seq: number }[];
};
/** `back`: those not to run yet, whatever they follow. */
export type LiveRun = { run: number; asks: LiveAsk[]; rest: string[]; back: string[] };

type Held = { model: Wired; source: string; kinds: unknown; data: boolean; runs: boolean; failed?: string; size?: { w: number; h: number } };

const text = (e: unknown) => (e instanceof Error ? `${e.name}: ${e.message}` : String(e));

export class LiveModels {
  private held = new Map<string, Held>();
  /** The state of those at rest, to go on from. */
  private resting = new Map<string, { source: string; states: unknown[] }>();
  /** Each model as those that read it follow it: it may come later, or be set up anew. */
  private places = new Map<string, ReturnType<typeof signal<Wired | null>>>();
  private gates = new Map<string, ReturnType<typeof signal<boolean>>>();
  private back: string[] = [];
  /** Those whose functions ran since their last answer. */
  private woken = new Set<string>();
  private setups = new Map<string, Setup>();
  private pack = new Packer();

  private place(node: string) {
    let p = this.places.get(node);
    if (!p) this.places.set(node, (p = signal<Wired | null>(null)));
    return p;
  }

  /** Whether a model is kept back: what it follows then stays as it last was for it. */
  private gate(node: string) {
    let g = this.gates.get(node);
    if (!g) this.gates.set(node, (g = signal(false)));
    return g;
  }

  private link({ node, path }: Link, reader: string) {
    const place = this.place(node), back = this.gate(reader);
    let last: { v: unknown } | undefined;
    const at = computed((): { v: unknown } | { why: Error } => {
      if (back() && last) return last;
      const up = place();
      if (!up) return { why: new Error(`the model it reads, ${node}, has no answer`) };
      try {
        let v = up.output(path[0]);
        for (const k of path.slice(1)) v = (v as Record<string, unknown> | undefined)?.[k];
        return last && last.v === v ? last : (last = { v });
      } catch (e) { return { why: e as Error }; }
    });
    return () => {
      const got = at();
      if ('why' in got) throw got.why;
      return got.v;
    };
  }

  private put(node: string) {
    const h = this.held.get(node);
    if (!h) return;
    this.place(node)(null);
    h.model.stop();
    this.held.delete(node);
    this.woken.delete(node);
    this.resting.set(node, { source: h.source, states: h.model.states() });
  }

  private set(ask: LiveAsk) {
    const source = ask.source!;
    this.put(ask.node);
    const was = this.resting.get(ask.node);
    this.resting.delete(ask.node);
    let setup = this.setups.get(source);
    if (!setup) {
      if (this.setups.size > 64) this.setups.clear();
      this.setups.set(source, (setup = compile(source)));
    }
    const { _kinds: kinds } = ask.input;
    const o: Options = { owner: ask.owner, woke: () => this.woken.add(ask.node), outputs: ask.data === true, links: Object.fromEntries((ask.links ?? []).map((l) => [l.field, this.link(l, ask.node)])) };
    if (was?.source === source) o.states = was.states;
    const model = wire(setup, { ...inputsOf(ask.input, kinds), _ui: ask.input._ui }, o);
    this.held.set(ask.node, { model, source, kinds, data: ask.data === true, runs: false });
    this.place(ask.node)(model);
  }

  /** The bytes of what changed, good until the next run. */
  run({ asks, rest, back }: LiveRun): Uint8Array {
    for (const n of rest) this.put(n);
    const now = back.filter((n) => !asks.some((a) => a.node === n));
    if (now.length || this.back.length) write();
    for (const n of this.back) if (!now.includes(n)) this.gate(n)(false);
    for (const n of now) this.gate(n)(true);
    this.back = now;
    const answers = new Map<string, ModelAnswer & { act?: ModelAnswer[] }>();
    for (const ask of asks) {
      const a: ModelAnswer & { act?: ModelAnswer[] } = { node: ask.node, seq: ask.seq };
      answers.set(ask.node, a);
      try {
        if (ask.source !== undefined) { a.fresh = true; this.set(ask); }
        const h = this.held.get(ask.node);
        if (!h) throw new Error('it was never set up');
        if (ask.source === undefined) {
          const { _ui, ...input } = ask.input;
          if (_ui) h.model.set({ _ui });
          h.model.set(inputsOf(input, h.kinds));
          if (ask.data === true || ask.data === false) h.model.send((h.data = ask.data));
        }
        if (ask.data === 'once') h.model.send(true);
        for (const { name, args, seq } of ask.actions ?? []) {
          const set = h.model.act(name, args ?? {});
          // Each action's answer goes with it: what it sets is the person's.
          (a.act ??= []).push({ node: ask.node, seq, action: { name, set: set ?? {} } });
        }
        if (ask.dt) h.model.tick(ask.dt);
      } catch (e) {
        a.failed = text(e);
      }
    }
    this.pack.start();
    settle();
    for (const node of answers.keys()) if (this.held.has(node)) this.woken.add(node);
    // One that is kept back stays for the run that lets it.
    for (const node of [...this.woken]) {
      const h = this.held.get(node)!;
      if (now.includes(node)) continue;
      this.woken.delete(node);
      const a = answers.get(node) ?? { node, seq: 0 };
      answers.delete(node);
      const f = h.model.flush(), ran = h.runs;
      // Whether it wants time follows its signals, and is said when it turns.
      try { h.runs = h.model.running(); } catch { h.runs = false; }
      const runs = h.runs, turned = runs !== ran;
      for (const x of a.act ?? []) this.pack.model({ ...x, runs });
      if (a.failed !== undefined || f.errors) {
        const failed = a.failed ?? f.errors!.join('\n');
        // Said once, and to whoever asks.
        if (a.seq || turned || h.failed !== failed) this.pack.model({ node, seq: a.seq, failed, runs });
        h.failed = failed;
        continue;
      }
      const recovered = h.failed !== undefined;
      h.failed = undefined;
      const { outputs, ...change } = f, sent = Object.keys(outputs).length > 0, size = sizeOf(h.model.size.value);
      const changed = change.made.length + change.gone.length + change.said.length > 0 || !!change.order || sent || size?.w !== h.size?.w || size?.h !== h.size?.h;
      h.size = size;
      h.model.send(h.data);
      if (a.seq || changed || recovered || turned) this.pack.model({ ...a, change, outputs: sent ? outputs : undefined, size, runs });
    }
    // One that could not be set up holds nothing, and is told everything next time.
    for (const [node, a] of answers) this.pack.model({ node, seq: a.seq, fresh: true, failed: a.failed ?? 'it was never set up' });
    return this.pack.taken();
  }
}

const sizeOf = (v: unknown) => (Array.isArray(v) && v.length > 1 && v.slice(0, 2).every((x) => Number.isFinite(x) && x > 0) ? { w: Number(v[0]), h: Number(v[1]) } : undefined);
