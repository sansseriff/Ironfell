import { describe, expect, test } from 'bun:test';
import { formatValue, formulaRefs, outline, type OutlineNode, type OutlineReadOptions, type OutlineReads, type OutlineTree } from '../src-ui/model/outline';
import { makeCodeTools } from '../src-ui/model/code-tools';

type Leaf = { authored: unknown; resolved: unknown };
interface Dto {
  id: string; type: string; name?: string; parent: string | null; page?: string; def?: string; entity?: string;
  leaves?: Record<string, Leaf>; derived?: boolean;
}
const c = (v: unknown): Leaf => ({ authored: v, resolved: v });
const b = (bind: string, resolved: unknown): Leaf => ({ authored: { bind }, resolved });

/** Leaves a read reports (agent_api::Leaves): all, or named facets/fields, `-name` leaving one out. */
function pick(leaves: Record<string, Leaf>, want: boolean | string[] | undefined) {
  if (!want) return {};
  if (want === true) return leaves;
  const hit = (n: string, k: string) => k === n || k.startsWith(`${n}.`);
  const pos = want.filter((n) => !n.startsWith('-')), neg = want.filter((n) => n.startsWith('-')).map((n) => n.slice(1));
  return Object.fromEntries(Object.entries(leaves).filter(([k]) => (!pos.length || pos.some((n) => hit(n, k))) && !neg.some((n) => hit(n, k))));
}

/** A document's scoped reads, as `iron.tree` answers them (agent_api::agent_tree). */
function reads(dtos: Dto[], extra: Partial<OutlineReads> = {}) {
  const by = new Map(dtos.map((d) => [d.id, d]));
  const calls: { scope?: string; o: OutlineReadOptions }[] = [];
  const kids = (id: string, derived: boolean) => dtos.filter((d) => d.parent === id && (derived || !d.derived));
  async function tree(scope?: string, o: OutlineReadOptions = {}): Promise<OutlineTree> {
    calls.push({ scope, o });
    if (scope && !by.has(scope)) throw new Error(`no node ${scope}`);
    const all = new Map<string, OutlineNode>();
    const nodes: OutlineNode[] = [];
    let total = 0;
    const stack: [Dto, number][] = (scope ? [by.get(scope)!] : dtos.filter((d) => !d.parent)).reverse().map((d) => [d, 0]);
    while (stack.length) {
      const [d, depth] = stack.pop()!;
      const goIn = o.depth === undefined || depth < o.depth;
      const shown = kids(d.id, !!o.includeDerived);
      total++;
      if (nodes.length < (o.limit ?? 500)) {
        const ids = goIn ? shown.map((k) => k.id) : null;
        const n: OutlineNode = {
          id: d.id, type: d.type, name: d.name ?? '', page: d.page ?? null, def: d.def, entity: d.entity,
          childCount: kids(d.id, false).length, derivedCount: dtos.filter((k) => k.parent === d.id && k.derived).length,
          bounds: null, leaves: pick(d.leaves ?? {}, o.leaves),
          get children() { return (ids ?? []).flatMap((i) => all.get(i) ?? []); },
        };
        all.set(d.id, n);
        nodes.push(n);
      }
      if (goIn) for (const k of [...shown].reverse()) stack.push([k, depth + 1]);
    }
    const tops = nodes.filter((n) => !dtos.find((d) => d.id === n.id)?.parent || !all.has(dtos.find((d) => d.id === n.id)!.parent!)).map((n) => n.id);
    const top: OutlineNode = (scope && all.get(scope)) || {
      id: '', type: 'document', name: '', page: null, childCount: tops.length, derivedCount: 0, bounds: null, leaves: {},
      get children() { return tops.map((t) => all.get(t)!); },
    };
    return Object.assign(top, { truncated: total > nodes.length, total, nodes, version: 42 });
  }
  return { iron: { tree, ...extra } as OutlineReads, calls };
}

const page: Dto[] = [
  { id: '#p', type: 'composition', name: 'Main', parent: null, page: '#p', leaves: { 'composition.dims': c('2d') } },
  { id: '#g', type: 'group', name: 'panel', parent: '#p', page: '#p', leaves: { 'layout.mode': c('stack_y'), 'layout.gap': c(16) } },
  { id: '#r', type: 'rect', name: 'bar', parent: '#g', page: '#p', leaves: { 'fill.color': c([1, 0, 0, 1]), 'size.w': b('#s.let.value * 2', 240.123456) } },
  { id: '#t', type: 'text', name: 'label', parent: '#g', page: '#p', leaves: { content: b("fmt(get(#m.query.value, 'data', record()).peak) + ' #ffffff'", '3.2 V') } },
  { id: '#s', type: 'let', name: 'speed', parent: null, page: undefined, leaves: { 'let.value': c(120) } },
  { id: '#m', type: 'code_model', name: 'sim', parent: '#q', page: '#q', leaves: {} },
  { id: '#q', type: 'composition', name: 'Lab', parent: null, page: '#q' },
];

