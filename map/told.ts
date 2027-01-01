// From a recording (`recorded.json`, and what `replay.ts` finds in the worker) to what is seen: each thing that happens, at its time.
//   story(name)  { name, rest: { id: value }, clips: [{ name, from, to }], events: [...], end }   seconds from the story's beginning
// Events: { t, d, set: id, to }            what a cell, a field or a signal holds from then on
//         { t, d, run: id }                it is worked out
//         { t, d, along: [from, to] }      a change goes from one to its reader
//         { t, d, sends: [from, to], says: [line, …], bytes? }   a message
// Nothing here says why. Recorded are what is held after each step of the engine, which cells and signals ran and in what order, who reads whom, and the bytes of
// each message. Worked out from that, and not recorded one by one: that a change went along the line from what ran to its reader; that the engine waits from a
// message on until the answer, or until its next tick when that comes first; and all lengths, for nothing here was timed.
import recorded from './recorded.json';
import { replay } from './replay';

type Moment = { at: string; now?: Record<string, any>; ran?: string[]; cells?: { name: string; readers: string[]; formula: boolean }[]; bytes?: string; batch?: any; did?: { id: number; what: string; value?: unknown }[]; node?: string };
export type Event = { t: number; d: number; set?: string; to?: string; run?: string; along?: [string, string]; sends?: [string, string]; says?: string[]; bytes?: number };

/** The signals of the two programs, by the order in which `live.ts` makes them. `replay` checks the edges. */
const SIGNALS: Record<number, string> = { 0: 'A.pitch', 1: 'A.gap', 4: 'A.clicks', 5: 'A.v', 6: 'A.width', 7: 'A.bar', 8: 'A.bar2', 9: 'A.out.v', 10: 'B.u', 13: 'B.w', 14: 'B.label', 15: 'B.out.w' };
export const signals = SIGNALS;

const short = (v: any): string => {
  if (v === null || v === undefined) return '–';
  if (typeof v === 'number') return String(+v.toFixed(2));
  if (v.there) return `${v.there[0]}.${v.there[1]}, run ${v.there[2]}`;
  if (Array.isArray(v)) return `[${v.map(short).join(', ')}]`;
  if (v.data) return Object.entries(v.data).map(([k, x]) => `${k} = ${short(x)}`).join(', ');
  if (typeof v === 'object') return `${Object.entries(v).sort(([a], [b]) => +(a === 'gap') - +(b === 'gap')).map(([k, x]) => `${k} = ${short(x)}`).join(', ')}`;
  return String(v);
};
/** A field of a struct, as it is said in one line. */
const field = (k: string, v: any): string => {
  if (k === 'out') return v ? `run ${v.run}: [${v.turns.join(', ')}]` : 'None';
  if (k === 'due' || k === 'given' || k === 'gesture_preview') return Object.keys(v).length ? Object.entries(v).map(([n, x]) => k === 'due' ? n : k === 'given' ? `${n}: ${x}` : `${n.replace('.let.value', '')}: ${short(x)}`).join(', ') : '{ }';
  if (k === 'acts') return v.length ? v.map((a: any[]) => `${a[0]}.${a[1]}()`).join(', ') : '[ ]';
  if (k === 'work') return v.length ? v.join(', ') : '{ }';
  return short(v);
};
const LEAF = /\.(let|size|query|transform2d|text)\./, isCell = (k: string) => LEAF.test(k);

