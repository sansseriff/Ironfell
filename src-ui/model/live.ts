/**
 * A code model (`code:js` in a document, plans/specs/one-graph.md §3): it is
 * set up once, and afterwards only the functions whose signals changed run
 * again. `runtime/live_models.ts` holds a document's, `live-prompt.ts` says
 * how one is written, `live-check.ts` finds what stayed still and should not have.
 *
 * The signals are alien-signals (MIT), wrapped: a failure is kept as a value
 * and thrown where it is read, so one bad item never stops another.
 */
import { computed, effect, endBatch, setActiveSub, signal, startBatch } from 'alien-signals';
import { arrow, lathe, tube, tubeColors } from './revolve';
import { camel, checked, dragFrom, dragOf, LEAVES, type Kind, type Now, type Props, type Within } from './drawn';
import { link } from './link';
import { hexColour, itemId, mixed, tokensOf, ui as base, type DragTarget, type SceneItem, type Tokens } from './scene';

/** What is going on: a model being set up reads no signal, a function that draws writes none. */
type Phase = 'setup' | 'draw' | 'act';
let phase: Phase = 'act';
function during<T>(p: Phase, f: () => T): T {
  const was = phase;
  phase = p;
  // Only what draws is tracked.
  const sub = p === 'draw' ? undefined : { was: setActiveSub(undefined) };
  try { return f(); } finally { phase = was; if (sub) setActiveSub(sub.was); }
}

let open = false;
/** What is written from here on is taken together, at the next flush. */
export function write() {
  if (phase !== 'act') throw new Error('state is written in an action or a ui.tick, not while the picture is worked out');
  if (!open) { open = true; startBatch(); }
}
/** Work out all that follows from what was written, if anything was. */
export function settle(): boolean {
  const any = open;
  if (open) { open = false; endBatch(); }
  return any;
}

/** Whose function runs now, told to `beat`: what a host watches to say which model never ends. */
let owner = 0;
export const pulse = { beat: (_owner: number) => {} };
function owned<T>(who: number, f: () => T): T {
  const was = owner;
  pulse.beat((owner = who));
  try { return f(); } finally { pulse.beat((owner = was)); }
}

/** What failed, in the place of its value: it is thrown where that is read. An input can be one. */
export class Failed { constructor(readonly why: unknown) {} }
/** Counts what may write: an action, a step of a clock. A buffer is changed in a copy, made at its first edit in each, so that what was given out, or is to be put back, stays as it was. */
let turn = 0;
/** Arrays of a `ui.buffer`: the same one may hold other numbers after a second edit in one turn. */
const buffers = new WeakSet<object>();
class Changed { constructor(readonly value: unknown) {} }
const isBuffer = (v: unknown): v is object => typeof v === 'object' && v !== null && buffers.has(v);

function derive<T>(f: () => T): () => T {
  let busy = false;
  const mine = owner;
  const cell = computed(() => {
    busy = true;
    try {
      const v = owned(mine, () => during('draw', f));
      return isBuffer(v) ? new Changed(v) : v;
    } catch (why) { return new Failed(why); } finally { busy = false; }
  });
  return () => {
    if (busy) throw new Error('a ui.derived reads itself, directly or through another');
    const v = cell();
    if (v instanceof Failed) throw v.why;
    return (v instanceof Changed ? v.value : v) as T;
  };
}

export type Signal<T> = () => T;
export type State<T> = Signal<T> & { set(v: T): void; update(f: (v: T) => T): void };
export type Buffer<T> = Signal<T> & { edit(f: (v: T) => void): void };
const nameOf = new WeakMap<object, string>();

/** A signal as a model holds it: a function to call, and loud when used as if it were its value. */
function shown<T, M>(get: () => T, name: string, methods: M & object): Signal<T> & M {
  const call = () => {
    if (phase === 'setup') throw new Error(`${name} is read while the model is set up, which happens once, so it would never change. Read it inside a function: x: () => ${name}()`);
    return get();
  };
  const wrong = (how: string): never => { throw new Error(`${name} is a signal: call it to get its value, ${how}`); };
  // The traps are on its prototype, so that a call costs nothing more.
  const traps = new Proxy({}, {
    get(_, k) {
      if (k === Symbol.toPrimitive) return wrong(`${name}()`);
      if (typeof k === 'string') return wrong(`${name}().${k}`);
    },
    set: (_, k) => wrong(`and change state with ${name}.set(…), not ${name}.${String(k)} = …`),
    has: (_, k) => wrong(`'${String(k)}' in ${name}()`),
  });
  for (const k of ['name', 'length', 'prototype', 'arguments', 'caller']) Reflect.deleteProperty(call, k);
  Object.defineProperty(call, '…', { enumerable: true, get: () => wrong(`{ ...${name}() }`) });
  const out = Object.setPrototypeOf(Object.defineProperties(call, Object.getOwnPropertyDescriptors(methods)), traps) as Signal<T> & M;
  nameOf.set(out, name);
  return out;
}

