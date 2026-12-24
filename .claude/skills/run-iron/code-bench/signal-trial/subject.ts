/**
 * One code model in either style behind one face, and the hidden session that scores it: the model and
 * the task's reference go through the same random inputs, drags, presses and clock ticks, and what the
 * task's contract names must look the same after each. An agent never sees any of this.
 */
import { check } from '../../../../../src-ui/model/live-check';
import { compile, same, wire } from '../../../../../src-ui/model/live';
import { normaliseScene, tokensOf, ui } from '../../../../../src-ui/model/scene';
import { StrokeInputs } from '../../../../../src-ui/runtime/stroke_inputs';

export type Style = 'run' | 'live';
export type Inputs = Record<string, any>;
export type Rec = Record<string, any>;
type Args = { phase?: 'move' | 'end' | 'cancel'; [k: string]: any };
export type Random = () => number;
export const random = (seed: number): Random => () => (seed = (seed * 48271) % 2147483647) / 2147483647;
export const DT = 0.04;

export type Task = {
  id: string;
  title: string;
  /** What the agent is asked for, the same in both styles. */
  brief: string;
  inputs: Inputs;
  /** Another value for an input, for the hidden session. */
  vary: Record<string, (r: Random, now: Inputs) => unknown>;
  /** The model has a clock, which stands still while an input `running` is false. */
  clock?: boolean;
  /** Buttons: actions called with no arguments. */
  press?: string[];
  /** Items to drag or tap, by key: a tap is a press with no movement. */
  drag?: RegExp;
  tap?: RegExp;
  /** The brief does not say what a cancelled stroke leaves, so none is cancelled. */
  noCancel?: boolean;
  /** The box the layout gives varies too. */
  sized?: boolean;
  /** What must match the reference, by key: see `view`. Every key it names must be there, and no other that fits. */
  contract: [RegExp, string][];
  /** Reference sources; `lib` is put before both. */
  lib?: string;
  run: string;
  live: string;
};

const TOKENS = ['ink', 'ink-2', 'muted', 'grid', 'axis', 'surface', 'bg', 'line', 'accent', 'accent-soft', 'warn', 'good', ...Array.from({ length: 8 }, (_, i) => `series-${i + 1}`)];
export const tokenNames = TOKENS.map((t) => '@' + t).join(' ');
const theme = TOKENS.map((k, i) => [k, [((i * 37) % 256) / 255, ((i * 91 + 20) % 256) / 255, ((i * 53 + 90) % 256) / 255, 1]]);
export const iron = (size = [0, 0]) => ({ tokens: theme, size });

export interface Subject {
  set(change: Inputs): void;
  act(name: string, args: Args): Inputs | undefined;
  tick(): void;
  /** Items by key and outputs, now. Throws what the model threw. */
  look(): { items: Map<string, Rec>; outputs: Inputs };
}

function liveSubject(source: string, inputs: Inputs): Subject {
  const m = wire(compile(source), { ...inputs, _ui: iron() });
  return {
    set: m.set, act: m.act as Subject['act'], tick: () => m.tick(DT),
    look() {
      const f = m.flush();
      if (f.errors) throw new Error(f.errors[0]);
      return { items: new Map([...m.records.values()].map((r) => [r.key, r])), outputs: m.outputs };
    },
  };
}