describe('iron.view outline', () => {
  test('tags a scope by id with live values and bindings', async () => {
    const { iron } = reads(page);
    const out = await outline(iron, '#p');
    expect(out.text.split('\n').slice(0, 8)).toEqual([
      '<!-- iron.view #p v42: 4 nodes, depth 3; read-only, write with tx.* by id -->',
      '<composition #p name="Main" composition.dims="2d">',
      '  <group #g name="panel" layout.mode="stack_y" layout.gap=16>',
      '    <rect #r name="bar" fill.color="#ff0000" size.w={#s.let.value * 2 ⇒ 240.1235} />',
      `    <text #t name="label" content={fmt(get(#m.query.value, 'data', record()).peak) + ' #ffffff' ⇒ "3.2 V"} />`,
      '  </group>',
      '</composition>',
      '<!-- read from outside this view:',
    ]);
    expect(out).toMatchObject({ root: '#p', version: 42, shown: 4, total: 4, truncated: false });
    expect(String(out)).toBe(out.text);
  });

  test('lists what bindings read outside the scope, with type and page', async () => {
    const { iron } = reads(page);
    const out = await outline(iron, '#g');
    expect(out.refs).toEqual([
      { id: '#s', type: 'let', name: 'speed', page: null, from: ['#r'] },
      { id: '#m', type: 'code_model', name: 'sim', page: '#q', from: ['#t'] },
    ]);
    expect(out.text).toContain('  #m code_model "sim" on #q <- #t');
    // A hex colour in a string literal is not a reference.
    expect(out.text).not.toContain('#ffffff code');
  });

  test('stays inside its bounds and says how to read what it left out', async () => {
    const { iron, calls } = reads(page);
    const shallow = await outline(iron, '#p', { depth: 1 });
    expect(calls[0].o).toMatchObject({ depth: 1, limit: 200, includeDerived: false, leaves: ['-query.value'] });
    expect(shallow.text).toContain(`    <!-- 2 children not read: iron.view('#g') -->`);
    expect(shallow.text).not.toContain('<rect');

    const cut = await outline(reads(page).iron, '#p', { limit: 3, maxRefs: 0 });
    expect(cut.truncated).toBe(true);
    expect(cut.text).toContain('<!-- truncated: 3 of 4 nodes; narrow the scope or pass { limit } -->');
    expect(cut.text).toContain(`<!-- +1 more children not read: iron.view('#g') -->`);
    expect(cut.refs).toEqual([]);
    expect(cut.text).toContain('<!-- +1 more references not resolved; pass { maxRefs } -->');
  });

  test('reads the document roots when given no scope', async () => {
    const out = await outline(reads(page).iron, null, { depth: 0 });
    expect(out.text.split('\n').filter((l) => l.startsWith('<') && !l.startsWith('<!--'))).toEqual([
      '<composition #p name="Main" composition.dims="2d">',
      '</composition>',
      '<let #s name="speed" let.value=120 />',
      '<composition #q name="Lab">',
      '</composition>',
    ]);
  });

  test('a placed component shows its definition, set inputs and both kinds of override', async () => {
    const doc: Dto[] = [
      { id: '#p', type: 'composition', parent: null, page: '#p' },
      { id: '#u', type: 'use', name: 'chart', parent: '#p', page: '#p', def: 'std:plot', entity: '#e', leaves: { x: c(40) } },
      // A template part's leaf: on the use. Its value is 0, so the read leaves it out as a default.
      { id: '#o1', type: 'override', parent: '#u', page: '#p', leaves: { 'override.target': c('#d/7'), 'override.leaf': c('stroke.width') } },
      { id: '#u/7', type: 'path', name: 'line', parent: '#u', page: '#p', derived: true },
      { id: '#e', type: 'entity', parent: '#lib', leaves: { 'args.title': c('Bode'), 'args.level': b('#s.let.value', 120) } },
      // A child part's input: on the entity.
      { id: '#o2', type: 'override', parent: '#e', leaves: { 'override.target': c('#d/3'), 'override.leaf': c('args.label'), 'override.value': c('gain') } },
      { id: '#d/7', type: 'path', name: 'trace', parent: null },
      { id: '#d/3', type: 'entity', name: 'legend', parent: null },
      { id: '#s', type: 'let', name: 'speed', parent: null, leaves: { 'let.value': c(120) } },
    ];
    const { iron, calls } = reads(doc);
    const out = await outline(iron, '#p');
    expect(out.text).toContain([
      '  <use #u name="chart" of="std:plot" x=40 entity=#e args.title="Bode" args.level={#s.let.value ⇒ 120}>',
      '    <override #o1 part=#d/7("trace") stroke.width=0 />',
      '    <override #o2 part=#d/3("legend") args.label="gain" />',
      `    <!-- +1 derived: iron.view('#u', { derived: true }) -->`,
      '  </use>',
    ].join('\n'));
    expect(calls.find((x) => x.scope === '#e')?.o.leaves).toEqual(['args', 'override.target', 'override.leaf', 'override.value']);
    expect(out.refs.map((r) => r.id).sort()).toEqual(['#d/3', '#d/7', '#s']);

    const derived = await outline(reads(doc).iron, '#u', { derived: true });
    expect(derived.text).toContain('  <path #u/7 name="line" />');
    expect(derived.text).not.toContain('derived:');
  });

  test('a code model shows its status and data keys; a scene group its items by stable id', async () => {
    const doc: Dto[] = [
      { id: '#p', type: 'composition', parent: null, page: '#p' },
      { id: '#m', type: 'code_model', name: 'sim', parent: '#p', page: '#p', leaves: { 'query.source': c('export function run() {\n  return {};\n}'), 'query.input': b('record(k: #s.let.value)', { k: 2 }) } },
      { id: '#g', type: 'group', name: 'scene', parent: '#p', page: '#p', leaves: { 'repeat.each': b("get(#m.query.value, 'scene', list())", []) } },
      { id: '#g1', type: 'path', name: 'shape', parent: '#g', page: '#p' },
      { id: '#s', type: 'let', name: 'k', parent: '#p', page: '#p', leaves: { 'let.value': c(2) } },
    ];
    const items = ['a', 'b', 'c'].map((k, i) => ({ id: `#g/~${k}`, key: k, kind: 'rect', bounds: [i * 10, 0, i * 10 + 8.4, 8], drag: k === 'a' }));
    const { iron } = reads(doc, {
      get: async () => ({ status: 'ok', data: { peak: 3, trace: [1, 2] }, sceneItems: 3 }),
      sceneItems: async (m) => (m === '#m' ? items : []),
    });
    const out = await outline(iron, '#p', { sceneLimit: 2 });
    expect(out.text).toContain('  <code_model #m name="sim" query.source=⟨3 lines⟩ query.input={record(k: #s.let.value) ⇒ {k: 2}} status="ok" data-keys=["peak", "trace"] scene-items=3 />');
    expect(out.text).toContain([
      '  <group #g name="scene" scene-of=#m("sim")>',
      '    <item #g/~a key="a" kind="rect" bounds=[0, 0, 8, 8] drag />',
      '    <item #g/~b key="b" kind="rect" bounds=[10, 0, 18, 8] />',
      `    <!-- +1 more items: iron.sceneItems('#m') -->`,
      '  </group>',
    ].join('\n'));
    // The repeat template is not what the scene shows.
    expect(out.text).not.toContain('#g1');
    expect(out.refs).toEqual([]);

    const none = await outline(iron, '#p', { maxModels: 0 });
    expect(none.text).not.toContain('status=');
  });

  test('works on the SDK tree read (code-tools TreeNode over doc_tree)', async () => {
    const answer = {
      version: 7, truncated: false, total: 2,
      nodes: [
        { id: '#p', type: 'composition', name: 'Main', parent: null, page: '#p', children: ['#r'], childCount: 1, derivedCount: 0 },
        { id: '#r', type: 'rect', parent: '#p', page: '#p', childCount: 0, derivedCount: 0, leaves: { 'size.w': { authored: { bind: '#s.let.value' }, resolved: 3 } } },
      ],
    };
    const asked: unknown[] = [];
    const tools = makeCodeTools({
      call: async (fn: string, args: unknown[]) => {
        asked.push([fn, JSON.parse(String(args[0]))]);
        const q = JSON.parse(String(args[0]));
        if (q.scope === '#s') return { version: 7, truncated: false, total: 1, nodes: [{ id: '#s', type: 'let', name: 'speed', parent: null, childCount: 0, derivedCount: 0 }] };
        return answer;
      },
      subscribe: () => () => {}, picture: async () => { throw new Error('no picture'); }, selection: () => [], undo: () => {},
    });
    const out = await outline(tools, '#p');
    expect(asked[0]).toEqual(['doc_tree', { scope: '#p', depth: 3, limit: 200, includeDerived: false, includeBounds: false, leaves: ['-query.value'] }]);
    expect(out.text).toContain('  <rect #r size.w={#s.let.value ⇒ 3} />');
    expect(out.refs).toEqual([{ id: '#s', type: 'let', name: 'speed', page: null, from: ['#r'] }]);
  });
});

describe('outline values', () => {
  test('rounds, cuts and summarises', () => {
    expect(formatValue(1 / 3)).toBe('0.3333');
    expect(formatValue(NaN)).toBe('NaN');
    expect(formatValue([0, 0.5, 1, 0.5], 'stroke.color')).toBe('"#0080ff80"');
    expect(formatValue([1, 2, 3, 4, 5, 6, 7, 8])).toBe('[1, 2, 3, 4, 5, 6, …+2]');
    expect(formatValue({ a: [[1, 2]], 'b-c': { d: 1 } })).toBe('{a: [[…2]], "b-c": {d: 1}}');
    expect(formatValue('x'.repeat(100), '', 20)).toBe(`"${'x'.repeat(18)}…(102)`);
  });

  test('finds node ids in a formula, not in its strings', () => {
    expect(formulaRefs("get(#a_1.query.value, 'scene') + #u/7.size.w + '#fff' + #a_1")).toEqual(['#a_1', '#u/7']);
  });
});
