import { describe, expect, test } from 'bun:test';
import { explain, type ExplainModelInput as ModelInput, type ExplainNodeOwner as Owner, type ExplainReads } from '../src-ui/model/explain';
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
  { name: 'radius', kind: 'source', source: { id: '#8', type: 'let', leaf: 'let.value' }, reads: [{ id: '#8', leaf: 'let.value' }] },
  { name: 'count', kind: 'source', source: { id: '#10', type: 'entity', leaf: 'args.level', use: '#9' }, reads: [{ id: '#10/2', leaf: 'port.signal' }] },
  { name: 'other', kind: 'computed', reads: [{ id: '#20', leaf: 'query.value' }] },
  { name: 'sum', kind: 'computed', reads: [{ id: '#8', leaf: 'let.value' }, { id: '#21', leaf: 'let.value' }] },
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
      { name: 'radius', kind: 'source', computed: false, id: '#8', type: 'let', leaf: 'let.value', value: '0.4', reads: ['#8.let.value'], edit: "tx.setParam('#8', value)" },
      { name: 'count', kind: 'source', computed: false, id: '#10', type: 'entity', leaf: 'args.level', value: '4', reads: ['#10/2.port.signal'], edit: "tx.set('#9', { level: value })" },
      { name: 'other', kind: 'computed', computed: true, id: null, type: null, reads: ['#20.query.value'], models: ['#20'], edit: "another model's data: iron.explain('#20')" },
      { name: 'sum', kind: 'computed', computed: true, id: null, type: null, reads: ['#8.let.value', '#21.let.value'],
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
    expect(missing.reason).toBe(gone);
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

  test('5B-3: preserves Unicode and punctuation keys through explain, keyLines and missing reasons', async () => {
    const uniSource = [
      'const out = [];',
      "out.push(ui.circle({ key: 'α/1', cx: 10, cy: 10, r: 5 }));",
      "out.push(ui.circle({ key: `café:${i}`, cx: 20, cy: 10, r: 5 }));",
      "out.push(ui.circle({ key: \"o'brien/2\", cx: 30, cy: 10, r: 5 }));",
      "out.push(ui.circle({ key: 'π', cx: 40, cy: 10, r: 5 }));",
      'return { scene: out };',
    ].join('\n');
    const uniDocs: Dto[] = [
      { id: '#5', type: 'code_model', name: 'uni', page: '#1' },
      { id: '#6/~1_abc/7', type: 'path', name: 'shape', page: '#1', owners: [{ kind: 'item', of: '#6', derived: false, item: '#6/~1_abc', key: 'α/1', model: '#5', models: ['#5'] }] },
      { id: '#6/~caf_xyz/7', type: 'path', name: 'shape', page: '#1', owners: [{ kind: 'item', of: '#6', derived: false, item: '#6/~caf_xyz', key: 'café:3', model: '#5', models: ['#5'] }] },
      { id: '#6/~ob_123/7', type: 'path', name: 'shape', page: '#1', owners: [{ kind: 'item', of: '#6', derived: false, item: '#6/~ob_123', key: "o'brien/2", model: '#5', models: ['#5'] }] },
      { id: '#6/~_pi/7', type: 'path', name: 'shape', page: '#1', owners: [{ kind: 'item', of: '#6', derived: false, item: '#6/~_pi', key: 'π', model: '#5', models: ['#5'] }] },
    ];
    const uniModels = { '#5': { name: 'uni', status: 'ok', inputs: [], data: {}, sceneItems: 4, source: uniSource } };
    const uniItems = {
      '#5': [
        { id: '#6/~1_abc', key: 'α/1', kind: 'circle', drag: false },
        { id: '#6/~caf_xyz', key: 'café:3', kind: 'circle', drag: false },
        { id: '#6/~ob_123', key: "o'brien/2", kind: 'circle', drag: false },
        { id: '#6/~_pi', key: 'π', kind: 'circle', drag: false },
      ],
    };
    const omittedMsg = "no node #6/~1_abc/7: item key 'α/1' of code model #5 is omitted in its scene #6";
    const { r } = reads(uniDocs, uniModels, uniItems, { '#6/~1_omitted/7': omittedMsg });

    const a = await explain(r, '#6/~1_abc/7');
    expect(a.item?.key).toBe('α/1');
    expect(a.model?.keyLines).toEqual([{ line: 2, text: "out.push(ui.circle({ key: 'α/1', cx: 10, cy: 10, r: 5 }));" }]);
    expect(a.edit[0]).toContain("item key 'α/1'");

    const cafe = await explain(r, '#6/~caf_xyz/7');
    expect(cafe.item?.key).toBe('café:3');
    expect(cafe.model?.keyLines).toEqual([{ line: 3, text: 'out.push(ui.circle({ key: `café:${i}`, cx: 20, cy: 10, r: 5 }));' }]);

    const quote = await explain(r, '#6/~ob_123/7');
    expect(quote.item?.key).toBe("o'brien/2");
    expect(quote.edit[0]).toContain("item key 'o\\'brien/2'");
    expect(quote.model?.keyLines).toEqual([{ line: 4, text: 'out.push(ui.circle({ key: "o\'brien/2", cx: 30, cy: 10, r: 5 }));' }]);

    const pi = await explain(r, '#6/~_pi/7');
    expect(pi.item?.key).toBe('π');
    expect(pi.model?.keyLines).toEqual([{ line: 5, text: "out.push(ui.circle({ key: 'π', cx: 40, cy: 10, r: 5 }));" }]);

    const missing = await explain(r, '#6/~1_omitted/7');
    expect(missing.kind).toBe('missing');
    expect(missing.reason).toBe(omittedMsg);
    expect(missing.edit[0]).toStartWith(omittedMsg);
  });

  test('5B-4, 5B-5, 5B-6, 5B-9: distinguishes provenance, shows slider unit 10 conversion, avoids arbitrary first figure, and explains every dependency', async () => {
    const richDocs: Dto[] = [
      { id: '#5', type: 'code_model', name: 'solver', page: '#1' },
      { id: '#8', type: 'let', name: 'base', page: '#1', leaves: { 'let.value': c(2) } },
      { id: '#10', type: 'entity', leaves: { 'args.level': c(3) } },
      { id: '#30', type: 'entity', leaves: { 'args.level': c(4) } },
      { id: '#40', type: 'entity', leaves: { 'args.level': c(5) } },
      { id: '#50', type: 'let', name: 'power', page: '#1', leaves: { 'let.value': c(0.005) } },
    ];
    const richInputs: ModelInput[] = [
      // 5B-5: slider with unit 10
      { name: 'gap', kind: 'source', source: { id: '#10', type: 'entity', leaf: 'args.level', use: '#9', scale: 10 }, reads: [{ id: '#10/2', leaf: 'port.signal' }] },
      // 5B-5: slider with physical quantity unit 10 mW
      { name: 'beam', kind: 'source', source: { id: '#30', type: 'entity', leaf: 'args.level', use: '#29', scale: 0.01, unit: '10 mW', inputUnit: 'W' }, reads: [{ id: '#30/2', leaf: 'port.signal' }] },
      // 5B-5: affine linear let
      { name: 'shifted', kind: 'source', source: { id: '#8', type: 'let', leaf: 'let.value', scale: 2, offset: 5 }, reads: [{ id: '#99', leaf: 'let.value' }] },
      // 5B-6: shared entity with two figures (must NOT pick #41 arbitrarily)
      { name: 'shared', kind: 'source', source: { id: '#40', type: 'entity', leaf: 'args.level', uses: ['#41', '#42'], scale: 10 }, reads: [{ id: '#40/2', leaf: 'port.signal' }] },
      // 5B-4: time-driven clock through std:clock port
      { name: 't', kind: 'time', reads: [{ id: '#60/2', leaf: 'port.signal' }], depends: [{ id: '#60/1', leaf: 'accumulate.value' }] },
      // 5B-4: instance-owned leaf
      { name: 'ov', kind: 'instance', owner: { id: '#70', type: 'entity', def: 'std:plot', use: '#71' }, reads: [{ id: '#70/5', leaf: 'let.value' }] },
      // 5B-9: two models + param (never privilege first model)
      { name: 'mix', kind: 'computed', reads: [{ id: '#20', leaf: 'query.value' }, { id: '#22', leaf: 'query.value' }, { id: '#8', leaf: 'let.value' }] },
      // 5B-9: indirect models via lets in depends
      { name: 'indirect', kind: 'computed', reads: [{ id: '#a', leaf: 'let.value' }, { id: '#b', leaf: 'let.value' }], depends: [{ id: '#20', leaf: 'query.value' }, { id: '#22', leaf: 'query.value' }] },
    ];
    const richModels = { '#5': { name: 'solver', status: 'ok', inputs: richInputs, data: {}, sceneItems: 0, source: 'return {};' } };
    const { r } = reads(richDocs, richModels, {});
    const e = await explain(r, '#5', { maxInputs: 10 });

    const byName = Object.fromEntries(e.inputs.map((i) => [i.name, i]));
    // 5B-5: slider with unit 10
    expect(byName.gap).toMatchObject({
      kind: 'source', computed: false, id: '#10', leaf: 'args.level', value: '3', inputValue: '30', scale: 10,
      conversion: 'input = 10 * level; level = input / 10',
    });
    expect(byName.gap.edit).toContain("tx.set('#9', { level: value / 10 })");
    expect(byName.gap.edit).toContain('input = 10 * level');

    // 5B-5: slider with unit 10 mW
    expect(byName.beam).toMatchObject({
      kind: 'source', computed: false, value: '4', inputValue: '0.04', scale: 0.01, unit: '10 mW', inputUnit: 'W',
      conversion: '1 level = 10 mW; input (W) = 0.01 * level; level = input / 0.01',
    });
    expect(byName.beam.edit).toContain("tx.set('#29', { level: value / 0.01 })");

    // 5B-5: affine linear let
    expect(byName.shifted).toMatchObject({ kind: 'source', value: '2', inputValue: '9', scale: 2, offset: 5 });
    expect(byName.shifted.edit).toContain("tx.setParam('#8', (value - 5) / 2)");

    // 5B-6: multiple figures never select an arbitrary first figure
    expect(byName.shared.uses).toEqual(['#41', '#42']);
    expect(byName.shared.edit).toContain(`tx.set('#40', { "args.level": value / 10 })`);
    expect(byName.shared.edit).toContain('shared by figures #41, #42');
    expect(byName.shared.edit).not.toContain("tx.set('#41'");

    // 5B-4: time-driven vs instance-owned vs computed
    expect(byName.t).toMatchObject({ kind: 'time', computed: false, id: null });
    expect(byName.t.edit).toContain('driven by time');
    expect(byName.t.edit).toContain('#60/1.accumulate.value');

    expect(byName.ov).toMatchObject({ kind: 'instance', computed: false, id: null, owner: '#71' });
    expect(byName.ov.edit).toContain('instance-owned by placed std:plot #71');
    expect(byName.ov.edit).toContain("tx.set('#71', { … })");

    // 5B-9: all dependencies explained without privileging the first model
    expect(byName.mix).toMatchObject({ kind: 'computed', computed: true, models: ['#20', '#22'] });
    expect(byName.mix.edit).toContain("iron.explain('#20')");
    expect(byName.mix.edit).toContain("iron.explain('#22')");
    expect(byName.mix.edit).toContain('#8.let.value');

    expect(byName.indirect).toMatchObject({ kind: 'computed', computed: true, models: ['#20', '#22'] });
    expect(byName.indirect.edit).toContain("iron.explain('#20')");
    expect(byName.indirect.edit).toContain("iron.explain('#22')");
  });

  test('5B-7: derived kernels identify editable placed instances and never suggest editModel on the derived id', async () => {
    const kDocs: Dto[] = [
      { id: '#12', type: 'use', name: 'bode', page: '#1', def: 'std:plot', entity: '#13' },
      { id: '#12/6', type: 'code_model', name: 'kernel', page: '#1', owners: [
        { kind: 'part', of: '#12', derived: false, part: '#6', name: 'kernel', def: 'std:plot' },
      ] },
      { id: '#13', type: 'entity', name: 'shared plot', def: 'std:plot' },
      { id: '#13/6', type: 'code_model', name: 'kernel', page: '#1', owners: [
        { kind: 'part', of: '#13', derived: false, part: '#6', name: 'kernel', def: 'std:plot', uses: ['#12', '#14'] },
      ] },
    ];
    const kModels = {
      '#12/6': { name: 'kernel', status: 'ok', inputs: [], data: {}, sceneItems: 2, source: 'kernel:plot' },
      '#13/6': { name: 'kernel', status: 'ok', inputs: [], data: {}, sceneItems: 2, source: 'kernel:plot' },
    };
    const { r } = reads(kDocs, kModels, {});

    const single = await explain(r, '#12/6');
    expect(single.kind).toBe('code-model');
    expect(single.model?.id).toBe('#12/6');
    expect(single.owner).toEqual({ id: '#12', type: 'use', name: 'bode', def: 'std:plot' });
    expect(single.edit[0]).toContain("Derived kernel #12/6 of placed std:plot #12: set its inputs with tx.set('#12', { … })");
    expect(single.edit.join('\n')).not.toContain('editModel');
    expect(single.edit.join('\n')).not.toContain('setCodeModel');

    const shared = await explain(r, '#13/6');
    expect(shared.owner).toEqual({ id: '#13', type: 'entity', name: 'shared plot', def: 'std:plot', uses: ['#12', '#14'] });
    expect(shared.edit[0]).toContain("tx.set('#13', { … })");
    expect(shared.edit[0]).toContain('shared by figures #12, #14');
    expect(shared.edit[0]).not.toContain("tx.set('#12'");
  });

  test('5B-8: ordinary repeat copies direct edits to a valid template or constant override', async () => {
    const rDocs: Dto[] = [
      { id: '#43', type: 'code_model', name: 'original' },
      { id: '#40', type: 'group', name: 'row', page: '#1' },
      { id: '#40/~0', type: 'group', page: '#1', owners: [{ kind: 'item', of: '#40', derived: false, item: '#40/~0', key: '0' }] },
      { id: '#40/~0/41', type: 'rect', name: 'cell', page: '#1',
        owners: [{ kind: 'item', of: '#40', derived: false, item: '#40/~0', key: '0', template: '#41' }],
        leaves: { 'transform2d.x': b('#40.repeat.index * 20', 0) } },
      { id: '#40/~0/42/9', type: 'rect', name: 'needle', page: '#1',
        owners: [
          { kind: 'part', of: '#40/~0/42', derived: true, part: '#9', name: 'needle', def: 'std:gauge' },
          { kind: 'item', of: '#40', derived: false, item: '#40/~0', key: '0', template: '#42' },
        ] },
      { id: '#40/~0/43', type: 'code_model', name: 'item_model', page: '#1',
        owners: [{ kind: 'item', of: '#40', derived: false, item: '#40/~0', key: '0', template: '#43' }] },
    ];
    const rModels = { '#40/~0/43': { name: 'item_model', status: 'ok', inputs: [], data: {}, sceneItems: 0, source: 'return {};' } };
    const { r } = reads(rDocs, rModels, {});

    const copy = await explain(r, '#40/~0/41');
    expect(copy.kind).toBe('repeat-item');
    expect(copy.owner).toEqual({ id: '#40', type: 'group', name: 'row' });
    expect(copy.item).toEqual({ id: '#40/~0', group: '#40', key: '0', template: '#41', present: true });
    expect(copy.edit[0]).toContain("tx.set('#41', { … })");
    expect(copy.edit[0]).toContain("tx.set('#40/~0/41', { … })");
    expect(copy.edit[1]).toContain("edit template #41 with tx.set('#41'");

    const scope = await explain(r, '#40/~0');
    expect(scope.kind).toBe('repeat-item');
    expect(scope.edit[0]).toContain("tx.set('#40', { … })");
    expect(scope.edit[0]).toContain("tx.delete('#40/~0')");
    expect(scope.edit[0]).not.toContain("tx.set('#40/~0'");

    const nestedPart = await explain(r, '#40/~0/42/9');
    expect(nestedPart.kind).toBe('part');
    expect(nestedPart.edit[0]).toContain("tx.set('#42', { … })");
    expect(nestedPart.edit[0]).toContain(`tx.override('#42', "needle", { … })`);

    const repModel = await explain(r, '#40/~0/43');
    expect(repModel.kind).toBe('code-model');
    expect(repModel.edit[0]).toContain("tx.editModel('#43', old, replacement)");
    expect(repModel.edit[0]).not.toContain("tx.editModel('#40/~0/43'");
  });

  test('5B-9 & 5C-6: mixed-model scenes name all models and missing/get failures preserve engine reasons', async () => {
    const mDocs: Dto[] = [
      { id: '#60/~k/7', type: 'path', name: 'shape', page: '#1', owners: [
        { kind: 'item', of: '#60', derived: false, item: '#60/~k', key: 'k', models: ['#5', '#20'] },
      ] },
      { id: '#61/~k/7', type: 'path', name: 'shape', page: '#1', owners: [
        { kind: 'item', of: '#61', derived: false, item: '#61/~k', key: 'k', model: '#99', models: ['#99'] },
      ] },
    ];
    const deletedReason = 'no node #99: was deleted at version 7';
    const { r } = reads(mDocs, {}, { '': [{ id: '#60/~k', key: 'k', kind: 'path', drag: false }] }, { '#77': 'no node #77: was deleted at version 4' });
    const rWithModelErr: ExplainReads = {
      ...r,
      async get(id) { if (id === '#99') throw new Error(deletedReason); return r.get(id); },
    };

    const mixed = await explain(r, '#60/~k/7');
    expect(mixed.kind).toBe('scene-item');
    expect(mixed.owner).toBeNull();
    expect(mixed.models).toEqual(['#5', '#20']);
    expect(mixed.edit[0]).toContain("iron.explain('#5')");
    expect(mixed.edit[0]).toContain("iron.explain('#20')");

    const goneNode = await explain(rWithModelErr, '#77');
    expect(goneNode.kind).toBe('missing');
    expect(goneNode.reason).toBe('no node #77: was deleted at version 4');
    expect(goneNode.edit[0]).toStartWith('no node #77: was deleted at version 4');

    const badModel = await explain(rWithModelErr, '#61/~k/7');
    expect(badModel.edit.join('\n')).toContain(deletedReason);
  });
});