/** As the worker runs it (`code_model_worker.ts`): the clock is the input `t`, in seconds. */
export function runSubject(source: string, start: Inputs, clock = false): Subject {
  let model: any, inputs: Inputs = { ...start, ...(clock ? { t: 0 } : {}) }, size = { width: 0, height: 0 };
  const bare = new Function('defineModel', `"use strict"; ${source.replace(/^\s*export\s+(default\s+)?/gm, '')}\n; return typeof run === 'function' ? run : undefined;`)((m: unknown) => (model = m));
  if (typeof model === 'function') model = { run: model };
  model ??= { run: bare };
  if (typeof model.run !== 'function') throw new Error('a code model defines run(inputs, ui)');
  const fresh = () => structuredClone(typeof model.state === 'function' ? model.state() : (model.state ?? {})), resets = () => JSON.stringify((model.resetOn ?? []).map((k: string) => inputs[k]));
  let state = fresh(), reset = resets();
  const strokes = new StrokeInputs(), job = { node: '', source: '' };
  const current = () => { if (reset !== resets()) { reset = resets(); state = fresh(); } return state; };
  return {
    set({ _ui, ...change }) { inputs = { ...inputs, ...change }; if (_ui) size = { width: _ui.size[0], height: _ui.size[1] }; },
    act(name, args) {
      const f = Object.hasOwn(model.actions ?? {}, name) && model.actions[name];
      if (!f) throw new Error(`the model has no action "${name}" (actions: ${Object.keys(model.actions ?? {}).join(', ') || 'none'})`);
      const set = strokes.apply(job, { args, preview: args.phase === 'move' || args.phase === 'cancel' }, f(args, inputs, current())?.set) as Inputs | undefined;
      if (set) inputs = { ...inputs, ...set };
      return set;
    },
    tick() { inputs = { ...inputs, t: inputs.t + DT }; },
    look() {
      const r = model.run({ ...inputs, ...strokes.current(job) }, Object.assign(Object.create(ui), { size }), current()) ?? {};
      const n = normaliseScene(r.scene, Object.keys(inputs), model.actions ?? {}, tokensOf(theme));
      let at = 0;
      for (const x of n.scene as Rec[]) if (x.pointCount) x.pointXY = n.pointXY!.slice(at, (at += 2 * x.pointCount));
      return { items: new Map(([...n.scene, ...n.lines, ...n.rasters] as Rec[]).map((x) => [x.key, x])), outputs: JSON.parse(JSON.stringify(r.data ?? {}, (_, v) => (ArrayBuffer.isView(v) ? Array.from(v as any) : v))) };
    },
  };
}
export const subject = (style: Style, source: string, task: Task) => (style === 'live' ? liveSubject(source, task.inputs) : runSubject(source, task.inputs, task.clock));

const numbers = (d: unknown) => (typeof d === 'string' ? (d.match(/-?\d*\.?\d+(?:e-?\d+)?/gi) ?? []).map(Number) : Array.from((d ?? []) as number[]));
/** What a contract compares: `box` without the stroke's width, a line's `ends` in either direction, `text`, colours, … */
function view(r: Rec, field: string): unknown {
  switch (field) {
    case 'box': {
      if (r.kind === 'points') return [0, 1].flatMap((a) => [Math.min, Math.max].map((f) => f(...numbers(r.pointXY).filter((_, i) => i % 2 === a)) + (a ? r.y : r.x)));
      if (r.cols) return [r.x, r.y, r.x + r.w, r.y + r.h];
      // `bounds` (scene.ts) counts the stroke, but not for a circle or an ellipse.
      const pad = r.kind === 'circle' || r.kind === 'ellipse' || String(r.stroke).endsWith('00') ? 0 : r.sw / 2, [a, b, c, d] = r.bb;
      return [a + pad, b + pad, c - pad, d - pad];
    }
    case 'centre': { const [a, b, c, d] = view(r, 'box') as number[]; return [(a + c) / 2, (b + d) / 2]; }
    case 'ends': { const d = numbers(r.d), a = [r.x + d[0], r.y + d[1]], b = [r.x + d.at(-2)!, r.y + d.at(-1)!]; return a[0] - b[0] || a[1] - b[1] ? [a, b].sort((p, q) => (Math.abs(p[0] - q[0]) > 0.5 ? p[0] - q[0] : p[1] - q[1])).flat() : [...a, ...b]; }
    case 'text': return String(r.text).replaceAll('−', '-').replace(/-(?=0(\.0+)?(\D|$))/, '').replace(/\s+/g, ' ').trim();
    case 'fill': return r.kind === 'text' ? r.tcolor : r.fill;
    case 'stroke': return r.stroke;
    case 'opacity': return r.op;
    case 'y': return r.y;
    case 'values': return numbers(r.values);
    case 'count': return r.pointCount ?? numbers(r.pointXY).length / 2;
    case 'pos': return [r.x3, r.y3, r.z3];
    case 'rot': return [r.rx3, r.ry3, r.rz3];
    case 'scale': return [r.sx3, r.sy3, r.sz3];
    case 'mesh': { const p = numbers(r.geometry?.positions); return [0, 1, 2].flatMap((a) => { const q = p.filter((_, i) => i % 3 === a); return [Math.min(...q), Math.max(...q)]; }); }
  }
  throw new Error(`no such field: ${field}`);
}
/** Near enough: `eps` in the field's own units. */
function near(a: unknown, b: unknown, eps: number): boolean {
  if (typeof a === 'number' && typeof b === 'number') return Math.abs(a - b) <= eps || Object.is(a, b);
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => near(x, b[i], eps));
  if (a && b && typeof a === 'object' && typeof b === 'object') { const k = Object.keys(b); return Object.keys(a).length === k.length && k.every((x) => near((a as Inputs)[x], (b as Inputs)[x], eps)); }
  return same(a ?? null, b ?? null);
}
const EPS: Record<string, number> = { box: 0.6, centre: 0.6, ends: 0.6, values: 1e-4, pos: 1e-3, rot: 1e-3, scale: 1e-3, mesh: 1e-2, opacity: 0.011 };
const brief = (v: unknown) => (JSON.stringify(v, (_, x) => (typeof x === 'number' ? +x.toPrecision(6) : x)) ?? 'nothing').slice(0, 80);

