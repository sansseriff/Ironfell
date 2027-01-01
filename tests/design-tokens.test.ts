// Design capabilities in the SDK (code-bench/design-probes): theme tokens an agent
// can list, make and use anywhere a colour goes, a code model that knows the box
// layout gave it, and pictures of the other theme.
import { describe, expect, test } from 'bun:test';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';
import { hexColour, tokensOf } from '../src-ui/model/scene';
import { drawn } from './draw-scene';
import { previewProblems } from '../src-ui/runtime/preview';

const TOKENS = [
  { id: '#7', name: 'brand', light: '#0f766eff', dark: '#5eead4ff' },
  { id: null, name: 'accent', light: '#2a78d6ff', dark: '#3987e5ff' },
  { id: null, name: 'ink-2', light: '#52514eff', dark: '#c3c2b7ff' },
];

function bench(answers: Record<string, any> = {}, ran: any[] = []) {
  const writes: any[] = [];
  const asked: any[] = [];
  const host: CodeHost = {
    view: async () => '<document/>',
    command: (async (command: any) => {
      if (command.op in answers) return answers[command.op];
      switch (command.op) {
        case 'version': return { version: 1, instance: 'i1', scope: 's' };
        case 'tokens': return { dark: true, tokens: TOKENS };
        case 'tx_apply': writes.push(command.request); return { ok: true, version: 2, layout_pages: {}, aliases: {}, models: [] };
        case 'doc_changes': return { since: command.since, version: 2, gap: false, leaves: [], created: [], deleted: [] };
        default: return { version: 1, nodes: [], truncated: false, total: 0 };
      }
    }) as CodeHost['command'],
    subscribe: (_, value) => { value({ done: true, seq: 1, models: ran } as any); return () => {}; },
    picture: async (source, options) => { asked.push(options); return { name: source, mediaType: 'image/png', data: '', node: '#1' } as any; },
    preview: async () => ({ ok: true, version: 1 }),
    selection: () => [],
  };
  return { tools: makeCodeTools(host), writes, asked };
}

