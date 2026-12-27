/**
 * The programs of a document (`code:js`) inside the worker: the half of the
 * graph that is expensive to move, their state, values and shapes. Rust says
 * who has a turn and when (plans/specs/crossing.md): each batch holds none
 * that reads another of it. Here nothing is decided but whether a turn went
 * well.
 */
import { compile, data, Failed, same, settle, WIDEST, wire, type Setup, type Wired } from '../model/live';
import { inputsOf } from './model_inputs';
import { arraysIn, Packer, Said, type TurnAnswer } from './pack';
import { unpack } from './unpack';

/** In place of a field's value: another program's output, which is held here. */
export class Here { constructor(readonly node: string, readonly output: string) {} }

export type Turn = {
  node: string;
  /** Make it anew, with all its `fields`. */
  source?: string;
  /** With `source`: the number its functions are timed under. */
  owner?: number;
  fields?: Record<string, unknown>;
  /** What is wanted of its outputs from now on ('*': of each): 1, to know when one has another value; 2, the value too. */
  wants?: Record<string, 1 | 2>;
  /** A stroke of its is over (1), or what its last action wrote was refused (2). */
  undo?: 1 | 2;
  /** The seconds that have passed for it. */
  dt?: number;
  actions?: { name: string; args: { phase?: 'move' | 'end' | 'cancel' } | null }[];
};
/** `gone`: those that are no more. */
export type Batch = { run: number; gone: string[]; turns: Turn[] };

type Held = {
  model: Wired; kinds: unknown; wants: Record<string, 1 | 2>; size?: { w: number; h: number };
  /** Nothing of it was sent yet: the first picture is all of it. */
  owed: boolean;
  /** Its clock stands: a step failed, and nothing changed since. */
  stands: boolean;
  /** Of each output that is wanted: how it was, as given and as it was said, or why it failed. */
  said: Map<string, { raw?: unknown; v?: unknown; failed?: string; sent: boolean; arrays?: unknown[] }>;
};

/** What went wrong, in words, whatever was thrown. */
const text = (e: unknown) => {
  try { return e instanceof Error ? `${e.name}: ${e.message}` : String(e); } catch { return 'it threw something that has no words'; }
};
const brief = (e: unknown) => (e instanceof Error ? e.message : text(e));

export class LiveModels {
  private held = new Map<string, Held>();
  /** What others read here, by whose it is: what Rust was last told. Of one that is made anew, what the last one gave stands until it gives. */
  private given = new Map<string, Held['said']>();
  private setups = new Map<string, Setup>();
  private pack = new Packer();

  private fields(t: Turn, kinds: unknown): Record<string, unknown> {
    const has = (of: Record<string, unknown>) => Object.fromEntries(Object.entries(of).map(([k, v]) => [k, v instanceof Here ? this.output(v) : v]));
    const { _ui, ...own } = t.fields ?? {}, out: Record<string, unknown> = inputsOf(has(own), kinds);
    if (_ui) out._ui = has(_ui as Record<string, unknown>);
    return out;
  }
  private output({ node, output }: Here) {
    const v = this.given.get(node)?.get(output)?.v;
    return v !== undefined ? v : new Failed(new Error(`the model it reads, ${node}, has no answer`));
  }
  /** What `tell.rs` wrote. */
  read(bytes: Uint8Array): Batch {
    return unpack(bytes, (node, output, at) => {
      const of = this.given.get(node)?.get(output), a = of && (of.arrays ??= arraysIn(of.v))[at];
      if (!a) throw new Error(`the typed array ${at} of ${output} of ${node} is not here`);
      return a;
    });
  }

  private make(t: Turn): Held {
    const source = t.source!, kinds = t.fields?._kinds;
    this.held.get(t.node)?.model.stop();
    this.held.delete(t.node);
    let setup = this.setups.get(source);
    if (!setup) {
      if (this.setups.size > 64) this.setups.clear();
      this.setups.set(source, (setup = compile(source, t.owner)));
    }
    const h: Held = { model: wire(setup, this.fields(t, kinds), { owner: t.owner, outputs: false }), kinds, wants: {}, owed: true, stands: false, said: new Map() };
    this.held.set(t.node, h);
    return h;
  }

