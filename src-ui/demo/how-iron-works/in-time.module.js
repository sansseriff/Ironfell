// graph in time: what a recording says of each thing at a moment, for a page that is dragged to and fro in time.
//   const p = play(ui, tale, time);     tale: a signal, { rest: { id: value }, events }, as `map/told.ts` makes them; time: a signal, seconds in it
// p.is(id)      what it holds          p.number(id)  the same as a number, on its way from what it was
// p.lit(id)     1 while it is worked out or has just been written, then down to 0
// p.along, p.sends   what is on its way: signals of lists of events, each with a key; p.part(event): how far it is, from 0 to 1
const smooth = (t) => t * t * (3 - 2 * t), clamp = (x) => Math.min(1, Math.max(0, x)), FADE = 0.6;
export const play = (ui, tale, time) => {
  const index = ui.derived(() => {
    const { rest, events } = tale(), sets = {}, lights = {};
    for (const [id, to] of Object.entries(rest)) sets[id] = [{ t: -1, d: 0, to }];
    const going = events.map((e, i) => ({ ...e, key: `${tale().name} ${i}` }));
    for (const e of going) { if (e.set) (sets[e.set] ??= [{ t: -1, d: 0, to: '' }]).push({ t: e.t, d: e.d, to: e.to }); const id = e.set ?? e.run; if (id) (lights[id] ??= []).push(e); }
    return { sets, lights, along: going.filter((e) => e.along), sends: going.filter((e) => e.sends) };
  });
  const lastOf = (list, t) => { let a = 0, b = list?.length ?? 0; while (a < b) { const m = (a + b) >> 1; if (list[m].t <= t) a = m + 1; else b = m; } return a - 1; };
  const is = (id) => { const list = index().sets[id]; return list ? list[Math.max(0, lastOf(list, time()))].to : ''; };
  const now = (kind) => ui.derived(() => index()[kind].filter((e) => e.t <= time() && time() < e.t + e.d));
  return {
    is, along: now('along'), sends: now('sends'), part: (e) => smooth(clamp((time() - e.t) / e.d)),
    number: (id) => { const list = index().sets[id], k = Math.max(0, lastOf(list, time())), b = parseFloat(list[k].to), a = k ? parseFloat(list[k - 1].to) : b; return a + (b - a) * smooth(clamp((time() - list[k].t) / 0.35)); },
    lit: (id) => { const list = index().lights[id], k = lastOf(list, time()); if (k < 0) return 0; const e = list[k], over = time() - e.t - e.d; return over <= 0 ? 1 : 1 - clamp(over / FADE); },
    all: () => Object.fromEntries(Object.keys(index().sets).map((id) => [id, is(id)])),
  };
};