test('microwatt conversions retain the nonzero inverse and input value', async () => {
  const { r } = reads([{id:'#m',type:'code_model'}, {id:'#e',type:'entity',leaves:{'args.level':c(2)}}],
    {'#m':{inputs:[{name:'power',kind:'source',source:{id:'#e',type:'entity',leaf:'args.level',scale:1e-6},reads:[]}]}}, {});
  const [power] = (await explain(r, '#m')).inputs;
  expect(power.inputValue).toBe('0.000002');
  expect(power.edit).toContain('value / 0.000001');
});

test('repeated kernel and its drawn item both target the use template', async () => {
  const owners: Owner[] = [
    {kind:'part', of:'#4/~0/6', derived:true, part:'#7'},
    {kind:'item', of:'#4', item:'#4/~0', key:'0', derived:false, template:'#6'},
  ];
  const model = '#4/~0/6/7', item = '#4/~0/6/8/~dot';
  const {r} = reads([{id:'#6', type:'use'}, {id:model,type:'code_model',owners},
    {id:item,type:'rect',owners:[{kind:'item', of:'#4/~0/6/8', item, key:'dot', derived:true, model}, ...owners]}],
    {[model]:{inputs:[]}}, {[model]:[{id:item,key:'dot',kind:'rect',drag:false}]});
  for (const id of [model,item]) {
    const e = await explain(r,id);
    expect(e.owner?.id).toBe('#6');
    expect(e.edit[0]).toContain("tx.set('#6'");
    expect(e.edit.join(' ')).not.toContain('editModel');
  }
});
