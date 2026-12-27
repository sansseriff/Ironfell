/**
 * The live models of a document (`code:js`, plans/specs/one-graph.md §3.3),
 * inside the model worker. Each stays set up between asks, a model reads its
 * upstream's outputs directly, and a run answers with what changed in all of
 * them (`pack.ts`), asked for or not.
 */
import { compile, Failed, settle, wire, type Rested, type Setup, type Wired } from '../model/live';
import { inputsOf } from './model_inputs';
import { Packer, type ModelAnswer } from './pack';

/** An input that is another model's output: `or` where that has none by its name. */
type Link = { field: string; node: string; path: string[]; or?: unknown };
export type LiveAsk = {
  node: string;
  seq: number;
  /** Set it up with all of `input`, not some of it. */
  source?: string;
  input: Record<string, unknown>;
  links?: Link[];
  /** Whether it sends its outputs from now on. */
  data?: boolean;
  /** It sends them this time, whatever it does otherwise. */
  once?: boolean;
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
  /** What others read of it, by output, as when it last went well: '' for all of them. */
  given: Map<string, unknown>;
};
type Answer = ModelAnswer & { act?: ModelAnswer[] };

/** How often in a run models that read each other go round. The rest waits for the next. */
const ROUNDS = 8;

/** What went wrong, in words, whatever was thrown. */
const text = (e: unknown) => {
  try { return e instanceof Error ? `${e.name}: ${e.message}` : String(e); } catch { return 'it threw something that has no words'; }
};

/**
 * One rule says when what a model works out counts: its turn has ended and
 * nothing in it failed. Models have their turns after those they read, and
 * read what those have `given`; so what a failed step, action or drawing
 * left half done is seen by nobody.
 */
export class LiveModels {
  private held = new Map<string, Held>();
  /** The state of those at rest, to go on from. */
  private resting = new Map<string, Rested & { source: string }>();
  /** What each reads of others. */
  private links = new Map<string, Link[]>();
  /** Who reads each, and which come first: worked out again when links change. */
  private order: { readers: Map<string, Set<string>>; rank: Map<string, number> } | null = null;
  /** Those kept back, or left when models read each other in a circle, to have their turn in a later run. */
  private later = new Set<string>();
  private setups = new Map<string, Setup>();
  private pack = new Packer();

  private arrange() {
    if (this.order) return this.order;
    const readers = new Map<string, Set<string>>(), rank = new Map<string, number>();
    const place = (n: string): number => {
      const known = rank.get(n);
      if (known !== undefined) return known;
      // In a circle, whoever is come to first goes first.
      rank.set(n, 0);
      const r = 1 + Math.max(-1, ...(this.links.get(n) ?? []).map((l) => place(l.node)));
      rank.set(n, r);
      return r;
    };
    for (const [n, all] of this.links) {
      place(n);
      for (const l of all) { let r = readers.get(l.node); if (!r) readers.set(l.node, (r = new Set())); r.add(n); }
    }
    return (this.order = { readers, rank });
  }

  private follow(node: string, links: Link[] | undefined) {
    if (links?.length) this.links.set(node, links); else if (!this.links.delete(node)) return;
    this.order = null;
  }

  /** What `node` reads of others now. One that is not there or never went well says nothing, and what was read of it before stands. */
  private read(node: string): Record<string, unknown> {
    const out: Record<string, unknown> = {};
    for (const { field, node: up, path, or } of this.links.get(node) ?? []) {
      const given = this.held.get(up)?.given, name = path[0] ?? '';
      if (!given?.has(name)) continue;
      let v = given.get(name);
      for (const k of path.slice(1)) v = (v as Record<string, unknown> | null | undefined)?.[k];
      out[field] = v === undefined ? or : v;
    }
    return out;
  }

