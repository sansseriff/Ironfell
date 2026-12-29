/**
 * What stayed still and should not have (plans/specs/one-graph.md §3.2). A
 * model is moved every way it can be, and after each move compared with one
 * set up afresh from the same inputs and state. A picture that froze, an array
 * changed in place, a value kept outside the signals: all show up here.
 */
import { same, wire, type Setup, type Wired } from './live';

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v) && !ArrayBuffer.isView(v);
/** Every number in it changed: whole ones stay whole. */
const numbers = (v: unknown, f: (x: number) => number): unknown =>
  typeof v === 'number' ? f(v) : Array.isArray(v) || ArrayBuffer.isView(v) ? Array.from(v as ArrayLike<unknown>, (x) => numbers(x, f)) : isRecord(v) ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, numbers(x, f)])) : v;
/** A list shorter, turned round, empty, and with each field's values handed on by one, so that words change too. */
function lists(v: unknown[]): unknown[][] {
  const fields = v.length > 1 && v.every(isRecord) ? Object.keys(v[0]).slice(0, 6) : [];
  return [v.slice(0, -1), v.slice(1), [...v].reverse(), [], ...fields.map((k) => v.map((x, i) => ({ ...(x as object), [k]: (v[(i + 1) % v.length] as Record<string, unknown>)[k] })))];
}

/** Other values an input could have. Any will do, even a silly one: only the picture that moved and
 *  the one made afresh are compared, and a value both refuse is passed over. */
export function others(v: unknown): unknown[] {
  if (typeof v === 'boolean') return [!v];
  if (typeof v === 'string') return [v + ' 2'];
  if (typeof v === 'number' && Number.isFinite(v)) return Number.isInteger(v) ? [v + 1, v - 1] : [v * 1.1, v * 0.9];
  const out = [numbers(v, (x) => (Number.isInteger(x) ? x : x * 1.01)), numbers(v, (x) => (Number.isInteger(x) ? x + 1 : x * 1.3)), numbers(v, () => 0)];
  if (Array.isArray(v)) out.push(...lists(v));
  // A record such as another model's outputs: the lists in it, one at a time.
  else if (isRecord(v)) for (const [k, x] of Object.entries(v)) if (Array.isArray(x)) out.push(...lists(x).slice(0, 4).map((y) => ({ ...v, [k]: y })));
  return out.filter((w, i) => !same(v, w) && !out.slice(0, i).some((u) => same(u, w))).slice(0, 14);
}

/** A leaf of Iron's as a program names it: what is not here has the last part of its own name. */
const NAMES: Record<string, string> = { 'size.w': 'width', 'size.h': 'height', 'corners.tl': 'borderRadius', 'corners.tr': 'borderRadius', 'corners.br': 'borderRadius', 'corners.bl': 'borderRadius', 'fill.color': 'fill', 'stroke.color': 'stroke', 'stroke.width': 'strokeWidth', 'stroke.dash': 'strokeDasharray', 'path.d': 'outline', 'text.anchor': 'textAnchor', 'text.baseline': 'dominantBaseline', 'font.size': 'fontSize', 'font.weight': 'fontWeight', 'mesh.look': 'glass or unlit', 'mesh.cast_shadow': 'castShadow', 'mesh.asset': 'shape' };
const named = (leaf: string) => NAMES[leaf] ?? (leaf.startsWith('transform3d.') ? { r: 'rot', s: 'scale' }[leaf.length > 13 ? leaf[12] : ''] ?? 'pos' : leaf.split('.').at(-1)!);
const brief = (v: unknown) => { const s = JSON.stringify(v, (_, x) => (ArrayBuffer.isView(x) ? Array.from(x as unknown as ArrayLike<number>) : typeof x === 'number' && Number.isFinite(x) ? +x.toPrecision(5) : x)) ?? 'nothing'; return s.length > 60 ? s.slice(0, 57) + '…' : s; };

type Picture = { items: Map<string, Record<string, unknown>>; order: string[]; outputs: Record<string, unknown>; size: unknown };
const picture = (m: Wired): Picture => ({ items: new Map([...m.records].map(([k, r]) => [k, { ...r }])), order: m.order(), outputs: { ...m.outputs }, size: m.size.value });

