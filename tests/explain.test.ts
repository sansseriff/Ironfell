import { describe, expect, test } from 'bun:test';
import type { ModelInput, NodeOwner as Owner } from '../src-ui/model/discovery.generated';
import { explain, type ExplainReads } from '../src-ui/model/explain';
import { discovery } from '../src-ui/model/discovery';

type Leaf = { authored: unknown; resolved: unknown };
interface Dto { id: string; type: string; name?: string; page?: string; def?: string; entity?: string; leaves?: Record<string, Leaf>; owners?: Owner[] }
const c = (v: unknown): Leaf => ({ authored: v, resolved: v });
const b = (bind: string, resolved: unknown): Leaf => ({ authored: { bind }, resolved });

/** Scoped reads over a fixed document, counting each call. A missing scope
 *  rejects with the engine's reason (`missing`, by id). */
function reads(dtos: Dto[], models: Record<string, Record<string, unknown>>, items: Record<string, { id: string; key: string; kind: string; drag: boolean }[]>, missing: Record<string, string> = {}) {
  const by = new Map(dtos.map((d) => [d.id, d]));
  const calls: string[] = [];
  const r: ExplainReads = {
    async tree(scope, o) {
      calls.push(`tree ${scope}`);
      const d = by.get(scope);
      if (!d) throw new Error(missing[scope] ?? `no node ${scope}`);
      const want = o.leaves, all = d.leaves ?? {};
      const leaves = want === true ? all : Array.isArray(want) ? Object.fromEntries(Object.entries(all).filter(([k]) => want.some((w) => k === w || k.startsWith(`${w}.`)))) : {};
      return { id: d.id, type: d.type, name: d.name ?? '', page: d.page ?? null, def: d.def ?? null, entity: d.entity ?? null, leaves, owners: d.owners ?? [] };
    },
    async get(id) { calls.push(`get ${id}`); if (!models[id]) throw new Error(`no node ${id}`); return models[id]; },
    async sceneItems(model) { calls.push(`sceneItems ${model}`); return items[model ?? ''] ?? []; },
  };
  return { r, calls };
}

