import { describe, expect, test } from 'bun:test';
import { discovery } from '../src-ui/model/discovery';
import { IRON_D_TS } from '../src-ui/model/code-prompt';
import { makeCodeTools } from '../src-ui/model/code-tools';
import { ui } from '../src-ui/model/scene';
import { render } from '../scripts/generate-sdk-discovery';

const names = discovery.capabilities();
const kinds = [...new Set([...discovery.describe("SceneItem").matchAll(/\| \{ kind: '(\w+)'/g)].map((m) => m[1]))];

describe('iron discovery', () => {
  test('a member carries the doc comment written above it, not the next one', () => {
    expect(discovery.describe('tx.createOverrides')).toStartWith('/** A record of manual adjustments');
    expect(discovery.describe('tx.createParam')).not.toContain('A record of manual adjustments');
    expect(discovery.describe('tx.createNode')).toStartWith('// Primitives (rect, ellipse');
    expect(discovery.describe('tx.camera')).not.toContain('Primitives');
    expect(discovery.describe('ui.labels')).toStartWith('/** Text items that overlap neither');
  });

  test('comments before the first member stay with the owner', () => {
    expect(discovery.describe('tx.createComposition')).toStartWith('createComposition(');
    expect(discovery.describe('Tx')).toContain('Creation is write-once');
  });

  test('a member keeps its continuation lines and trailing comment, dedented', () => {
    expect(discovery.describe('iron.query')).toStartWith('query(q: {');
    expect(discovery.describe('iron.query')).toContain("code models' scene items");
    expect(discovery.describe('iron.log')).toContain('console.log works too');
  });

  test('nested members are entries too', () => {
    expect(names).toContain('iron.library');
    expect(discovery.describe('iron.library.list')).toStartWith('list(): Promise<');
    expect(discovery.describe('iron.library.describe')).toContain('kernel source');
  });

  test('ui.<kind> exists for every SceneItem kind, with its own signature and fields', () => {
    expect(kinds).toContain('mesh3d');
    for (const kind of kinds) {
      const text = discovery.describe(`ui.${kind}`);
      expect(text).toStartWith(`${kind}(p: Omit<Extract<SceneItem, { kind: '${kind}' }>, 'kind'>): SceneItem;`);
      expect(text).toContain(`kind: '${kind}'`);
      for (const other of kinds.filter((k) => k !== kind)) expect(text).not.toContain(`kind: '${other}'`);
    }
    const mesh = discovery.describe('ui.mesh3d');
    expect(mesh).toContain("shape: 'box'");
    expect(mesh).toContain('glass: smooth and see-through');
    expect(discovery.describe('ui.path').match(/\| \{ kind: 'path'/g)).toHaveLength(2);
    expect(discovery.search('mesh3d')).toContain('ui.mesh3d');
  });

  test('every runtime ui helper is documented', () => {
    for (const key of Object.keys(ui)) expect(names).toContain(`ui.${key}`);
  });

  test('every documented iron member exists at runtime', async () => {
    const tools = makeCodeTools({
      command: async () => ({ nodes: [] }), subscribe: () => () => {}, selection: () => [], undo: () => {},
      picture: async () => { throw new Error('no picture'); },
    } as any);
    const r = await tools.run('return Object.keys(iron)');
    expect(r.ok).toBe(true);
    const runtime = new Set(r.returned as string[]);
    for (const name of names.filter((n) => /^iron\.\w+$/.test(n))) expect(runtime).toContain(name.slice(5));
  });

  test('the generated spans match IRON_D_TS (bun scripts/generate-sdk-discovery.ts)', async () => {
    expect(await Bun.file(new URL('../src-ui/model/discovery.generated.ts', import.meta.url)).text()).toBe(render());
  });

  test('a top-level declaration carries the comment directly above it and its trailing block', () => {
    expect(discovery.describe('LayoutItem')).toStartWith('// Per-element CSS/SVG properties');
    expect(discovery.describe('Justify')).not.toContain('Per-element');
    expect(discovery.describe('Interactive')).toContain('Every item needs a key that is stable');
    expect(discovery.describe('iron')).toStartWith('declare const iron: {');
    expect(discovery.describe('SceneItem')).toStartWith('type SceneItem =');
  });

  test('overloads share one entry', () => {
    const preview = discovery.describe('tx.preview');
    expect(preview).toStartWith('/** Look before you commit');
    expect(preview.match(/^preview\(/gm)).toHaveLength(2);
    expect(discovery.describe('tx.commit')).toStartWith('/** Applies everything atomically');
  });

  test('unknown names point at matches', () => {
    expect(discovery.describe('mesh3d')).toStartWith('Unknown SDK entry: mesh3d. Matches: ');
    expect(discovery.describe('mesh3d')).toContain('ui.mesh3d');
    expect(discovery.describe('nonesuch-xyz')).toEndWith('Matches: none');
  });
});