/** The differences, in words: `was` is the picture before the move. */
function differ(live: Picture, right: Picture, was: Picture): string[] {
  const out: string[] = [];
  const say = (what: string, a: unknown, b: unknown, before: unknown) => out.push(`${what} ${same(a, before) ? 'stayed at' : 'is'} ${brief(a)}, and should be ${brief(b)}`);
  for (const [id, r] of right.items) {
    const l = live.items.get(id), name = `${r.kind ?? 'item'} "${r.key}"`;
    if (!l) { out.push(`${name} is missing`); continue; }
    const told = new Set<string>();
    for (const f of new Set([...Object.keys(r), ...Object.keys(l)])) if (!same(l[f], r[f])) {
      const prop = named(f);
      if (!told.has(prop)) { told.add(prop); say(`${name}: ${prop}`, l[f], r[f], was.items.get(id)?.[f]); }
    }
  }
  for (const [id, l] of live.items) if (!right.items.has(id)) out.push(`${l.kind ?? 'item'} "${l.key}" should have gone`);
  if (!out.length && !same(live.order, right.order)) out.push('the items are in another order than they should be');
  for (const k in right.outputs) if (!same(live.outputs[k], right.outputs[k])) say(`output "${k}"`, live.outputs[k], right.outputs[k], was.outputs[k]);
  if (!same(live.size, right.size)) say('size', live.size, right.size, was.size);
  return out;
}