const wheel = (key: string): Owner[] => [{ kind: 'item', of: '#6', derived: false, item: `#6/~${key}`, key, model: '#5' }];
const doc: Dto[] = [
  { id: '#5', type: 'code_model', name: 'wheels', page: '#1' },
  { id: '#6', type: 'group', name: 'wheels scene', page: '#1', leaves: { 'repeat.each': b("get(#5, 'scene', list())", []) } },
  { id: '#6/~wheel-2', type: 'group', page: '#1', owners: wheel('wheel-2') },
  { id: '#6/~wheel-2/7', type: 'mesh', name: 'solid', page: '#1', owners: wheel('wheel-2'), leaves: {
    'transform3d.pos': b('#6.repeat.item.p3', [1, 0, 2]), 'fill.color': b('#6.repeat.item.fill', [1, 0, 0, 1]), 'mesh.asset': c('cylinder'),
  } },
  // Live, but not among the model's scene items (the model has not answered since).
  { id: '#6/~wheel-5/7', type: 'mesh', name: 'solid', page: '#1', owners: wheel('wheel-5') },
  { id: '#8', type: 'let', name: 'radius', page: '#1', leaves: { 'let.value': c(0.4) } },
  { id: '#9', type: 'use', name: 'count', page: '#1', def: 'std:slider', entity: '#10' },
  { id: '#10', type: 'entity', leaves: { 'args.level': c(4), 'args.min': c(1) } },
  { id: '#11', type: 'rect', name: 'card', page: '#1', leaves: { 'fill.color': c([0, 0, 1, 1]), 'opacity': b('#8.let.value', 0.4) } },
  { id: '#12', type: 'use', name: 'gauge', page: '#1', def: 'std:gauge', entity: '#13' },
  { id: '#12/3', type: 'rect', name: 'needle', page: '#1', owners: [{ kind: 'part', of: '#12', derived: false, part: '#3', name: 'needle', def: 'std:gauge' }] },
  // A part of a component nested in the gauge: the person edits the placed gauge.
  { id: '#12/4/9', type: 'rect', name: 'tick', page: '#1', owners: [
    { kind: 'part', of: '#12/4', derived: true, part: '#9', name: 'tick', def: 'std:dial' },
    { kind: 'part', of: '#12', derived: false, part: '#4', name: 'dial', def: 'std:gauge' },
  ] },
  // A copy the gauge's own kernel draws.
  { id: '#12/5/~a/2', type: 'path', name: 'arc', page: '#1', owners: [
    { kind: 'item', of: '#12/5', derived: true, item: '#12/5/~a', key: 'a', model: '#12/6' },
    { kind: 'part', of: '#12', derived: false, part: '#5', name: 'arcs', def: 'std:gauge' },
  ] },
  { id: '#20', type: 'code_model', name: 'other', page: '#1' },
  { id: '#21', type: 'let', name: 'k', page: '#1', leaves: { 'let.value': c(2) } },
];
const inputs: ModelInput[] = [
  { name: 'radius', source: { id: '#8', type: 'let', leaf: 'let.value' }, reads: [{ id: '#8', leaf: 'let.value' }] },
  { name: 'count', source: { id: '#10', type: 'entity', leaf: 'args.level', use: '#9' }, reads: [{ id: '#10/2', leaf: 'port.signal' }] },
  { name: 'other', reads: [{ id: '#20', leaf: 'query.value' }] },
  { name: 'sum', reads: [{ id: '#8', leaf: 'let.value' }, { id: '#21', leaf: 'let.value' }] },
];
const source = "const out = [];\nfor (let i = 0; i < count; i++)\n  out.push(ui.cylinder({ key: `wheel-${i}`, pos: [i, 0, 2] }));\nreturn { scene: out };";
const models = {
  '#5': { name: 'wheels', status: 'ok', inputs, data: { scene: [], total: 4 }, sceneItems: 4, source },
  '#12/6': { name: 'kernel', status: 'ok', inputs: [], data: {}, sceneItems: 1, source: 'return { scene: [] };' },
};
const items = { '#5': [{ id: '#6/~wheel-2', key: 'wheel-2', kind: 'mesh3d', drag: false }], '#12/6': [{ id: '#12/5/~a', key: 'a', kind: 'path', drag: false }] };
const gone = "no node #6/~wheel-9/7: code model #5 does not draw item key 'wheel-9' in its scene #6 now";