export function story(name: string) {
  const r = replay((recorded as any)[name]), moments = r.moments as Moment[], first = moments.find((m) => m.at === 'rest')!;
  const readers = Object.fromEntries(first.cells!.map((c) => [c.name, c.readers])), who = Object.fromEntries(Object.keys(r.of).map((id, i) => [id, 'AB'[i]]));
  const reads = (id: number) => r.nodes[id].reads.map((n) => SIGNALS[n]).filter(Boolean);
  const events: Event[] = [], clips: { name: string; from: number; to: number }[] = [], count: Record<string, number> = {};
  let t = 0.6, from = 0;
  const has: Record<string, string> = {}, set = (id: string, to: string, at = t, d = 0.35) => { if (has[id] === to) return; has[id] = to; events.push({ t: at, d, set: id, to }); };
  const clip = (what: string) => { t += 0.35; count[what] = (count[what] ?? 0) + 1; clips.push({ name: `${what}${count[what] > 1 ? ` ${count[what]}` : ''}`, from: +from.toFixed(2), to: +t.toFixed(2) }); from = t; };
  const show = (now: Record<string, any>, but: (k: string) => boolean = () => false) => { for (const [k, v] of Object.entries(now)) if (!but(k)) set(k, isCell(k) ? short(v) : field(k, v)); };
  /** What the person sees changes when a frame is drawn. */
  const seen = { 'seen.pitch': 'pitch.let.value', 'seen.ruler': 'ruler.size.w', 'seen.bar': 'bar.size.w', 'seen.label': 'label.text.content', 'seen.dot': 'dot.transform2d.x' };
  const draw = () => { const new_ = Object.entries(seen).filter(([k, c]) => has[k] !== has[c]); if (!new_.length) return; for (const [, c] of new_) events.push({ t, d: 0.7, along: [c, 'canvas'] }); t += 0.7; events.push({ t, d: 0.5, run: 'canvas' }); for (const [k, c] of new_) set(k, has[c], t); t += 0.4; clip('the frame is drawn'); };
  /** The cells that ran, in order: a change comes along the line, it is worked out, and holds another value or the same. */
  const runs = (m: Moment, sources = Object.keys(m.now!)) => {
    for (const cell of m.ran ?? []) {
      for (const [a, rs] of Object.entries(readers)) if (rs.includes(cell) && (sources.includes(a) || m.ran!.includes(a))) events.push({ t, d: 0.5, along: [a, cell] });
      t += 0.5; events.push({ t, d: 0.5, run: cell });
      if (m.now![cell] !== undefined) set(cell, short(m.now![cell]), t + 0.15);
      t += 0.5;
      const p = cell.match(/^(\w)\.query\.input$/)?.[1];
      if (p && m.now!.due?.[p]) { events.push({ t, d: 0.4, along: [cell, 'due'] }); t += 0.4; set('due', field('due', m.now!.due)); }
    }
  };

  show(first.now!); for (const [k, c] of Object.entries(seen)) has[k] = has[c];
  r.nodes.forEach((n, i) => { const id = SIGNALS[i]; if (id && n.kind !== 'effect') has[id] = ''; });
  // What each signal held when all began: what it was given or worked out first.
  const before = replay((recorded as any)[name].filter((m: Moment) => m.at === 'before')).nodes;
  before.forEach((n: any, i: number) => { const id = SIGNALS[i]; if (id && n.kind !== 'effect') has[id] = i === 4 ? '0' : short(n.value); });
  has['given.A.v'] = has['A.out.v'];
  events.length = 0;
  const rest = { ...has, waits: '' };

  let asked = '';
  for (const m of moments) {
    if (['before', 'rest'].includes(m.at)) continue;
    // The next tick began without an answer.
    if (m.at === 'advance' && has.waits === 'yes') { t += 0.3; set('waits', ''); t += 0.3; clip('the next tick begins'); }
    if (m.at === 'preview') {
      const v = short(m.now!['pitch.let.value']);
      events.push({ t, d: 1.1, sends: ['hand', 'gesture_preview'], says: [`preview(pitch, ${v})`] }); t += 1.1;
      set('gesture_preview', field('gesture_preview', m.now!.gesture_preview)); events.push({ t, d: 0.4, along: ['gesture_preview', 'pitch.let.value'] }); t += 0.4; set('pitch.let.value', v); t += 0.3; clip('the hand moves');
      runs(m); clip('what reads it runs');
    } else if (m.at === 'commit_gesture') {
      events.push({ t, d: 1, sends: ['hand', 'docs'], says: ['commit_gesture("set pitch")'] }); t += 1;
      set('history.past', short(m.now!['history.past'])); set('docs.pitch', short(m.now!['docs.pitch'])); set('gesture_preview', field('gesture_preview', {})); t += 0.4;
      events.push({ t, d: 0.6, along: ['docs', 'pitch.let.value'] }); t += 0.6; clip('it is written down');
      runs(m, ['pitch.let.value']); clip('what reads it runs');
    } else if (m.at === 'call_action') {
      events.push({ t, d: 1, sends: ['press', 'acts'], says: ['call_action(A, "add")'] }); t += 1; show(m.now!); t += 0.2; clip('a button is pressed');
    } else if (m.at === 'hand_out') {
      asked = m.now!.out.turns.join(); const by = ['due', 'work'].find((k) => m.now![k] !== undefined && has[k] !== '{ }') ?? 'acts';
      events.push({ t, d: 0.5, along: [by, 'out'] }); t += 0.5; show(m.now!); t += 0.35;
    } else if (m.at === 'told') {
      const turn = m.batch.turns[0], p = who[turn.node], bytes = m.bytes!.length / 2;
      const fields = Object.entries(turn.fields ?? {}).map(([k, v]: [string, any]) => `${k} = ${v?.output ? `${who[v.node]}.${v.output}, held there` : short(v)}`), acts = turn.actions.map((a: any) => `${a.name}()`);
      events.push({ t, d: 1.5, sends: [`${p}.query.input`, `${p}.in`], says: [`Batch, run ${m.batch.run}`, ...fields.map((f) => `${p}: ${f}`), ...acts.map((a: string) => `${p}: ${a}`)], bytes }); t += 1.5; set('waits', 'yes'); clip(`${p} is told`);
    } else if (m.at === 'worker') {
      const did = m.did!.filter((x) => SIGNALS[x.id]), p = who[m.node!];
      if (!did.length) t += 0.6;
      for (const x of did) {
        const id = SIGNALS[x.id];
        if (x.what === 'written') { events.push({ t, d: 0.4, along: [`${p}.in`, id] }); t += 0.4; if (id === 'B.u') { events.push({ t, d: 0.5, along: ['given.A.v', id] }); t += 0.5; } set(id, id === 'A.clicks' ? short((x.value as any)?.value) : short(x.value)); t += 0.45; continue; }
        for (const a of reads(x.id)) if (did.some((y) => SIGNALS[y.id] === a)) events.push({ t, d: 0.4, along: [a, id] });
        t += 0.4; events.push({ t, d: 0.4, run: id }); if (r.nodes[x.id].kind !== 'effect') set(id, short(x.value), t + 0.1); t += 0.4;
      }
      // What it draws may have run and yet not be in this answer: that is seen from what the engine then took.
      const took = moments.slice(moments.indexOf(m)).find((x) => x.at === 'take_in')!.now!, sent: Record<string, string> = { 'A.bar': 'bar.size.w', 'A.bar2': 'bar.size.w', 'B.label': 'label.text.content', 'A.out.v': 'A.query.value', 'B.out.w': 'B.query.value' };
      const out = did.map((x) => SIGNALS[x.id]).filter((id) => sent[id] in took); if (out.length) { for (const id of out) events.push({ t, d: 0.5, along: [id, `${p}.told`] }); t += 0.5; }
      if (did.some((x) => SIGNALS[x.id] === 'A.out.v')) { events.push({ t, d: 0.4, along: ['A.out.v', 'given.A.v'] }); t += 0.4; set('given.A.v', has['A.out.v']); }
      clip(`${p} works`);
    } else if (m.at === 'answer') {
      // What is in it is what the engine took from it (the next moment), and its size is its own.
      const next = moments[moments.indexOf(m) + 1].now!, p = asked;
      const says = [...(next['bar.size.w'] !== undefined && p === 'A' ? [`bar.width = ${short(next['bar.size.w'])}`] : []), ...(next['label.text.content'] !== undefined && p === 'B' ? [`label.content = ${next['label.text.content']}`] : []),
        ...(next[`${p}.query.value`] ? Object.entries(next[`${p}.query.value`].data).map(([k, v]: [string, any]) => v.there ? `${k}: a new one, held here` : `${k} = ${short(v)}`) : []), ...(next['pitch.let.value'] !== undefined ? [`set pitch = ${short(next['pitch.let.value'])}`] : [])];
      events.push({ t, d: 1.5, sends: [`${p}.told`, `${p}.query.value`], says: says.length ? says : ['nothing is new'], bytes: m.bytes!.length / 2 }); t += 1.5; set('waits', '');
    } else if (m.at === 'take_in') {
      const p = asked, ran = m.ran ?? [];
      show(m.now!, (k) => ran.includes(k) || k === 'due'); t += 0.4;
      clip(`${p} has answered`);
      if (ran.length) { runs(m); clip('what reads it runs'); }
    } else if (m.at === 'rests') { show(m.now!); draw(); if (from !== t || events.at(-1)!.t >= t) { t += 0.4; clips.at(-1)!.to = +t.toFixed(2); from = t; } }
  }
  return { name, rest, clips, events: events.map((e) => ({ ...e, t: +e.t.toFixed(3) })), end: +t.toFixed(2), readers,
    edges: r.nodes.flatMap((n, i) => SIGNALS[i] ? reads(i).map((a) => [a, SIGNALS[i]]) : []) };
}
