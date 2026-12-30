// story: what a system of blocks holds at each step of a flow, from data that says only what each step changes. Nothing here knows of drawing.
//   const { name, lead, steps } = story({ blocks, flows }, 'drag', 'web');
// blocks: [{ id, holds: { row: text } }]. flows: [{ id, name, lead, after?, steps, missing?: { place: why } }]; `after` is the flow at whose end it begins.
// A step as it comes: { go: [block, block, …] | in: block, packet?, tag?, change?: { block: { row: text | [text now, text after] } }, say }.
// steps[0] is before the first. Each has besides what it came with:
//   rows    { block: { row: text } }: what everything says at the end of this step, while it is the present one
//   marked  ['block.row']: what this step changed
//   lit     [block]: what has part in it

const with_ = (rows, change = {}, pick) => Object.entries(change).reduce((all, [block, texts]) => ({ ...all, [block]: { ...all[block], ...Object.fromEntries(Object.entries(texts).map(([row, t]) => [row, [t].flat().at(pick)])) } }), rows);

export const story = ({ blocks, flows }, id, place) => {
  const find = (id) => flows.find((f) => f.id === id) ?? (() => { throw new Error(`no flow "${id}"`); })();
  /** What holds before a flow begins, and after it. */
  const before = (flow) => flow.after ? after(find(flow.after)) : Object.fromEntries(blocks.map((b) => [b.id, b.holds ?? {}]));
  const after = (flow) => flow.steps.reduce((rows, s) => with_(rows, s.change, -1), before(flow));
  const flow = find(id), why = flow.missing?.[place];
  let rows = before(flow);
  const steps = [{ say: why ?? flow.lead, rows, marked: [], lit: [] }];
  for (const s of why ? [{ say: why }] : flow.steps) {
    const lit = [...new Set(s.go ?? (s.in ? [s.in] : []))];
    steps.push({ ...s, rows: with_(rows, s.change, 0), marked: Object.entries(s.change ?? {}).flatMap(([block, texts]) => Object.keys(texts).map((row) => `${block}.${row}`)), lit });
    rows = with_(rows, s.change, -1);
  }
  return { ...flow, steps };
};

/** The most rows each block ever has, so that a block need not grow: { block: n }. */
export const room = (content) => {
  const most = {};
  for (const flow of content.flows) for (const { rows } of story(content, flow.id).steps) for (const id in rows) most[id] = Math.max(most[id] ?? 0, Object.keys(rows[id]).length);
  return most;
};