const said = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Everything wrong with a model, in words. None: it follows its inputs, its clock and its actions. */
export function check(setup: Setup, inputs: Record<string, unknown>): string[] {
  const problems = new Map<string, string>();
  const live = wire(setup, inputs);
  const first = live.flush();
  if (first.errors) return first.errors;
  let was = picture(live), unsure = false;
  // What is made up here and no fault of the program's: a value of an input that it does not take, such as a name that is none of its few (it
  // fails with it from the start, and not without it), and what an action does with arguments, such as how far a stroke goes.
  let tried = inputs, guessed = false;
  const bad = (given: Record<string, unknown>) => { try { const m = wire(setup, given); let e = m.flush().errors; if (!e && m.running()) { m.tick(1 / 60); e = m.flush().errors; } m.stop(); return !!e; } catch { return true; } };
  const refused = () => tried !== inputs && bad(tried) && !bad(inputs);
  const compare = (after: string) => {
    const got = live.flush(), fresh = (): { errors: string[] | null; picture: Picture; stop(): void } => {
      try { const m = wire(setup, live.now(), { states: structuredClone(live.states()) }); const f = m.flush(); return { errors: f.errors, picture: picture(m), stop: m.stop }; }
      catch (e) { return { errors: [said(e)], picture: was, stop() {} }; }
    };
    const right = fresh();
    // What it did itself, by an action or its clock, breaks its picture afresh too.
    if (got.errors && right.errors && (guessed || refused())) return right.stop();
    if (got.errors || right.errors) problems.set((got.errors ?? right.errors)![0], `after ${after}: ${(got.errors ?? right.errors)![0]}${got.errors ? '' : ' (set up afresh, though not while it runs)'}`);
    else {
      const mine = picture(live), wrong = differ(mine, right.picture, was);
      if (wrong.length) {
        const twin = fresh();
        if (differ(right.picture, twin.picture, was).length) unsure = true;
        else for (const w of wrong) { const k = w.split(/ (stayed at|is|should) /)[0]; if (!problems.has(k)) problems.set(k, `after ${after}, ${w}`); }
        twin.stop();
      }
      was = mine;
    }
    right.stop();
  };
  const tick = () => { try { live.tick(1 / 60); } catch (e) { if (!refused()) problems.set('ui.tick', `a ui.tick failed: ${said(e)}`); return; } compare('a ui.tick'); };
  const runs = () => { try { return live.running(); } catch (e) { if (!refused()) problems.set('while', `the \`while\` of a ui.tick failed: ${said(e)}`); return false; } };
  const move = (k: string, v: unknown) => { tried = { ...tried, [k]: v }; live.set({ [k]: v }); compare(`${k} went to ${brief(v)}`); };

  compare('nothing');
  for (const k of live.inputs) {
    for (const v of others(inputs[k])) move(k, v);
    move(k, inputs[k]);
  }
  const own = inputs._ui as { size?: number[] } | undefined;
  for (const size of [[260, 180], [700, 420], own?.size ?? [0, 0]]) { tried = { ...tried, _ui: { ...own, size } }; live.set({ _ui: { ...own, size } }); compare(`the box became ${size.join(' × ')}`); }
  if (runs()) for (let i = 0; i < 3; i++) tick();
  // What the person can drag, and every action.
  const attempt = (name: string, args: Parameters<Wired['act']>[1], what: string): boolean => {
    guessed ||= (live.actions[name] as (...a: unknown[]) => unknown).length > 0;
    try { const set = live.act(name, args); if (set) live.set(set); } catch (e) { if (refused()) return true; problems.set(name, `the action "${name}" failed, ${what}: ${said(e)}`); return false; }
    compare(what);
    return true;
  };
  type Drag = { action?: string; input?: string; key?: string; fx?: string; fy?: string; vx?: number; vy?: number };
  const strokes = () => [...live.records.values()].filter((r) => (r.drag as Drag | undefined)?.action);
  /** A stroke through `path`, offsets from where it starts. */
  const stroke = (r: ReturnType<typeof strokes>[number], path: number[][], last: 'end' | 'cancel') => {
    const from = ['x', 'y'].map((k) => ((r[`transform2d.${k}`] as number) ?? 0) + 4), at = ([x, y]: number[]) => [from[0] + x, from[1] + y];
    for (const [i, d] of [...path, path.at(-1)!].entries()) {
      const phase = i < path.length ? 'move' : last;
      if (!attempt((r.drag as Drag).action!, { key: r.key, phase, start: from, current: at(d), delta: d, points: phase === 'move' ? [at(d)] : path.map(at), shift: false, alt: false, meta: false }, `dragging "${r.key}" (${phase})`)) return;
    }
  };
  for (const r of [...live.records.values()]) {
    const d = r.drag as Drag | undefined;
    if (d?.action) {
      stroke(r, [[7, 5], [16, 9]], 'cancel');
      stroke(r, [[-9, -6]], 'end');
      live.set((tried = inputs));
    } else if (d?.input) {
      const now = (live.now() as Record<string, unknown>)[d.input] as Record<string, Record<string, unknown>> | number;
      const put = { ...(d.fx ? { [d.fx]: (d.vx ?? 0) + 3 } : {}), ...(d.fy ? { [d.fy]: (d.vy ?? 0) + 3 } : {}) };
      move(d.input, d.key ? { ...(now as object), [d.key]: { ...(now as Record<string, object>)?.[d.key], ...put } } : ((d.fx ? d.vx : d.vy) ?? 0) + 3);
      move(d.input, inputs[d.input]);
    }
  }
  const pressed = Object.keys(live.actions).filter((k) => !strokes().some((r) => (r.drag as Drag).action === k));
  for (const k of pressed) attempt(k, {}, `the action "${k}"`);
  // And all of it mixed: some faults need two things at once.
  let seed = 7;
  const random = () => (seed = (seed * 48271) % 2147483647) / 2147483647, pick = <T,>(a: T[]) => a[Math.floor(random() * a.length)], far = () => [random() * 300 - 150, random() * 200 - 100];
  for (let i = 0; i < 60 && !problems.size && !unsure; i++) {
    const roll = random(), on = strokes();
    if (roll < 0.2 && on.length) stroke(pick(on), [far(), far()], random() < 0.3 ? 'cancel' : 'end');
    else if (roll < 0.3 && pressed.length) { const k = pick(pressed); attempt(k, {}, `the action "${k}"`); }
    else if (roll < 0.45 && runs()) tick();
    else if (live.inputs.length) { const k = pick(live.inputs), v = inputs[k]; move(k, pick([v, ...others(v), ...(typeof v === 'number' ? [0, v * (0.5 + random())] : [])])); }
  }
  live.stop();
  if (unsure) return ['this model cannot be checked: two set up from the same inputs differ. Random numbers need a seed kept in ui.state'];
  const out = [...problems.values()];
  if (out.some((p) => / (stayed at|should) /.test(p))) out.push('What stayed still uses something that is no signal, or that was changed in place: a value taken out during setup, a plain variable, an array pushed to. Read signals inside the function, keep what changes in ui.state, and change arrays with ui.buffer(…).edit');
  return out;
}