const isPlain = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && [Object.prototype, null].includes(Object.getPrototypeOf(v));
const isFn = (v: unknown): v is () => unknown => typeof v === 'function';

/** Whether a property is live: a function, or a small list or record holding one. */
const isLive = (v: unknown): boolean => isFn(v) || (Array.isArray(v) ? v.slice(0, 16).some(isLive) : isPlain(v) && Object.values(v).some(isLive));
/** Its value now. `callbacks` are functions the library calls itself. */
function now(v: unknown, callbacks?: Set<string>): unknown {
  if (isFn(v)) return v();
  if (!isLive(v)) return v;
  if (Array.isArray(v)) return v.map((x) => now(x));
  return Object.fromEntries(Object.entries(v as object).map(([k, x]) => [k, callbacks?.has(k) ? x : now(x, callbacks)]));
}

/** Equal by value: what a leaf would show. */
export function same(a: unknown, b: unknown): boolean {
  if (a === b || (a !== a && b !== b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || !a || !b) return false;
  // Who reads an array may ask what kind it is.
  if (a.constructor !== b.constructor && (Array.isArray(a) || ArrayBuffer.isView(a) || Array.isArray(b) || ArrayBuffer.isView(b))) return false;
  if (Array.isArray(a) || ArrayBuffer.isView(a)) {
    const p = a as ArrayLike<unknown>, q = b as ArrayLike<unknown>;
    if (p.length !== q.length) return false;
    for (let i = 0; i < p.length; i++) if (p[i] !== q[i] && !same(p[i], q[i])) return false;
    return true;
  }
  const p = a as Record<string, unknown>, q = b as Record<string, unknown>, keys = Object.keys(p);
  return keys.length === Object.keys(q).length && keys.every((k) => k in q && same(p[k], q[k]));
}

/** The kinds of typed array that are data, by the number they go by (`array.rs`). */
export const ARRAYS = [Float32Array, Float64Array, Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array] as const;
export type Typed = InstanceType<(typeof ARRAYS)[number]>;
/** How deep lists and records may go in each other, and how many fields a record has: `query/live.rs` reads no more. */
const DEEPEST = 64;
export const WIDEST = 0xffff;
/**
 * A copy of what a model says as data, which does not change behind the
 * reader's back. It throws at what is not data, here where the model is
 * known, so all that is packed can be. A list stays a list and a typed array
 * the kind it is, whoever reads it (crossing.md §6); a gap among numbers is NaN.
 * Who packs it at once needs no `copy` of its typed arrays.
 */
export function data(v: unknown, deep = 0, copy = true): unknown {
  switch (typeof v) {
    case 'number': case 'string': case 'boolean': case 'undefined': return v;
    case 'object': break;
    default: throw new Error(`a ${typeof v} is not data: use numbers, text, booleans, arrays and plain objects`);
  }
  if (v === null) return v;
  if (deep === DEEPEST) throw new Error(`it goes deeper than ${DEEPEST} lists and records in each other, or holds itself`);
  if (Array.isArray(v)) {
    let numbers = 0, gaps = 0;
    const out: unknown[] = [];
    // A place that was never filled is a gap too, which `map` passes over.
    for (let i = 0; i < v.length; i++) {
      const x = v[i];
      if (typeof x === 'number') { numbers++; out.push(x); } else if (x === undefined || x === null) { gaps++; out.push(null); } else out.push(data(x, deep + 1, copy));
    }
    return gaps && numbers && numbers + gaps === out.length ? out.map((x) => x ?? NaN) : out;
  }
  if (ArrayBuffer.isView(v)) {
    if (!ARRAYS.some((A) => v.constructor === A)) throw new Error(`a ${v.constructor.name} is not data: use a Float32Array, or another array of numbers`);
    return copy ? (v as Float32Array).slice() : v;
  }
  const out: Record<string, unknown> = {}, all = Object.entries(v);
  if (all.length > WIDEST) throw new Error(`a record of ${all.length} fields is too wide: use a list`);
  for (const [k, x] of all) if (x !== undefined) out[k] = data(x, deep + 1, copy);
  return out;
}
/** What an action sets is written in the document, which has lists. */
function written(v: unknown, name: string) {
  if (ArrayBuffer.isView(v)) throw new Error(`the action sets ${name} to a ${v.constructor.name}, which no document holds: use Array.from(…), or keep it in a ui.buffer`);
  if (typeof v === 'object' && v !== null) for (const x of Object.values(v)) if (typeof x === 'object') written(x, name);
}

// What a scene is made of, beside items: lists matched by key, and an item built whole.
class Each {
  /** `named`: an item without a key takes its entry's. */
  constructor(readonly list: () => unknown[], readonly key: (x: any, i: number) => unknown, readonly make: (x: any, key: string, i: Signal<number>) => Entry, readonly named = true) {}
  /** So that `...plot.grid` is the list too. */
  *[Symbol.iterator]() { yield this; }
}
class Whole { constructor(readonly key: string, readonly item: () => SceneItem) {} }
type Live<T> = T | (() => T);
type LiveItem = { kind: string } & Record<string, unknown>;
export type Entry = LiveItem | Each | Whole | Entry[] | null | undefined | false;

const itemOf = (kind: string) => (p: Record<string, unknown>): LiveItem => ({ kind, ...p });
/** A list whose items are worked out together, each still written only where it changed. */
const items = (list: () => SceneItem[]) => new Each(list, (i: SceneItem) => i.key, (i: Signal<SceneItem>, key) => new Whole(key, i));
/** A pure helper that, given a function for any option, answers a live value instead. */
const lively = <A, R>(f: (o: A) => R) => (o: A): R | (() => R) => (isLive(o) ? derive(() => f(now(o) as A)) : f(o));
const nameIn = (input: string | Signal<unknown>) => (isFn(input) ? nameOf.get(input)! : input);

function plot(o: Record<string, unknown>) {
  const callbacks = new Set(['format']);
  // Inside a function it is worked out like anything else there: a plain panel, of plain items.
  if (phase === 'draw') return base.plot(now(o, callbacks) as Parameters<typeof base.plot>[0]);
  const panel = derive(() => base.plot(now(o, callbacks) as Parameters<typeof base.plot>[0]));
  type Panel = ReturnType<typeof panel>;
  const part = (name: 'curve' | 'band' | 'reference' | 'point') => (key: string, ...rest: unknown[]) =>
    new Whole(key, () => (panel()[name] as (...a: unknown[]) => SceneItem)(key, ...rest.map((x) => now(x))));
  const at = (k: 'X' | 'Y' | 'R') => (v: number) => panel()[k](v);
  return {
    X: at('X'), Y: at('Y'), R: at('R'), grid: items(() => panel().grid),
    curve: part('curve'), band: part('band'), reference: part('reference'), point: part('point'),
    stack(xs: unknown, layers: [string, unknown, unknown][]) {
      const all = derive(() => panel().stack(...([now(xs), layers.map((l) => l.map((x) => now(x)))] as Parameters<Panel['stack']>)));
      return layers.map(([key], i) => new Whole(key, () => all()[i]));
    },
  };
}

/** What a model's setup gets as its second argument, beside what only one model has (`wire`). */
const shared = {
  niceStep: base.niceStep, measure: base.measure, fmt: base.fmt, stack: base.stack, grid: base.grid,
  ...Object.fromEntries((['group', 'rect', 'circle', 'ellipse', 'line', 'points', 'polyline', 'path', 'text', 'mesh3d', 'raster', 'polyline3'] as const).map((k) => [k, itemOf(k)])),
  arrow: lively(arrow), lathe: lively(lathe), tube: lively(tube),
  tubeColors: (o: Parameters<typeof tubeColors>[0], sample: Parameters<typeof tubeColors>[1]) => lively((x: typeof o) => tubeColors(x, sample))(o),
  plot,
  copies: (geometry: unknown, list: Record<string, unknown>[]) => {
    const shape = isFn(geometry) ? derive(geometry) : geometry;
    return list.map((i) => ({ ...i, kind: 'mesh3d', shape: 'indexed', geometry: shape }));
  },
  labels: (list: Live<Parameters<typeof base.labels>[0]>, o: object = {}) =>
    isLive(list) || isLive(o) ? items(() => base.labels(now(list) as Parameters<typeof base.labels>[0], now(o) as object)) : base.labels(list as Parameters<typeof base.labels>[0], o),
  override: (input: string | Signal<unknown>, key: string, field: string): DragTarget => ({ input: nameIn(input), key, field }),
  input: (input: string | Signal<unknown>): DragTarget => ({ input: nameIn(input) }),
  derived: <T>(f: () => T): Signal<T> => {
    if (!isFn(f)) throw new Error('ui.derived takes a function: ui.derived(() => …)');
    return shown(derive(f), 'this ui.derived', {});
  },
  untrack: <T>(f: () => T): T => {
    const was = setActiveSub(undefined), at = phase;
    if (at === 'setup') phase = 'act';
    try { return f(); } finally { phase = at; setActiveSub(was); }
  },
  each: <T>(list: () => T[], key: (x: T, i: number) => unknown, make: (x: Signal<T>, key: string, i: Signal<number>) => Entry) => {
    if (!isFn(list) || !isFn(key) || !isFn(make)) throw new Error('ui.each(() => list, x => x.id, (x, key) => item): three functions. A list that never changes needs no ui.each: list.map(x => item)');
    return new Each(list, key, make);
  },
  items: (list: () => SceneItem[]) => {
    if (!isFn(list)) throw new Error('ui.items(() => [ui.rect(…), …]) takes a function that makes a list of finished items');
    return items(list);
  },
  when: (on: () => unknown, yes: () => Entry, no?: () => Entry) => {
    if (!isFn(on) || !isFn(yes)) throw new Error('ui.when(() => condition, () => item, () => otherwise): functions');
    return new Each(() => (on() ? [yes] : no ? [no] : []), (f) => (f === yes ? 'yes' : 'no'), (f: () => Signal<() => Entry>) => (during('act', f) as unknown as () => Entry)(), false);
  },
};

type Args = { phase?: 'move' | 'end' | 'cancel'; [k: string]: unknown };
type Definition = { outputs?: Record<string, unknown>; actions?: Record<string, (args: Args) => { set?: Record<string, unknown> } | void>; scene?: Entry; size?: Live<[number, number]> };
export type Setup = (inputs: Record<string, Signal<any>>, ui: any) => Definition;
/** A shape as Iron holds it: its number in this setup, never used twice, and what was last said of each of its leaves (`drawn.ts`). */
export type Drawn = { n: number; id: string; kind: Kind; values: unknown[]; about: About; mask: number; sent: boolean };
/** What is known of a shape and not drawn. */
export type About = { id: string; key: string; kind: string; name?: unknown; meta?: unknown; drag?: Props; inert: boolean };
/** In a mask of leaves: what is known of it. */
export const ABOUT = 1 << 30;
/** What changed since the last flush: shapes made, those that went, and which leaves of others say something else. */
export type Change = { made: Drawn[]; gone: number[]; said: { it: Drawn; mask: number }[]; order: Moved | null; outputs: Record<string, unknown> };
/** Where the shapes stand otherwise: `gone` of them from the place `at` on, and these there now. */
export type Moved = { at: number; gone: number; came: number[] };
/** A place in the scene: an item's, or a list's. */
type Slot = { it?: Drawn; kids?: Slot[]; stop(): void };
/** What an entry inherits: its list's key, and the group it is in. */
type Frame = { key?: string; group?: () => Within; moves?: boolean };

export type Options = {
  /** Another's state, to go on from (`states`). */
  states?: { value: unknown }[];
  /** What `pulse` calls it. */
  owner?: number;
  /** Whether `flush` brings the outputs, which are else worked out only for who reads them (`output`). */
  outputs?: boolean;
};
/** Set a model up. */
export function wire(setup: Setup, start: Record<string, unknown>, o: Options = {}) {
  return owned(o.owner ?? 0, () => wired(setup, start, o));
}
function wired(setup: Setup, start: Record<string, unknown>, { states, outputs: wanted = true }: Options) {
  const me = owner;
  const failing = new Map<object, string>();
  let made: Drawn[] = [], gone: number[] = [], said: Drawn[] = [], moved = true, stood: number[] = [], last = 0, outDirty = new Set<string>();
  const outputs: Record<string, unknown> = {};
  let placing = false;
  const held: { get(): unknown; set(): object | null; back(was: object | null): void; stop?(): void }[] = [], ticks: { f: (dt: number) => void; on?: () => unknown }[] = [];

  // Inputs: `authored` is what the document holds, which a stroke's preview covers while it lasts.
  let { _ui, ...first } = start as { _ui?: { tokens?: unknown; size?: number[] } } & Record<string, unknown>;
  const authored: Record<string, unknown> = { ...first };
  let preview: Record<string, unknown> = {};
  const cells = Object.fromEntries(Object.entries(first).map(([k, v]) => [k, signal<unknown>(v)]));
  const show = (k: string, v: unknown) => { if (!same(peek(cells[k]), v)) { write(); cells[k](v); } };
  const names = Object.keys(first);
  const inputs = new Proxy(Object.fromEntries(names.map((k) => [k, shown(() => { const v = cells[k](); if (v instanceof Failed) throw v.why; return v; }, k, {})])), {
    get: (t, k: string) => t[k] ?? (typeof k === 'string' ? (() => { throw new Error(`no input is named "${k}" (inputs: ${names.join(', ') || 'none'})`); })() : undefined),
  });
  const tokens = signal<Tokens>(tokensOf(_ui?.tokens)), box = signal(sizeOf(_ui?.size));
  // Only an item that names a token follows the theme.
  const theme = { get: (k: string) => tokens().get(k), get size() { return tokens().size; }, keys: () => tokens().keys() } as unknown as Tokens;

  function watch(where: string, f: () => void): () => void {
    const it = {};
    const stop = during('act', () => effect(() => {
      try { owned(me, () => during('draw', f)); failing.delete(it); } catch (e) { failing.set(it, `${where}: ${e instanceof Error ? e.message : String(e)}`); }
    }));
    return () => { failing.delete(it); stop(); };
  }

  /** State whose first value is worked out from signals starts again when they change. */
  function keep<T>(init: Live<T>, name: string) {
    if (phase !== 'setup' || placing) throw new Error(`${name} belongs at the top of the model, not inside a list or a function. Keep what each item needs in one record, by key`);
    const fixed = { value: init as T };
    const from = isFn(init) ? derive(() => ({ value: ready((init as () => T)()) })) : (ready(fixed.value), () => fixed);
    // Followed for good: a signal nobody reads is worked out anew by the next
    // who does, and state would start again for that.
    const stop = isFn(init) ? during('act', () => effect(() => { try { from(); } catch { /* said to who reads it */ } })) : undefined;
    const over = signal<{ of: object; value: T } | null>(null);
    function ready(v: T) {
      if (name === 'ui.buffer') {
        if (!ArrayBuffer.isView(v) && !Array.isArray(v)) throw new Error('ui.buffer holds an array: ui.buffer(new Float32Array(n)), or a function that makes one');
        buffers.add(v);
      } else if (ArrayBuffer.isView(v)) throw new Error('ui.state is replaced, never changed in place: use ui.buffer for a typed array');
      else if (typeof v === 'object' && v !== null) Object.freeze(v);
      return v;
    }
    const get = () => { const s = from(), o = over(); return o && o.of === s ? o.value : s.value; };
    const put = (v: T) => over({ of: during('act', from), value: ready(v) });
    const was = states?.[held.length];
    if (was) try { put(was.value as T); } catch { /* it cannot begin yet, and says why when it is read */ }
    // What it was set to, if it has not begun again since. Its beginning may have been worked out anew when that is put back.
    const set = () => { try { const o = peek(() => over() as { of: object; value: T } | null); return o && o.of === peek(from) ? o : null; } catch { return null; } };
    const back = (was: object | null) => { if (set() !== was) { write(); if (was) put((was as { value: T }).value); else over(null); } };
    held.push({ get, set, back, stop });
    return { get, put };
  }

  const ui = {
    ...shared,
    mix: (from: string, to: string, t: number) => mixed(hexColour(from, undefined, theme), hexColour(to, undefined, theme), t),
    size: shown(box, 'ui.size', {}),
    state<T>(init: Live<T>): State<T> {
      const s = keep(init, 'ui.state');
      const set = (v: T) => { write(); s.put(v); };
      return shown(s.get, 'this ui.state', { set, update: (f: (v: T) => T) => set(f(during('act', s.get))) });
    },
    buffer<T extends object>(init: Live<T>): Buffer<T> {
      const s = keep(init, 'ui.buffer');
      let mine = -1;
      return shown<T, { edit(f: (v: T) => void): void }>(s.get, 'this ui.buffer', { edit(f: (v: T) => void) {
        write();
        let v = during('act', s.get);
        if (mine !== turn) { mine = turn; v = ArrayBuffer.isView(v) ? (v as unknown as Float32Array).slice() as unknown as T : structuredClone(v); }
        f(v);
        s.put(v);
      } });
    },
    tick(f: (dt: number) => void, o: { while?: () => unknown } = {}) {
      if (phase !== 'setup') throw new Error('ui.tick belongs at the top of the model');
      ticks.push({ f, on: o.while });
    },
  };

  /** The state as it was before a step, and that put back: a step that failed, or was refused, did not happen. */
  const snap = () => held.map((s) => s.set());
  const back = (was: (object | null)[]) => held.forEach((s, i) => s.back(was[i]));
  let before: (object | null)[] | null = null;
  const unveil = () => { for (const k in preview) show(k, authored[k]); preview = {}; };

  const def = during('setup', () => setup(inputs, ui));
  if (!def || typeof def !== 'object') throw new Error('the setup returns { outputs, actions, scene }');
  for (const k of Object.keys(def)) if (!['outputs', 'actions', 'scene', 'size'].includes(k)) throw new Error(`the setup returned "${k}"; it returns { outputs, actions, scene, size }`);
  const actions = def.actions ?? {};
  for (const [k, f] of Object.entries(actions)) if (!isFn(f)) throw new Error(`the action "${k}" is not a function`);

  function make(key: string, kind: Kind, name: string): Drawn {
    const id = itemId(key), it: Drawn = { n: last++, id, kind, values: [], about: { id, key, kind: name, inert: false }, mask: 0, sent: false };
    made.push(it);
    moved = true;
    return it;
  }
  function drop(it: Drawn) {
    if (it.sent) gone.push(it.n); else made = made.filter((m) => m !== it);
    it.mask = -1;
    moved = true;
  }
  function mark(it: Drawn, bit: number) {
    if (!it.sent || it.mask === -1) return;
    if (!it.mask) said.push(it);
    it.mask |= bit;
  }
  /** Leaf `i` of a shape is `v` now. */
  function put(it: Drawn, i: number, v: unknown) {
    if (same(it.values[i], v)) return;
    it.values[i] = v;
    mark(it, 1 << i);
  }
  function tell(it: Drawn, p: Now) {
    const about: About = { id: it.id, key: it.about.key, kind: it.about.kind, inert: false };
    const name = p.get('name'), meta = p.get('meta'), drag = dragOf(about.kind, p.get('drag'), p, names);
    if (name) about.name = saying('name', () => data(name));
    if (meta !== undefined) about.meta = saying('meta', () => data(meta));
    if (drag) about.drag = saying('drag', () => data(drag) as Props); else about.inert = !!p.get('inert');
    if (same(it.about, about)) return;
    it.about = about;
    mark(it, ABOUT);
  }
  const keyed = (key: unknown, kind: string) => {
    if (isFn(key)) throw new Error(`a ${kind} has a function as its key: a key is an item's identity and never changes. In a ui.each, use the key it hands you: (x, key) => …`);
    if (key === undefined || key === null || key === '') throw new Error(`a ${kind} has no key: every item needs a stable, unique key`);
    return String(key);
  };
  const saying = <T>(what: string, f: () => T): T => { try { return f(); } catch (e) { throw new Error(`${what}: ${e instanceof Error ? e.message : String(e)}`); } };

  /** A shape whose properties are values and functions: each of its leaves is watched by itself, or said once. */
  function shape(name: string, key: string, raw: Props, frame: Frame): Slot {
    const p = Object.fromEntries(Object.entries(raw).map(([k, v]) => [camel(k), v])), where = `${name} "${key}"`;
    const kind = checked(name, key, p, actions), it = make(key, kind, name), stops: (() => void)[] = [];
    const leaves = kind.leaves.map((l) => (l && (l.always || l.of.some((k) => p[k] !== undefined) || (l.within && frame.group)) ? l : undefined));
    const uses = new Map<string, number>(), moves = new Set<string>(), read: Record<string, () => unknown> = {};
    for (const l of leaves) for (const k of l?.of ?? []) uses.set(k, (uses.get(k) ?? 0) + 1);
    for (const [k, v] of Object.entries(p)) {
      // A theme's colour is the theme's to change.
      const themed = (c: unknown) => typeof c === 'string' && c.startsWith('@');
      if (isLive(v)) {
        const f = () => saying(k, () => now(v));
        read[k] = (uses.get(k) ?? 0) > 1 ? derive(f) : f;
        moves.add(k);
      } else {
        read[k] = () => v;
        if (themed(v) || (Array.isArray(v) && v.some(themed))) moves.add(k);
      }
    }
    const at: Now = { get: (k) => read[k]?.(), within: frame.group, tokens: theme };
    const follow = (moves: boolean, f: () => void) => {
      if (moves) stops.push(watch(where, f));
      // Said once: what is wrong with it stays wrong.
      else try { during('draw', f); } catch (e) { const no = {}; failing.set(no, `${where}: ${(e as Error).message}`); stops.push(() => failing.delete(no)); }
    };
    leaves.forEach((l, i) => { if (l) follow(l.of.some((k) => moves.has(k)) || !!(l.within && frame.moves), () => put(it, i, l.value(at))); });
    const from = p.drag && !('action' in (p.drag as object)) && (p.drag as Props).value === undefined;
    follow(['name', 'meta', 'drag', 'inert', ...(from ? dragFrom(name) : [])].some((k) => moves.has(k)) || !!(from && frame.moves), () => tell(it, at));
    return { it, stop() { stops.forEach((s) => s()); drop(it); } };
  }

  /** A shape handed over finished, again each time it changes: it is compared with the last, leaf by leaf. */
  function finished(key: string, raw: () => SceneItem, frame: Frame): Slot {
    const slot: Slot = { stop() { stop(); if (slot.it) drop(slot.it); slot.it = undefined; } };
    const stop = watch(`item "${key}"`, () => {
      const given = raw() as unknown as Props & { kind: string }, name = given.kind, own = keyed(given.key ?? key, name);
      const p: Props = {};
      for (const k in given) p[camel(k)] = given[k];
      const kind = checked(name, own, p, actions), at: Now = { get: (k) => p[k], within: frame.group, tokens: theme };
      let it = slot.it;
      if (it && (it.kind.type !== kind.type || it.about.key !== own)) { drop(it); it = undefined; }
      it ??= slot.it = make(own, kind, name);
      it.about.kind = name;
      saying(`${name} "${own}"`, () => {
        kind.leaves.forEach((l, i) => put(it, i, l && (l.always || l.of.some((k) => p[k] !== undefined) || (l.within && frame.group)) ? l.value(at) : undefined));
        tell(it, at);
      });
    });
    return slot;
  }

  function place(entry: Entry, frame: Frame): Slot {
    if (!entry) return { kids: [], stop() {} };
    if (isFn(entry)) throw new Error('a function stands where an item should: use ui.when(() => condition, () => item) for an item that comes and goes, ui.each for a list');
    if (Array.isArray(entry)) {
      const kids: Slot[] = [], stop = () => kids.forEach((k) => k.stop());
      try { for (const e of entry) kids.push(place(e, frame)); } catch (e) { stop(); throw e; }
      return { kids, stop };
    }
    if (entry instanceof Whole) return finished(keyed(entry.key, 'item'), entry.item, frame);
    if (entry instanceof Each) return list(entry, frame);
    const { kind, key = frame.key } = entry;
    if (typeof kind !== 'string') throw new Error(`${JSON.stringify(entry)?.slice(0, 80)} is not an item: make one with ui.rect, ui.text, …`);
    if (kind === 'group') {
      if (isFn(entry.children)) throw new Error(`group "${key}": children is a list; put a ui.each in it`);
      const live = [entry.x, entry.y, entry.opacity].some(isLive);
      const at = () => {
        const [x, y, opacity] = [entry.x ?? 0, entry.y ?? 0, entry.opacity ?? 1].map((v) => now(v) as number), up = frame.group?.();
        return up ? { x: up.x + x, y: up.y + y, opacity: up.opacity * opacity } : { x, y, opacity };
      };
      const moves = live || !!frame.moves;
      return place((entry.children ?? []) as Entry, { group: moves ? derive(at) : at, moves });
    }
    return shape(kind, keyed(key, kind), entry, frame);
  }

  function list(e: Each, frame: Frame): Slot {
    const on = new Map<string, { x: (v: unknown) => void; i: (v: number) => void; slot: Slot }>();
    const slot: Slot = { kids: [], stop() { stop(); for (const h of on.values()) h.slot.stop(); } };
    const stop = watch('ui.each', () => {
      const xs = e.list();
      if (!Array.isArray(xs)) throw new Error('the list is not an array');
      const now = xs.map((x, i) => String(e.key(x, i)));
      if (new Set(now).size < now.length) throw new Error(`two entries have the key "${now.find((k, i) => now.indexOf(k) < i)}"`);
      const next = new Set(now), kids: Slot[] = [];
      // What went goes first: another list may take over its keys.
      for (const [k, h] of on) if (!next.has(k)) { h.slot.stop(); on.delete(k); moved = true; }
      now.forEach((k, i) => {
        let h = on.get(k);
        if (h) { h.x(xs[i]); h.i(i); } else {
          const x = signal<unknown>(xs[i]), at = signal<number>(i);
          h = { x: x as (v: unknown) => void, i: at as (v: number) => void, slot: during('setup', () => place(e.make(shown(x, 'the entry', {}), k, shown<number, object>(() => at(), 'the index', {})), { ...frame, key: e.named ? k : undefined })) };
          on.set(k, h);
          moved = true;
        }
        if (slot.kids![i] !== h.slot) moved = true;
        kids.push(h.slot);
      });
      slot.kids = kids;
    });
    return slot;
  }

  placing = true;
  const root = place(def.scene ?? [], {});
  const outs = Object.fromEntries(Object.entries(def.outputs ?? {}).map(([k, f]) => [k, derive(() => now(f))]));
  const stops = !wanted ? [] : Object.entries(outs).map(([k, f]) => watch(`output "${k}"`, () => {
    const v = data(f());
    if (same(outputs[k], v)) return;
    // One that is nothing now is no output.
    if (v === undefined) delete outputs[k]; else outputs[k] = v;
    outDirty.add(k);
  }));
  const size: { value?: unknown } = {};
  if (def.size) stops.push(watch('size', () => { size.value = data(now(def.size)); }));
  // Whether it wants time follows its signals too (`running`).
  if (ticks.some((t) => t.on)) stops.push(watch('ui.tick while', () => { for (const t of ticks) try { t.on?.(); } catch { /* it wants none */ } }));

  /** What is wrong when two items go by one name. */
  function clash(all: Drawn[]): string | undefined {
    const by = new Map<string, Drawn>();
    for (const it of all) {
      const other = by.get(it.id);
      if (other) return other.about.key === it.about.key ? `two items share the key "${it.about.key}": a key is unique in the whole scene. In a ui.each, make each item's from the key it hands you: key + '-label'` : `the keys "${other.about.key}" and "${it.about.key}" name one item (${it.id}); use letters, digits, _ and - in keys`;
      by.set(it.id, it);
    }
  }
  const items = (s: Slot, out: Drawn[] = []): Drawn[] => { if (s.it) out.push(s.it); s.kids?.forEach((k) => items(k, out)); return out; };
  return {
    outputs, actions, size, inputs: names,
    /** Every shape by its id, as words and numbers: what a check or a test reads. */
    get records() {
      return new Map(items(root).map((it) => [it.id, { ...it.about, ...Object.fromEntries(LEAVES[it.kind.type].map((l, i) => [l, it.values[i]]).filter(([, v]) => v !== undefined)) } as About & Record<string, unknown>]));
    },
    /** Its outputs by name, each to be worked out. */
    outs,
    /** The document's inputs, some or all. */
    set(change: Record<string, unknown>) {
      // What the last action wrote was taken.
      before = null;
      const { _ui: own, ...rest } = change as Record<string, unknown> & { _ui?: typeof _ui };
      if (own) { _ui = { ..._ui, ...own }; write(); if (own.tokens) tokens(tokensOf(own.tokens)); if (own.size && !same(sizeOf(own.size), peek(box))) box(sizeOf(own.size)); }
      for (const [k, v] of Object.entries(rest)) {
        if (!(k in cells)) throw new Error(`no input is named "${k}"`);
        authored[k] = v;
        if (!(k in preview)) show(k, v);
      }
    },
    /** Run an action: what it would have the document write. Until that is told, its inputs are as they were; only a stroke's move shows what it sets, here alone. */
    act(name: string, args: Args = {}): Record<string, unknown> | undefined {
      const f = Object.hasOwn(actions, name) ? actions[name] : undefined;
      if (!f) throw new Error(`the model has no action "${name}" (actions: ${Object.keys(actions).join(', ') || 'none'})`);
      // An action sees the inputs as they were before its own preview.
      unveil();
      const was = snap();
      let set: Record<string, unknown> | undefined;
      try {
        turn++;
        set = data(owned(me, () => during('act', () => f(args) ?? undefined))?.set) as Record<string, unknown> | undefined;
        for (const [k, v] of Object.entries(set ?? {})) {
          if (!(k in cells)) throw new Error(`the action "${name}" sets "${k}", which is no input (inputs: ${names.join(', ')})`);
          written(v, k);
        }
      } catch (e) { back(was); throw e; }
      if (!set || args.phase === 'cancel') return;
      if (args.phase !== 'move') { before = was; return set; }
      preview = set;
      for (const k in set) show(k, set[k]);
    },
    /** What the last action had written was refused: it did not happen. Nor does a stroke go on whose end was. */
    undo(written = true) { unveil(); if (written && before) back(before); },
    /** Whether the model wants time, and give it some. */
    running: () => owned(me, () => ticks.some((t) => !t.on || !!during('act', t.on))),
    tick(dt: number) {
      const was = snap();
      turn++;
      try { owned(me, () => during('act', () => { for (const t of ticks) if (!t.on || t.on()) t.f(Math.min(dt, 0.1)); })); } catch (e) { back(was); throw e; }
    },
    /** Work out what follows. While anything fails nothing is given, and the next success brings all of it. */
    flush(): { errors: string[] } | (Change & { errors: null }) {
      settle();
      if (failing.size) return { errors: [...failing.values()] };
      const all = moved ? items(root) : null;
      const two = all && clash(all);
      if (two) return { errors: [two] };
      let order: Moved | null = null;
      if (all) {
        const now = all.map((it) => it.n), least = Math.min(stood.length, now.length);
        let at = 0, end = 0;
        while (at < least && stood[at] === now[at]) at++;
        while (end < least - at && stood[stood.length - 1 - end] === now[now.length - 1 - end]) end++;
        if (at + end < Math.max(stood.length, now.length)) order = { at, gone: stood.length - at - end, came: now.slice(at, now.length - end) };
        stood = now;
      }
      const out: Change = { made, gone, said: said.filter((it) => it.mask > 0).map((it) => ({ it, mask: it.mask })), order, outputs: Object.fromEntries([...outDirty].map((k) => [k, outputs[k]])) };
      for (const it of made) it.sent = true;
      for (const { it } of out.said) it.mask = 0;
      made = []; gone = []; said = []; outDirty = new Set(); moved = false;
      return { errors: null, ...out };
    },
    order: () => items(root).map((it) => it.id),
    /** What another set up from the same text goes on from. */
    states: () => held.map((s) => ({ value: peek(s.get) })),
    now: () => ({ ...authored, ...preview, _ui }),
    stop() { root.stop(); stops.forEach((s) => s()); held.forEach((s) => s.stop?.()); },
  };
}
export type Wired = ReturnType<typeof wire>;

const sizeOf = (s: number[] = []) => ({ width: s[0] > 0 ? s[0] : 0, height: s[1] > 0 ? s[1] : 0 });
/** Read a cell from outside, following nothing. */
function peek<T>(read: () => T): T { return during('act', read); }

/** A model's setup from its source: `defineModel((inputs, ui) => ({ … }))`. */
export function compile(text: string, who = 0): Setup {
  let made: unknown;
  // What stands beside `defineModel` runs here, and is the model's too.
  owned(who, () => link(text, { defineModel: (m: unknown) => (made = m) }));
  if (!isFn(made)) throw new Error('a model is defineModel((inputs, ui) => { …; return { outputs, actions, scene } })');
  return made as unknown as Setup;
}