  /** Its turn: told what is new, given time, asked its actions until one writes, and then its picture. */
  private turn(t: Turn): TurnAnswer {
    const a: TurnAnswer = { node: t.node };
    let h = this.held.get(t.node);
    try {
      if (t.source !== undefined) h = this.make(t);
      else if (!h) throw new Error('it was never set up');
      if (t.wants) {
        h.wants = t.wants;
        // What is not wanted any more is told whole when it is again.
        h.said = new Map([...h.said].filter(([k]) => k in t.wants! || '*' in t.wants!));
      }
      if (t.source === undefined) {
        if (t.undo) h.model.undo(t.undo === 2);
        h.model.set(this.fields(t, h.kinds));
      }
      let step: string | undefined;
      if (t.dt === undefined) h.stands = false;
      // A step that fails did not happen. All else that is new did.
      else try { h.model.tick(t.dt); } catch (e) { h.stands = a.step = true; a.refused = step = text(e); }
      for (const { name, args } of t.actions ?? []) {
        a.acted = (a.acted ?? 0) + 1;
        let set: Record<string, unknown> | undefined;
        try { set = h.model.act(name, args ?? {}); } catch (e) { a.refused = text(e); a.step = false; continue; }
        // What came to nothing before one that works is over, but for the step: its clock stands.
        a.refused = step;
        a.step = step !== undefined;
        // The document writes it first. Its picture comes with what that made of it.
        // Nothing is left to do of this turn: it would be done in another's, who would be to blame for it.
        if (set && Object.keys(set).length) {
          settle();
          return { ...a, action: { name, set: JSON.stringify(set) }, runs: this.runs(h) };
        }
      }
      const wants = this.wanted(h), f = h.model.flush();
      if (f.errors) return { ...a, failed: f.errors.join('\n'), runs: this.runs(h) };
      const outputs = this.outputs(h, wants), size = sizeOf(h.model.size.value), had = h.size, fresh = h.owed;
      h.size = size;
      h.owed = false;
      return { ...a, fresh, change: f, outputs, size: size ?? (had ? { w: 0, h: 0 } : undefined), runs: this.runs(h) };
    } catch (e) {
      settle();
      return { ...a, failed: text(e), fresh: !h || !this.held.has(t.node), runs: h && this.runs(h) };
    }
  }

  private runs(h: Held) { try { return !h.stands && h.model.running(); } catch { return false; } }

  /** The outputs that are wanted, and how. */
  private wanted(h: Held): Map<string, number> {
    const { '*': each = 0, ...named } = h.wants, outs = h.model.outs;
    const wants = new Map(Object.entries<number>(named));
    if (each) for (const k of Object.keys(outs)) wants.set(k, Math.max(each, wants.get(k) ?? 0));
    if (wants.size > WIDEST) throw new Error(`more than ${WIDEST} outputs are read: give a list`);
    return wants;
  }
  /** What is new of them. One that fails is its own failure. */
  private outputs(h: Held, wants: Map<string, number>): Record<string, unknown> | undefined {
    const out: Record<string, unknown> = {}, outs = h.model.outs;
    // What others read stays as it is until this is packed.
    h.said = new Map(h.said);
    for (const [k, want] of wants) {
      const was = h.said.get(k), send = want === 2;
      try {
        const raw = outs[k]?.();
        const v = was && raw === was.raw && was.failed === undefined ? was.v : data(raw), other = !was || was.failed !== undefined || !same(was.v, v);
        if (!other && (!send || was!.sent)) { was!.raw = raw; was!.sent = send; continue; }
        // What is sent is what is held: Rust names the arrays in it by their place.
        const held = other ? v : was!.v;
        h.said.set(k, { raw, v: held, sent: send });
        out[k] = held === undefined ? undefined : send ? held : new Said('here');
      } catch (e) {
        const failed = brief(e);
        if (was?.failed === failed) continue;
        h.said.set(k, { failed, sent: true });
        out[k] = new Said('failed', failed);
      }
    }
    return Object.keys(out).length ? out : undefined;
  }

  /** The bytes of what changed, good until the next run. */
  run({ run, gone, turns }: Batch): Uint8Array {
    for (const n of gone) { this.held.get(n)?.model.stop(); this.held.delete(n); this.given.delete(n); }
    this.pack.start(run);
    for (const t of turns) {
      const a = this.turn(t);
      try {
        this.pack.turn(a);
        if (a.change) this.given.set(t.node, this.held.get(t.node)!.said);
      } catch (e) {
        // What changed is lost with it, so it is made anew.
        this.held.get(t.node)?.model.stop();
        this.held.delete(t.node);
        this.pack.turn({ node: t.node, acted: a.acted, fresh: true, failed: text(e) });
      }
    }
    return this.pack.taken();
  }
}

const sizeOf = (v: unknown) => (Array.isArray(v) && v[0] > 0 && v[1] > 0 && Number.isFinite(v[0]) && Number.isFinite(v[1]) ? { w: v[0], h: v[1] } : undefined);