describe('theme tokens in the SDK', () => {
  test('iron.tokens lists every token with plain hex and the theme shown', async () => {
    const { tools } = bench();
    const r = await tools.run('return await iron.tokens();') as any;
    expect(r.returned.theme).toBe('dark');
    expect(r.returned.tokens[0]).toEqual({ name: 'brand', light: '#0f766e', dark: '#5eead4', id: '#7' });
    expect(r.returned.tokens.map((t: any) => t.name)).toEqual(['brand', 'accent', 'ink-2']);
  });

  test('text without a fill takes the theme ink; a given fill is kept', async () => {
    const { tools, writes } = bench();
    const r = await tools.run(`
      const tx = await iron.tx();
      tx.createNode('#2', 'text', { name: 'plain', content: 'a' });
      tx.createNode('#2', 'text', { name: 'red', content: 'b', fill: '#e34948' });
      tx.createNode('#2', 'rect', { name: 'box', width: 10, height: 10 });
      return await tx.commit('t');`) as any;
    expect(r.ok).toBe(true);
    const made = (name: string) => writes[0].intents.find((i: any) => i.props?.name === name).props;
    expect(made('plain')['fill.color']).toBe('@ink');
    expect(made('red')['fill.color']).not.toBe('@ink');
    expect(made('box')['fill.color']).toBeUndefined();
  });

  test('a param given to a component of the page is its value, to a library part the param itself, and { bind } is refused', async () => {
    const { tools, writes } = bench();
    const r = await tools.run(`
      const tx = await iron.tx(), heat = tx.createParam('#2', 'heat', 300);
      const Spring = tx.defineComponent('spring', { inputs: { heat: 0 }, kernel: 'defineModel(() => ({}))' });
      tx.place(Spring, '#2', { name: 'by ref', inputs: { heat } });
      tx.place('std:button', '#2', { name: 'by the library', inputs: { target: heat } });
      return await tx.commit('t');`) as any;
    expect(r.ok).toBe(true);
    const made = (name: string) => writes[0].intents.find((i: any) => i.props?.name === name).props, heat = writes[0].intents.find((i: any) => i.props?.name === 'heat').id;
    expect(made('by ref').heat.bind).toBe(heat);
    expect(made('by the library').target.bind).toBe(`${heat}.node`);
    const bad = await tools.run(`const tx = await iron.tx(); tx.place('std:slider', '#2', { inputs: { level: { bind: '1' } } });`) as any;
    expect(bad.ok).toBe(false); expect(JSON.stringify(bad)).toContain('{ bind } is for the properties of a shape');
  });

  test('a page that one program draws out of many params of its own is spoken of, and one put together from parts is not', async () => {
    const names = ['a', 'b', 'c', 'd', 'e', 'f'], inputs = (of: string[]) => of.map((name) => ({ name, source: { type: 'let', id: `#l${name}` } }));
    const said = async (models: any[]) => {
      const ran = models.map((m) => ({ id: m.id, sceneItems: 1, busy: false }));
      const { tools } = bench({ tx_apply: { ok: true, version: 2, layout_pages: {}, aliases: {}, models: models.map((m) => m.id) }, doc_find: { version: 1, nodes: models.map((m) => ({ type: 'code_model', page: '#2', ...m })), truncated: false, total: models.length } }, ran);
      const r = await tools.run(`const tx = await iron.tx(); tx.createParam('#2', 'x', 1); return await tx.commit('t');`) as any;
      expect(r.ok).toBe(true);
      return (r.returned.parts ?? []).map((p: string) => p.split(',')[0]);
    };
    expect(await said([{ id: '#9', name: 'all of it', parent: '#2', inputs: inputs(names) }])).toEqual(['all of it draws its page as one program']);
    expect(await said(names.map((n, i) => ({ id: `#${10 + i}`, name: n, parent: `#g${i}`, inputs: inputs([n]) })))).toEqual([]);
    // What others follow too is the page's own.
    expect(await said([{ id: '#9', name: 'one', parent: '#2', inputs: inputs(names) }, { id: '#8', name: 'two', parent: '#2', inputs: inputs(names) }])).toEqual([]);
  });

  test('tx.token makes or recolours a token, and a token or hex works inside a record input', async () => {
    const { tools, writes } = bench();
    const r = await tools.run(`
      const tx = await iron.tx();
      tx.token('signal', { light: '#b42318', dark: '#f97066' });
      tx.place('std:legend', '#2', { inputs: { entries: [{ label: 'a', color: '@series-1' }, { label: 'b', color: '#e34948' }] } });
      tx.place('std:slider', '#2', { inputs: { color: '@signal' } });
      return await tx.commit('t');`) as any;
    expect(r.ok).toBe(true);
    const intents = writes[0].intents;
    expect(intents[0]).toEqual({ op: 'token', name: 'signal', light: '#b42318', dark: '#f97066' });
    const entries = intents.find((i: any) => i.op === 'place' && i.def === 'std:legend').props.entries.bind;
    expect(entries).toContain("color: @series-1");
    expect(entries).toContain('color: rgb(227, 73, 72)');
    expect(intents.find((i: any) => i.def === 'std:slider').props.color).toBe('@signal');
    const bad = await tools.run(`const tx = await iron.tx(); tx.token('x', { light: '#000000' });`) as any;
    expect(bad.ok).toBe(false);
  });

  test('a code model gets every token and the box layout gives it, through one input', async () => {
    const { tools, writes } = bench();
    await tools.run(`
      const tx = await iron.tx();
      const col = tx.stack('#2', { alignItems: 'stretch', width: 600 });
      tx.createCodeModel(col, { name: 'spark', flexGrow: 1, source: 'function run(i, ui) { return { scene: [] } }' });
      await tx.commit('t');`);
    const intents = writes[0].intents;
    const model = intents.find((i: any) => i.type === 'code_model');
    const scene = intents.find((i: any) => i.type === 'group' && i.props.name === 'spark scene');
    expect(model.props.input.bind).toContain(`_ui: record(tokens: list(list('brand', @brand), list('accent', @accent), list('ink-2', @ink-2)), size: list(${scene.id}.size.w, ${scene.id}.size.h))`);
    expect(scene.props).toMatchObject({ 'size.w': 0, 'size.h': 0, 'layout_item.h': 'fill' });
    const reserved = await tools.run(`const tx = await iron.tx(); tx.createCodeModel('#2', { name: 'm', inputs: { _ui: tx.out('#3') }, source: '' });`) as any;
    expect(reserved.ok).toBe(false);
  });

  test("a scene colour names a token as '@name', in the theme the input carries", () => {
    const tokens = tokensOf([['accent', [0.16470588, 0.47058824, 0.83921569, 1]], ['ink-2', '#c3c2b7']]);
    expect(hexColour('@accent', '#000000ff', tokens)).toBe('#2a78d6ff');
    expect(hexColour('@ink-2', '#000000ff', tokens)).toBe('#c3c2b7ff');
    expect(() => hexColour('@nope', '#000000ff', tokens)).toThrow(/not a theme token.*@accent/);
    const [r] = drawn([{ kind: 'rect', key: 'r', x: 0, y: 0, width: 4, height: 4, fill: '@accent' }], { tokens: [['accent', '#2a78d6']] });
    expect(r['fill.color']).toBe('#2a78d6ff');
  });
});

describe('pictures of the other theme', () => {
  test('iron.capture passes a theme through and refuses another word', async () => {
    const { tools, asked } = bench();
    expect((await tools.run(`await iron.capture('main', { theme: 'dark' });`) as any).ok).toBe(true);
    expect(asked).toEqual([{ theme: 'dark' }]);
    const bad = await tools.run(`await iron.capture('main', { theme: 'sepia' });`) as any;
    expect(bad).toMatchObject({ ok: false, error: "Error: capture: theme is 'light' or 'dark'" });
  });

  test('a preview takes a theme per shot, or for its one composition', () => {
    expect(previewProblems({ intents: '[]', composition: 'main', theme: 'dark' })).toEqual([]);
    expect(previewProblems({ intents: '[]', shots: [{ source: 'main', theme: 'light' }, { source: 'main', theme: 'dark' }] })).toEqual([]);
    expect(previewProblems({ intents: '[]', composition: 'main', theme: 'dim' as any })).toEqual(["theme: pass 'light' or 'dark'"]);
    expect(previewProblems({ intents: '[]', shots: [{ source: 'main', theme: 'dim' as any }] })).toEqual(["shots[0].theme: pass 'light' or 'dark'"]);
  });
});