/** The first thing the task asked for that is not so. */
function differs(task: Task, mine: ReturnType<Subject['look']>, right: ReturnType<Subject['look']>): string | undefined {
  for (const [keys, fields] of task.contract) {
    for (const [k, r] of right.items) if (keys.test(k)) {
      const m = mine.items.get(k);
      if (!m) return `"${k}" is missing`;
      for (const f of fields.split(' ').filter(Boolean)) if (!near(view(m, f), view(r, f), EPS[f] ?? 0)) return `"${k}": ${f} is ${brief(view(m, f))}, should be ${brief(view(r, f))}`;
    }
    for (const k of mine.items.keys()) if (keys.test(k) && !right.items.has(k)) return `"${k}" should not be there`;
  }
  for (const k in right.outputs) if (!near(mine.outputs[k], right.outputs[k], 1e-6 * Math.max(1, Math.abs(+right.outputs[k] || 0)))) return `output ${k} is ${brief(mine.outputs[k])}, should be ${brief(right.outputs[k])}`;
}

export type Score = { ok: boolean; /** Steps passed: 0 is wrong from the start. */ step: number; why?: string; after?: string };

/** The hidden session. */
export function score(task: Task, style: Style, source: string, steps = 80): Score {
  let step = 0, after = 'the start';
  try {
    for (const seed of [3, 11, 29]) {
      const r = random(seed), pick = <T,>(a: T[]) => a[Math.floor(r() * a.length)];
      const mine = subject(style, source, task), right = subject('run', (task.lib ?? '') + task.run, task);
      let now = { ...task.inputs }, seen = right.look();
      const compare = () => { const got = mine.look(); seen = right.look(); const why = differs(task, got, seen); if (why) throw new Error(why); };
      const both = (what: string, f: (s: Subject) => void) => { after = what; f(right); f(mine); compare(); };
      const tick = () => { if (task.clock && now.running !== false) both('a tick', (s) => s.tick()); };
      /** The item's own drag, as Iron would run it. */
      const act = (key: string, args: Args) => {
        after = `${args.phase} on "${key}"`;
        const [a, b] = [right, mine].map((s, i) => {
          const d = s.look().items.get(key)?.drag;
          if (!d) throw new Error(`"${key}" has no drag`);
          if (d.action) return s.act(d.action, args);
          if (args.phase === 'cancel' || args.phase === 'move') return;
          const field = (f: string, v: number, by: number, lo: any, hi: any) => (f ? { [f]: Math.min(hi ?? Infinity, Math.max(lo ?? -Infinity, v + by * d.scale)) } : {});
          const put = { ...field(d.fx, d.vx, args.delta[0], d.minx, d.maxx), ...field(d.fy, d.vy, args.delta[1], d.miny, d.maxy) };
          const set = { [d.input]: d.key ? { ...now[d.input], [d.key]: { ...now[d.input]?.[d.key], ...put } } : Object.values(put)[0] };
          return set;
        });
        // A drag that names no value starts from the drawn position, which is rounded.
        if (!near(b, a, 0.01)) throw new Error(`it set ${brief(b)}, should be ${brief(a)}`);
        // A native drag's value goes to both as the reference has it, so that rounding does not add up.
        if (a && !seen.items.get(key)?.drag?.action) for (const s of [right, mine]) s.set(structuredClone(a));
        now = { ...now, ...a };
        compare();
      };
      compare();
      for (let i = 0; i < steps; i++, step++) {
        const roll = r(), of = (keys?: RegExp) => (keys ? [...seen.items.keys()].filter((k) => keys.test(k)) : []), drags = of(task.drag), taps = of(task.tap);
        if (roll < 0.25 && drags.length) {
          const key = pick(drags), [l, t, rr, b] = view(seen.items.get(key)!, 'box') as number[], start = [l + (rr - l) * r(), t + (b - t) * r()], points: number[][] = [];
          const args = (phase: Args['phase']) => { const c = points.at(-1)!; return { key, phase, start, current: c, delta: [c[0] - start[0], c[1] - start[1]], points: phase === 'move' ? [c] : [...points], shift: false, alt: false }; };
          for (let k = 0; k < 3; k++) { points.push([start[0] + r() * 160 - 80, start[1] + r() * 120 - 60]); act(key, args('move')); if (r() < 0.4) tick(); }
          act(key, args(r() < 0.35 && !task.noCancel ? 'cancel' : 'end'));
        } else if (roll < 0.45 && taps.length) {
          const key = pick(taps), [l, t] = view(seen.items.get(key)!, 'box') as number[], at = [l + 3, t + 3];
          act(key, { key, phase: 'end', start: at, current: at, delta: [0, 0], points: [at], shift: false, alt: false });
        } else if (roll < 0.52 && task.press) {
          const name = pick(task.press);
          both(`pressing ${name}`, (s) => { const set = s.act(name, {}); if (s === right) now = { ...now, ...set }; });
        } else if (roll < 0.8 && task.clock) for (let k = 0; k < 4; k++) tick();
        else if (task.sized && r() < 0.5) { const size = [120 + Math.round(r() * 700), 300]; both(`the box ${size}`, (s) => s.set({ _ui: iron(size) })); }
        else if (Object.keys(task.vary).length) {
          const k = pick(Object.keys(task.vary)), change = { [k]: task.vary[k](r, now) };
          now = { ...now, ...change };
          both(`${k} = ${brief(change[k])}`, (s) => s.set(structuredClone(change)));
        }
      }
    }
    return { ok: true, step };
  } catch (e) {
    return { ok: false, step, after, why: e instanceof Error ? e.message : String(e) };
  }
}

/** What Iron itself would tell the agent after a commit: never anything of the contract. */
export function feedback(task: Task, style: Style, source: string): string[] {
  try {
    if (style === 'live') return check(compile(source), { ...task.inputs, _ui: iron(task.sized ? [400, 300] : undefined) });
    // Today: whether it throws, at first and as each input, the clock and each drag moves.
    const r = random(5);
    const m = subject('run', source, task);
    m.look();
    for (const k in task.vary) for (const v of [...[1, 2, 3].map(() => task.vary[k](r, task.inputs)), task.inputs[k]]) { m.set({ [k]: v }); try { m.look(); } catch (e) { return [`with ${k} = ${brief(v)}: ${String(e)}`]; } }
    if (task.clock) { m.tick(); m.look(); }
    for (const [key, i] of m.look().items) if (i.drag?.action) for (const phase of ['move', 'end'] as const) { m.act(i.drag.action, { key, phase, start: [i.x, i.y], current: [i.x + 9, i.y + 5], delta: [9, 5], points: [[i.x + 9, i.y + 5]] }); m.look(); }
    return [];
  } catch (e) { return [e instanceof Error ? e.message : String(e)]; }
}