  /** Put models away. What each has is kept. */
  private put(nodes: string[]) {
    for (const n of nodes) {
      const h = this.held.get(n);
      this.follow(n, undefined);
      this.later.delete(n);
      if (!h) continue;
      this.resting.set(n, { source: h.source, ...h.model.rested() });
      h.model.stop();
      this.held.delete(n);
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
    const input: Record<string, unknown> = { ...inputsOf(ask.input, kinds), _ui: ask.input._ui };
    for (const l of ask.links ?? []) input[l.field] = new Failed(new Error(`the model it reads, ${l.node}, ${this.held.has(l.node) ? 'fails' : 'has no answer'}`));
    Object.assign(input, this.read(ask.node));
    // It goes on with what it had, and is told what is new: it knows itself what that changes.
    const before = Object.entries(was?.input ?? {}).filter(([k, v]) => k in input && !(v instanceof Failed));
    const model = wire(setup, { ...input, ...Object.fromEntries(before) }, { owner: ask.owner, outputs: ask.data === true, states: was?.states });
    if (was) model.set(input);
    this.held.set(ask.node, { model, source, kinds, data: ask.data === true, runs: false, owed: true, given: new Map() });
  }

  /** `node`'s turn: it is told what is new, does what it is asked, and all that follows in it. Whether those that read it have something new. */
  private turn(node: string, ask: LiveAsk | undefined, a: Answer): boolean {
    try {
      if (ask?.source !== undefined) this.set(ask);
      const h = this.held.get(node);
      if (!h) throw new Error('it was never set up');
      if (ask && ask.source === undefined) {
        const { _ui, ...input } = ask.input;
        if (_ui) h.model.set({ _ui });
        h.model.set(inputsOf(input, h.kinds));
        if (ask.data !== undefined) h.model.send((h.data = ask.data));
      }
      if (ask?.source === undefined) h.model.set(this.read(node));
      if (ask?.once) h.model.send(true);
      for (const { name, args, seq } of ask?.actions ?? []) {
        // Each action's answer goes with it, also that it failed: what it sets is the person's.
        const said: ModelAnswer = { node, seq };
        (a.act ??= []).push(said);
        try { said.action = { name, set: JSON.stringify(h.model.act(name, args ?? {}) ?? {}) }; } catch (e) { said.failed = text(e); }
      }
      if (ask?.dt) h.model.tick(ask.dt);
      settle();
      return !h.model.failed() && this.give(node, h);
    } catch (e) {
      a.failed = text(e);
      return false;
    }
  }

  /** It went well: those that read it see what it works out now. An output that is read and fails is a failure of its own. */
  private give(node: string, h: Held): boolean {
    const readers = this.arrange().readers.get(node), next = new Map<string, unknown>();
    let fresh = false;
    for (const r of readers ?? []) for (const l of this.links.get(r)!) {
      const name = l.path[0] ?? '';
      if (l.node !== node || next.has(name)) continue;
      let v: unknown;
      try { v = h.model.output(l.path[0]); } catch (e) { throw new Error(`output "${name}": ${e instanceof Error ? e.message : text(e)}`); }
      next.set(name, v);
      fresh ||= !h.given.has(name) || h.given.get(name) !== v;
    }
    h.given = next;
    return fresh;
  }

  /** The bytes of what changed, good until the next run. */
  run({ asks, rest, back }: LiveRun): Uint8Array {
    const by = new Map(asks.map((a) => [a.node, a])), anew = asks.filter((a) => a.source !== undefined);
    this.put([...rest, ...anew.map((a) => a.node)]);
    for (const a of anew) this.follow(a.node, a.links);
    const { readers, rank } = this.arrange(), held = new Set(back.filter((n) => !by.has(n))), turns = new Map<string, number>(), answers = new Map<string, Answer>();
    const waits = new Set([...by.keys(), ...this.later]);
    // One that is newly read has to give what it had no reason to work out.
    for (const a of anew) for (const l of a.links ?? []) if (!this.held.get(l.node)?.given.has(l.path[0] ?? '')) waits.add(l.node);
    this.later.clear();
    while (waits.size) {
      let node = '';
      for (const n of waits) if (!node || (rank.get(n) ?? 0) < (rank.get(node) ?? 0)) node = n;
      waits.delete(node);
      const ask = by.get(node), n = turns.get(node) ?? 0;
      if (!ask && !this.held.has(node)) continue;
      if (held.has(node) || n === ROUNDS) { this.later.add(node); continue; }
      turns.set(node, n + 1);
      let a = answers.get(node);
      if (!a) answers.set(node, (a = { node, seq: ask?.seq ?? 0 }));
      if (this.turn(node, n ? undefined : ask, a)) for (const r of readers.get(node) ?? []) waits.add(r);
    }
    this.pack.start();
    for (const [node, a] of answers) {
      const h = this.held.get(node);
      // One that could not be set up holds nothing, and is told everything next time.
      if (!h) { this.pack.model({ node, seq: a.seq, fresh: true, failed: a.failed ?? 'it was never set up' }); continue; }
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
          this.put([node]);
          continue;
        }
      }
      h.owed = false;
      // Last, so that it is what is shown: the picture is good all the same.
      for (const x of acts) this.pack.model({ ...x, runs });
    }
    return this.pack.taken();
  }
}

const sizeOf = (v: unknown) => (Array.isArray(v) && v[0] > 0 && v[1] > 0 && Number.isFinite(v[0]) && Number.isFinite(v[1]) ? { w: v[0], h: v[1] } : undefined);
