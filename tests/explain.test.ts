import { describe, expect, test } from 'bun:test';
import { explain, type ExplainReads } from '../src-ui/model/explain';
import { discovery } from '../src-ui/model/discovery';

type Leaf = { authored: unknown; resolved: unknown };
interface Dto { sceneOf?: string; id: string; type: string; name?: string; page?: string; def?: string; entity?: string; leaves?: Record<string, Leaf> }
const c = (v: unknown): Leaf => ({ authored: v, resolved: v });
const b = (bind: string, resolved: unknown): Leaf => ({ authored: { bind }, resolved });

/** Scoped reads over a fixed document, counting each call. */
function reads(dtos: Dto[], models: Record<string, Record<string, unknown>>, items: Record<string, { id: string; key: string; kind: string; drag: boolean }[]>) {
  const by = new Map(dtos.map((d) => [d.id, d]));
  const calls: string[] = [];
  const r: ExplainReads = {
    async tree(scope, o) {
      calls.push(`tree ${scope}`);
      const d = by.get(scope);
      if (!d) throw new Error(`no node ${scope}`);
      const want = o.leaves, all = d.leaves ?? {};
      const leaves = want === true ? all : Array.isArray(want) ? Object.fromEntries(Object.entries(all).filter(([k]) => want.some((w) => k === w || k.startsWith(`${w}.`)))) : {};
      return { sceneOf: d.sceneOf, id: d.id, type: d.type, name: d.name ?? '', page: d.page ?? null, def: d.def ?? null, entity: d.entity ?? null, leaves };
    },
    async get(id) { calls.push(`get ${id}`); if (!models[id]) throw new Error(`no node ${id}`); return models[id]; },
    async sceneItems(model) { calls.push(`sceneItems ${model}`); return items[model ?? ''] ?? []; },
  };
  return { r, calls };
}

const doc: Dto[] = [
  { id: '#5', type: 'code_model', name: 'wheels', page: '#1' },
  { id: '#6', type: 'group', name: 'wheels scene', sceneOf: '#5', page: '#1', leaves: { 'repeat.each': b("get(#5, 'scene', list())", []) } },
  { id: '#6/~wheel-2', type: 'group', page: '#1' },
  { id: '#6/~wheel-2/7', type: 'mesh', name: 'solid', page: '#1', leaves: {
    'transform3d.pos': b('#6.repeat.item.p3', [1, 0, 2]), 'fill.color': b('#6.repeat.item.fill', [1, 0, 0, 1]), 'mesh.asset': c('cylinder'),
  } },
  { id: '#8', type: 'let', name: 'radius', page: '#1', leaves: { 'let.value': c(0.4) } },
  { id: '#9', type: 'use', name: 'count', page: '#1', def: 'std:slider', entity: '#10' },
  { id: '#10', type: 'entity', leaves: { 'args.level': c(4), 'args.min': c(1) } },
  { id: '#11', type: 'rect', name: 'card', page: '#1', leaves: { 'fill.color': c([0, 0, 1, 1]), 'opacity': b('#8.let.value', 0.4) } },
  { id: '#12', type: 'use', name: 'gauge', page: '#1', def: 'std:gauge' },
  { id: '#12/3', type: 'rect', name: 'needle', page: '#1' },
];
const models = { '#5': { name: 'wheels', status: 'ok', inputs: { radius: '#8', count: '#9', gone: '#99' }, data: { scene: [], total: 4 }, sceneItems: 4,
  source: "const out = [];\nfor (let i = 0; i < count; i++)\n  out.push(ui.cylinder({ key: `wheel-${i}`, pos: [i, 0, 2] }));\nreturn { scene: out };" } };
const items = { '#5': [{ id: '#6/~wheel-2', key: 'wheel-2', kind: 'mesh3d', drag: false }] };

describe('iron.explain', () => {
  test('a picked mesh copy resolves to its code model, item key, bindings and editable inputs', async () => {
    const { r, calls } = reads(doc, models, items);
    const e = await explain(r, '#6/~wheel-2/7');
    expect(e.kind).toBe('scene-item');
    expect(e.owner).toEqual({ id: '#5', type: 'code_model', name: 'wheels' });
    expect(e.item).toEqual({ id: '#6/~wheel-2', group: '#6', key: 'wheel-2', kind: 'mesh3d', drag: false, present: true });
    expect(e.node).toEqual({ type: 'mesh', name: 'solid', composition: '#1' });
    expect(e.bindings.map((x) => [x.leaf, x.formula, x.value])).toEqual([
      ['transform3d.pos', '#6.repeat.item.p3', '[1, 0, 2]'], ['fill.color', '#6.repeat.item.fill', '"#ff0000"'],
    ]);
    expect(e.model?.keyLines).toEqual([{ line: 3, text: 'out.push(ui.cylinder({ key: `wheel-${i}`, pos: [i, 0, 2] }));' }]);
    expect(e.model?.dataKeys).toEqual(['scene', 'total']);
    expect(e.inputs).toEqual([
      { name: 'radius', id: '#8', type: 'let', value: '0.4', edit: "tx.setParam('#8', value)" },
      { name: 'count', id: '#9', type: 'use', value: '{level: 4, min: 1}', edit: "tx.setParam('#9', value)" },
      { name: 'gone', id: '#99', type: 'missing', edit: 'no node #99: rewire with tx.setCodeModel(model, { inputs })' },
    ]);
    expect(e.edit[0]).toContain("tx.editModel('#5', old, replacement)");
    expect(e.edit[1]).toBe("Or change an input: tx.setParam('#8', value)");
    // Bounded: only the owning model's items, never every model's.
    expect(calls).toContain('sceneItems #5');
    expect(calls.filter((x) => x.startsWith('sceneItems'))).toHaveLength(1);
  });

  test('the item id itself, and a key no longer in the scene', async () => {
    const { r } = reads(doc, models, items);
    expect((await explain(r, '#6/~wheel-2')).item?.present).toBe(true);
    const gone = await explain(r, '#6/~wheel-9/7');
    expect(gone.kind).toBe('scene-item');
    expect(gone.item).toEqual({ id: '#6/~wheel-9', group: '#6', key: 'wheel-9', present: false });
    expect(gone.edit.at(-1)).toContain("not in #5's current scene");
  });

  test('bounds bindings and inputs', async () => {
    const { r } = reads(doc, models, items);
    const e = await explain(r, '#6/~wheel-2/7', { maxBindings: 1, maxInputs: 1 });
    expect(e.bindings).toHaveLength(1);
    expect(e.inputs.map((i) => i.name)).toEqual(['radius']);
    expect(e.truncated).toBe(true);
  });

  test('a code model, a placed part, a normal node and a missing id fall back to actionable edits', async () => {
    const { r } = reads(doc, models, items);
    const model = await explain(r, '#5');
    expect(model.kind).toBe('code-model');
    expect(model.inputs).toHaveLength(3);
    expect(model.edit[0]).toContain("tx.editModel('#5'");

    const part = await explain(r, '#12/3');
    expect(part.kind).toBe('part');
    expect(part.owner).toEqual({ id: '#12', type: 'use', name: 'gauge', def: 'std:gauge' });
    expect(part.edit[0]).toContain(`tx.override('#12', "needle", { … })`);

    const rect = await explain(r, '#11');
    expect(rect.kind).toBe('node');
    expect(rect.owner).toBeNull();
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
