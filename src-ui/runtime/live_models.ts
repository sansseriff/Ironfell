/**
 * The live models of a document (`code:js`, plans/specs/one-graph.md §3.3),
 * inside the model worker. Each stays set up between asks, a model reads its
 * upstream's outputs directly, and a run answers with what changed in all of
 * them (`pack.ts`), asked for or not.
 */
import { computed, signal } from 'alien-signals';
import { compile, same, settle, wire, write, type Options, type Rested, type Setup, type Wired } from '../model/live';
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

type Held = {
  model: Wired; source: string; kinds: unknown; data: boolean; runs: boolean; failed?: string; size?: { w: number; h: number };
  /** Nothing of it has been sent since it was set up: the first picture is all of it. */
  owed: boolean;
  /** It fails, so those that follow it have what it last gave. */
  bad: ReturnType<typeof signal<boolean>>;
  links: Record<string, Follow>;
};
/** What a model reads of another: `last` is what that was, and `begin` has it follow for good, when it started from what it was before a rest. */
type Follow = { read: () => unknown; last: () => Got | undefined; begin(): void };
type Got = { v: unknown };

const text = (e: unknown) => (e instanceof Error ? `${e.name}: ${e.message}` : String(e));

export class LiveModels {
  private held = new Map<string, Held>();
  /** The state of those at rest, to go on from. */
  private resting = new Map<string, Rested & { source: string; links: Record<string, Got | undefined> }>();
  /** Each model as those that read it follow it: it may come later, or be set up anew. */
  private places = new Map<string, ReturnType<typeof signal<Held | null>>>();
  private followed = new Set<string>();
  private runs = 0;
  private gates = new Map<string, ReturnType<typeof signal<boolean>>>();
  private back: string[] = [];
  /** Those whose functions ran since their last answer. */
  private woken = new Set<string>();
  private setups = new Map<string, Setup>();
  private pack = new Packer();

  private place(node: string) {
    let p = this.places.get(node);
    if (!p) this.places.set(node, (p = signal<Held | null>(null)));
    return p;
  }

  /** Whether a model is kept back: what it follows then stays as it last was for it. */
  private gate(node: string) {
    let g = this.gates.get(node);
    if (!g) this.gates.set(node, (g = signal(false)));
    return g;
  }

  private link({ node, path }: Link, reader: string, was?: Got): Follow {
    const place = this.place(node), back = this.gate(reader);
    this.followed.add(node);
    // What it gives now, and what it gave when the last run ended.
    let last = was, good: Got | undefined, run = 0;
    const waits = signal(!!was);
    const at = computed((): Got | { why: Error } => {
      if (waits() || (back() && last)) return last!;
      const up = place();
      if (!up) return { why: new Error(`the model it reads, ${node}, has no answer`) };
      if (run !== this.runs) { good = last; run = this.runs; }
      if (up.bad()) return (last = good) ?? { why: new Error(`the model it reads, ${node}, fails`) };
      try {
        let v = up.model.output(path[0]);
        for (const k of path.slice(1)) v = (v as Record<string, unknown> | undefined)?.[k];
        // Its model may have been set up again too, and says the same with other objects.
        if (was && same(was.v, v)) v = was.v;
        was = undefined;
        return last && last.v === v ? last : (last = { v });
      } catch (e) { return { why: e as Error }; }
    });
    const read = () => {
      const got = at();
      if ('why' in got) throw got.why;
      return got.v;
    };
    return { read, last: () => last, begin() { if (waits()) { write(); waits(false); } } };
  }

  /** Put models away. What each has is kept first, while those it reads are still there. */
  private put(nodes: string[]) {
    const all = nodes.flatMap((n) => { const h = this.held.get(n); return h ? [[n, h] as const] : []; });
    for (const [n, h] of all) this.resting.set(n, { source: h.source, ...h.model.rested(), links: Object.fromEntries(Object.entries(h.links).map(([k, l]) => [k, l.last()])) });
    for (const [n, h] of all) {
      this.place(n)(null);
      h.model.stop();
      this.held.delete(n);
      this.woken.delete(n);
    }
  }

  private set(ask: LiveAsk) {
    const source = ask.source!, rested = this.resting.get(ask.node), was = rested?.source === source ? rested : undefined;
    this.resting.delete(ask.node);
    let setup = this.setups.get(source);
    if (!setup) {
      if (this.setups.size > 64) this.setups.clear();
      this.setups.set(source, (setup = compile(source, ask.owner)));
    }
    const { _kinds: kinds } = ask.input;
    const links = Object.fromEntries((ask.links ?? []).map((l) => [l.field, this.link(l, ask.node, was?.links[l.field])]));
    const o: Options = { owner: ask.owner, woke: () => this.woken.add(ask.node), outputs: ask.data === true, links: Object.fromEntries(Object.entries(links).map(([k, l]) => [k, l.read])), states: was?.states };
    // It goes on with what it had, and is told what is new: it knows itself what that changes.
    const input: Record<string, unknown> = { ...inputsOf(ask.input, kinds), _ui: ask.input._ui };
    for (const k in links) delete input[k];
    const model = wire(setup, was ? { ...input, ...Object.fromEntries(Object.entries(was.input).filter(([k]) => k in input)) } : input, o);
    if (was) {
      model.set(input);
      for (const l of Object.values(links)) l.begin();
    }
    const h: Held = { links, model, source, kinds, data: ask.data === true, runs: false, owed: true, bad: signal(false) };
    this.held.set(ask.node, h);
    this.place(ask.node)(h);
  }

