// From what the graph did (`inside.json`, held by a test in `graph/shown.rs`) to what is seen of its inside, as `told.ts` does for the edge:
//   inside(name)  { name, rest: { id: value }, clips: [{ name, from, to }], events, end }
// What is held, by id: `a` its value, `a.height`, `a.flags`, `a.readers`, `a.formula`; `bucket.0` the names in it, the last on top; `lowest`; `other` whether the other page is shown.
import recorded from './inside.json';
import type { Event } from './told';

type Cell = { n: number; height: number; flags: string[]; value: number; error: string | null; readers: string[] };
type Moment = { at: string; did: [string, string, number][]; cells: Record<string, Cell>; refused?: string };
export const FORMULAS: Record<string, string> = { sum: 'a + b', twice: '2 * a', both: 'sum + twice', big: 'a > 9 ? 1 : 0', colour: '10 + big', far: '3 * a', further: 'far + 1' };
const FLAGS = ['QUEUED', 'ASLEEP', 'CHANGED', 'MAYBE'];

export function inside(name: string) {
  const moments = (recorded as unknown as Record<string, Moment[]>)[name], first = moments[0].cells;
  const has: Record<string, string> = { lowest: '–', other: '' }, events: Event[] = [], clips: { name: string; from: number; to: number }[] = [], count: Record<string, number> = {};
  let t = 0.5, from = 0, pace = 1;
  const wait = (d: number) => { t += d * pace; };
  const set = (id: string, to: string, at = t) => { if (has[id] !== to) { has[id] = to; events.push({ t: at, d: 0.35, set: id, to }); } };
  const clip = (what: string) => { t += Math.max(0.36, 0.4 * pace); count[what] = (count[what] ?? 0) + 1; clips.push({ name: count[what] > 1 ? `${what} ${count[what]}` : what, from: +from.toFixed(2), to: +t.toFixed(2) }); from = t; };
  const along = (a: string, b: string, d = 0.5) => { events.push({ t, d: d * pace, along: [a, b] }); wait(d); };
  const list = (id: string) => has[id] ? has[id].split(', ') : [], put = (id: string, all: string[]) => set(id, all.join(', '));
  const flag = (c: string, f: string, on: boolean) => put(`${c}.flags`, FLAGS.filter((x) => x === f ? on : list(`${c}.flags`).includes(x)));

  for (const [k, c] of Object.entries(first)) Object.assign(has, { [k]: String(c.value), [`${k}.height`]: String(c.height), [`${k}.flags`]: c.flags.join(', '), [`${k}.readers`]: c.readers.join(', '), [`${k}.formula`]: FORMULAS[k] ?? '' });
  for (let h = 0; h < 4; h++) has[`bucket.${h}`] = '';
  const rest = { ...has };

  moments.slice(1).forEach((m, nth) => {
    // One change after another is one step each: what they are like was seen at the first.
    const whole = name === 'unseen' && m.at.startsWith('preview') || (name === 'formula' && m.at.startsWith('preview')), step = (what: string) => { if (!whole) clip(what); };
    pace = whole && nth ? 0.45 : whole ? 0.7 : 1;
    const drag = m.at.match(/^preview\((\w+), (.+)\)$/), formula = m.at.match(/^(\w+) = (.+)$/);
    let pokes = '', begun = '';
    if (drag) { events.push({ t, d: pace, sends: ['hand', drag[1]], says: [m.at] }); wait(1); set(drag[1], drag[2]); begun = `${drag[1]} is ${drag[2]}`; }
    if (formula) {
      const said = formula[2];
      events.push({ t, d: 1.2, sends: ['hand', formula[1]], says: [`${formula[1]} = ${said}`] }); wait(1.2);
      if (m.refused) { events.push({ t, d: 1.4, sends: [formula[1], 'hand'], says: ['refused: it would depend on itself'] }); wait(1.4); clip(`${formula[1]} is refused`); return; }
      set(`${formula[1]}.formula`, said); for (const [k, c] of Object.entries(m.cells)) put(`${k}.readers`, c.readers); wait(0.5); clip(`${formula[1]} reads others`);
      begun = 'it moves up';
    }
    if (m.at === 'another page is shown') { set('other', 'yes'); begun = m.at; wait(0.4); }
    for (const [i, [what, c, n]] of m.did.entries()) {
      const next = m.did[i + 1]?.[0];
      if (what === 'readers') { if (begun === 'it moves up') { step(begun); begun = ''; } pokes = c; }
      else if (what === 'height') { set(`${c}.height`, String(n)); wait(0.8); }
      else if (what === 'bucket') { if (pokes) along(pokes, c); flag(c, 'QUEUED', true); along(c, `bucket.${n}`, 0.4); put(`bucket.${n}`, [...list(`bucket.${n}`), c]); if (has.lowest === '–' || n < +has.lowest) set('lowest', String(n)); wait(0.25); }
      else if (what === 'is queued') { along(pokes, c); wait(0.3); }
      else if (what === 'CHANGED') { along(pokes, c); flag(c, 'CHANGED', true); wait(0.3); pokes = pokes; }
      else if (what === 'MAYBE') { along(Object.keys(m.cells).find((k) => m.cells[k].readers.includes(c))!, c); flag(c, 'MAYBE', true); wait(0.3); }
      else if (what === 'wake') { for (const f of ['ASLEEP', 'CHANGED', 'MAYBE']) flag(c, f, false); wait(0.4); }
      else if (what === 'take') { if (begun) { step(begun); begun = ''; } set('lowest', String(n)); wait(0.2); put(`bucket.${n}`, list(`bucket.${n}`).filter((x) => x !== c)); flag(c, 'QUEUED', false); along(`bucket.${n}`, c, 0.4); pokes = ''; }
      else if (what === 'ran') { events.push({ t, d: 0.5 * pace, run: c }); wait(0.3); if (n) { set(c, String(m.cells[c].value)); wait(0.3); } else wait(0.4); }
      // A cell is done with once all that reads it was told.
      if (next === undefined || next === 'take') { const last = m.did.slice(0, i + 1).findLast((d) => d[0] === 'ran'); if (next === undefined) set('lowest', '–'); if (last) step(`${last[1]} runs`); }
    }
    if (whole) clip(begun || `${drag![1]} is ${drag![2]}`);
    // What was told one by one comes to what stands there now, or the picture is wrong.
    for (const [k, c] of Object.entries(m.cells)) for (const [id, is] of [[k, String(c.value)], [`${k}.height`, String(c.height)], [`${k}.flags`, c.flags.join(', ')], [`${k}.readers`, c.readers.join(', ')]]) if (has[id] !== is) throw new Error(`${name}, ${m.at}: ${id} is ${has[id]} here and ${is} in the graph`);
  });
  return { name, rest, clips, events: events.map((e) => ({ ...e, t: +e.t.toFixed(3) })), end: +t.toFixed(2), at: Object.fromEntries(Object.entries(first).map(([k, c]) => [k, c.n])) };
}