describe('iron.explain', () => {
  test('a picked mesh copy resolves to its code model, item key, bindings and inputs by source or dependency', async () => {
    const { r, calls } = reads(doc, models, items);
    const e = await explain(r, '#6/~wheel-2/7');
    expect(e.kind).toBe('scene-item');
    expect(e.owner).toEqual({ id: '#5', type: 'code_model', name: 'wheels' });
    expect(e.owners).toEqual(wheel('wheel-2'));
    expect(e.item).toEqual({ id: '#6/~wheel-2', group: '#6', key: 'wheel-2', kind: 'mesh3d', drag: false, present: true });
    expect(e.node).toEqual({ type: 'mesh', name: 'solid', composition: '#1' });
    expect(e.bindings.map((x) => [x.leaf, x.formula, x.value])).toEqual([
      ['transform3d.pos', '#6.repeat.item.p3', '[1, 0, 2]'], ['fill.color', '#6.repeat.item.fill', '"#ff0000"'],
    ]);
    expect(e.model?.keyLines).toEqual([{ line: 3, text: 'out.push(ui.cylinder({ key: `wheel-${i}`, pos: [i, 0, 2] }));' }]);
    expect(e.model?.dataKeys).toEqual(['scene', 'total']);
    expect(e.inputs).toEqual([
      { name: 'radius', computed: false, id: '#8', type: 'let', leaf: 'let.value', value: '0.4', reads: ['#8.let.value'], edit: "tx.setParam('#8', value)" },
      { name: 'count', computed: false, id: '#10', type: 'entity', leaf: 'args.level', value: '4', reads: ['#10/2.port.signal'], edit: "tx.set('#9', { level: value })" },
      { name: 'other', computed: true, id: null, type: null, reads: ['#20.query.value'], edit: "another model's data: iron.explain('#20')" },
      { name: 'sum', computed: true, id: null, type: null, reads: ['#8.let.value', '#21.let.value'],
        edit: "computed from #8.let.value, #21.let.value: change what it reads, or rewire with tx.setCodeModel('#5', { inputs })" },
    ]);
    expect(e.edit[0]).toContain("tx.editModel('#5', old, replacement)");
    expect(e.edit[1]).toBe("Or change an input: tx.setParam('#8', value)");
    // Bounded: only the owning model's items, never every model's; the id's text is never parsed for the group.
    expect(calls.filter((x) => x.startsWith('sceneItems'))).toEqual(['sceneItems #5']);
    expect(calls).not.toContain('tree #6');
  });

  test('the item node itself, an item not yet in the scene, and one the engine says is no longer drawn', async () => {
    const { r } = reads(doc, models, items, { '#6/~wheel-9/7': gone });
    expect((await explain(r, '#6/~wheel-2')).item?.present).toBe(true);
    const stale = await explain(r, '#6/~wheel-5/7');
    expect(stale.kind).toBe('scene-item');
    expect(stale.item).toEqual({ id: '#6/~wheel-5', group: '#6', key: 'wheel-5', present: false });
    expect(stale.edit.at(-1)).toContain("not in #5's current scene items");
    const missing = await explain(r, '#6/~wheel-9/7');
    expect(missing.kind).toBe('missing');
    expect(missing.edit[0]).toStartWith(gone);
  });

  test('bounds bindings and inputs', async () => {
    const { r } = reads(doc, models, items);
    const e = await explain(r, '#6/~wheel-2/7', { maxBindings: 1, maxInputs: 1 });
    expect(e.bindings).toHaveLength(1);
    expect(e.inputs.map((i) => i.name)).toEqual(['radius']);
    expect(e.truncated).toBe(true);
  });

  test('a part resolves to the placed component a person edits, however deeply nested', async () => {
    const { r } = reads(doc, models, items);
    const part = await explain(r, '#12/3');
    expect(part.kind).toBe('part');
    expect(part.owner).toEqual({ id: '#12', type: 'use', name: 'gauge', def: 'std:gauge' });
    expect(part.edit[0]).toContain(`tx.override('#12', "needle", { … })`);

    const nested = await explain(r, '#12/4/9');
    expect(nested.kind).toBe('part');
    expect(nested.owner).toEqual({ id: '#12', type: 'use', name: 'gauge', def: 'std:gauge' });
    expect(nested.edit[0]).toBe(`Part "tick" of std:dial #12/4, inside placed std:gauge #12: set its inputs with tx.set('#12', { … }) (await iron.library.describe('std:gauge') lists them).`);

    const kernel = await explain(r, '#12/5/~a/2');
    expect(kernel.kind).toBe('scene-item');
    expect(kernel.model?.id).toBe('#12/6');
    expect(kernel.item?.present).toBe(true);
    expect(kernel.edit[0]).toContain("inside placed std:gauge #12 as item key 'a': set its inputs with tx.set('#12', { … })");
    expect(kernel.edit.join('\n')).not.toContain('editModel');
  });

  test('a code model, a normal node and a missing id fall back to actionable edits', async () => {
    const { r } = reads(doc, models, items);
    const model = await explain(r, '#5');
    expect(model.kind).toBe('code-model');
    expect(model.inputs).toHaveLength(4);
    expect(model.edit[0]).toContain("tx.editModel('#5'");

    const rect = await explain(r, '#11');
    expect(rect.kind).toBe('node');
    expect(rect.owner).toBeNull();
    expect(rect.owners).toEqual([]);
    expect(rect.bindings).toEqual([{ leaf: 'opacity', formula: '#8.let.value', value: '0.4' }]);
    expect(rect.edit).toEqual(["tx.set('#11', { … }) (await iron.view('#11') shows its props)",
      "opacity is the formula #8.let.value: change what it reads, or tx.set('#11', { … }) to replace it."]);

    expect((await explain(r, '#8')).edit).toEqual(["tx.setParam('#8', value)"]);
    const missing = await explain(r, '#404');
    expect(missing.kind).toBe('missing');
    expect(missing.edit[0]).toContain('iron.pick(view, pixel)');
  });

  test('is in the SDK contract discovery reads', () => {
    expect(discovery.capabilities()).toContain('iron.explain');
    expect(discovery.describe('Explanation')).toContain('scene-item');
  });
});