  /** Work out all that follows, a model that fails (or one of `failed`) giving what it last gave. */
  private settle(failed: Set<string>) {
    settle();
    for (let more = this.held.size; more >= 0; more--) {
      for (const node of this.woken) {
        const h = this.followed.has(node) ? this.held.get(node) : undefined, bad = failed.has(node) || !!h?.model.failed();
        if (h && bad !== h.bad()) { write(); h.bad(bad); }
      }
      if (!settle()) return;
    }
  }

  /** The bytes of what changed, good until the next run. */
  run({ asks, rest, back }: LiveRun): Uint8Array {
    this.runs++;
    const anew = first(asks);
    this.put([...rest, ...anew.map((a) => a.node)]);
    const now = back.filter((n) => !asks.some((a) => a.node === n));
    if (now.length || this.back.length) write();
    for (const n of this.back) if (!now.includes(n)) this.gate(n)(false);
    for (const n of now) this.gate(n)(true);
    this.back = now;
    const answers = new Map<string, ModelAnswer & { act?: ModelAnswer[] }>();
    for (const ask of [...anew, ...asks.filter((a) => a.source === undefined)]) {
      const a: ModelAnswer & { act?: ModelAnswer[] } = { node: ask.node, seq: ask.seq };
      answers.set(ask.node, a);
      try {
        if (ask.source !== undefined) this.set(ask);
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
          // Each action's answer goes with it, also that it failed: what it sets is the person's.
          const said: ModelAnswer = { node: ask.node, seq };
          (a.act ??= []).push(said);
          try { said.action = { name, set: JSON.stringify(h.model.act(name, args ?? {}) ?? {}) }; } catch (e) { said.failed = text(e); }
        }
        if (ask.dt) h.model.tick(ask.dt);
      } catch (e) {
        a.failed = text(e);
      }
    }
    this.pack.start();
    this.settle(new Set([...answers].flatMap(([n, a]) => (a.failed === undefined ? [] : [n]))));
    for (const node of answers.keys()) if (this.held.has(node)) this.woken.add(node);
    // One that is kept back stays for the run that lets it.
    for (const node of [...this.woken]) {
      const h = this.held.get(node);
      if (now.includes(node)) continue;
      this.woken.delete(node);
      // One that failed as it was set up may have begun to follow.
      if (!h) continue;
      const a = answers.get(node) ?? { node, seq: 0 };
      answers.delete(node);
      // What it has to say waits while it fails.
      const f = a.failed === undefined ? h.model.flush() : null, ran = h.runs;
      // Whether it wants time follows its signals, and is said when it turns.
      try { h.runs = h.model.running(); } catch { h.runs = false; }
      const runs = h.runs, turned = runs !== ran;
      const acts = a.act?.filter((x) => x.failed !== undefined) ?? [];
      for (const x of a.act ?? []) if (x.action) this.pack.model({ ...x, runs });
      if (!f || f.errors) {
        const failed = a.failed ?? f!.errors!.join('\n');
        // Said once, and to whoever asks.
        if (a.seq || turned || h.failed !== failed) this.pack.model({ node, seq: a.seq, failed, runs });
        h.failed = failed;
        continue;
      }
      const recovered = h.failed !== undefined;
      h.failed = undefined;
      const { outputs, ...change } = f, sent = Object.keys(outputs).length > 0, size = sizeOf(h.model.size.value);
      const changed = change.made.length + change.gone.length + change.said.length > 0 || !!change.order || sent || size?.w !== h.size?.w || size?.h !== h.size?.h;
      const had = h.size;
      h.size = size;
      h.model.send(h.data);
      if (a.seq || changed || recovered || turned) {
        try { this.pack.model({ ...a, fresh: h.owed, change, outputs: sent ? outputs : undefined, size: size ?? (had ? { w: 0, h: 0 } : undefined), runs }); } catch (e) {
          // What changed is lost with it, so it is set up anew when it is next asked.
          this.pack.model({ node, seq: a.seq, fresh: true, failed: text(e) });
          write();
          this.put([node]);
          continue;
        }
      }
      h.owed = false;
      // Last, so that it is what is shown: the picture is good all the same.
      for (const x of acts) this.pack.model({ ...x, runs });
    }
    // One that could not be set up holds nothing, and is told everything next time.
    for (const [node, a] of answers) this.pack.model({ node, seq: a.seq, fresh: true, failed: a.failed ?? 'it was never set up' });
    return this.pack.taken();
  }
}

/** Those to be set up, each after those it follows. */
function first(asks: LiveAsk[]): LiveAsk[] {
  const all = new Map(asks.flatMap((a) => (a.source === undefined ? [] : [[a.node, a] as const]))), out: LiveAsk[] = [];
  const take = (a: LiveAsk) => {
    if (!all.delete(a.node)) return;
    for (const l of a.links ?? []) { const up = all.get(l.node); if (up) take(up); }
    out.push(a);
  };
  for (const a of [...all.values()]) take(a);
  return out;
}

const sizeOf = (v: unknown) => (Array.isArray(v) && v.length > 1 && v.slice(0, 2).every((x) => Number.isFinite(x) && x > 0) ? { w: Number(v[0]), h: Number(v[1]) } : undefined);
