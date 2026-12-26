import { describe, expect, test } from 'bun:test';
import { createDiscovery, discovery, sdkSourceHash as runtimeSourceHash } from '../src-ui/model/discovery';
import { IRON_D_TS } from '../src-ui/model/code-prompt';
import { LIVE_MODELS } from '../src-ui/model/live-prompt';
import { SDK_ENTRIES, SDK_SOURCE_HASH } from '../src-ui/model/discovery.generated';
import { makeCodeTools } from '../src-ui/model/code-tools';
import { ui } from '../src-ui/model/scene';
import { render, sdkEntries, sdkSourceHash } from '../scripts/generate-sdk-discovery';

const names = discovery.capabilities();
const kinds = [...new Set([...discovery.describe("SceneItem").matchAll(/\| \{ kind: '(\w+)'/g)].map((m) => m[1]))];
const fromSource = (source: string) =>
  createDiscovery(source, Object.fromEntries(sdkEntries(source)), sdkSourceHash(source), '');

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
      command: async () => ({ nodes: [] }), subscribe: () => () => {}, selection: () => [],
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

  test('the text is the same whoever builds it: ASCII, where it is a String.raw (Bun escapes the rest)', () => {
    expect(LIVE_MODELS).toMatch(/^[\x00-\x7f]*$/);
  });

  test('a top-level declaration carries the comment directly above it and its trailing block', () => {
    expect(discovery.describe('LayoutItem')).toStartWith('// Per-element CSS/SVG properties');
    expect(discovery.describe('Justify')).not.toContain('Per-element');
    expect(discovery.describe('Interactive')).toContain('Every item needs a key that never changes');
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

  test('capture documentation belongs to CaptureFrame and CapturePixels, not Box', () => {
    const box = discovery.describe('Box');
    expect(box).toBe('type Box = [number, number, number, number];');
    expect(box).not.toContain('pixel');
    expect(box).not.toContain('Flattened PNG');
    expect(box).not.toContain('Uniform');

    const frame = discovery.describe('CaptureFrame');
    expect(frame).toStartWith("/** How a capture's pixels map to its composition.");
    expect(frame).toContain('type CaptureFrame = CaptureFrame2d | CaptureFrame3d;');
    expect(frame).toContain('origin + pixel / density');
    expect(frame).toContain('iron.pick');
    expect(discovery.describe('CaptureFrame3d')).not.toContain("How a capture's pixels map");

    const pixels = discovery.describe('CapturePixels');
    expect(pixels).toStartWith('/** Flattened PNG RGB at top left');
    expect(pixels).toContain('interface CapturePixels');
    expect(pixels).toContain('differsBounds: Box | null;');

    expect(discovery.search('pixel corner')).toContain('CaptureFrame');
    expect(discovery.search('pixel corner')).not.toContain('Box');
    expect(discovery.search('flattened png')).toContain('CapturePixels');
    expect(discovery.search('flattened png')).not.toContain('Box');
  });

  test('equal-length declaration edits invalidate generated spans', () => {
    expect(sdkSourceHash(IRON_D_TS)).toBe(runtimeSourceHash(IRON_D_TS));
    expect(SDK_SOURCE_HASH).toBe(sdkSourceHash(IRON_D_TS));

    const idx = IRON_D_TS.indexOf('help(): string;');
    expect(idx).toBeGreaterThan(0);
    const sameLength = IRON_D_TS.slice(0, idx) + 'HELP(): string;' + IRON_D_TS.slice(idx + 'help(): string;'.length);
    expect(sameLength.length).toBe(IRON_D_TS.length);
    expect(sdkSourceHash(sameLength)).not.toBe(SDK_SOURCE_HASH);
    expect(() => createDiscovery(sameLength, SDK_ENTRIES, SDK_SOURCE_HASH)).toThrow('IRON_D_TS changed');
  });

  test('empty types and unnamed signatures do not crash extraction', () => {
    expect(sdkEntries('').size).toBe(0);

    const emptyAll = fromSource(`
declare const iron: {};
interface Tx {}
declare const ui: {};
type SceneItem = never;
interface Empty {}
`);
    expect(emptyAll.describe('iron')).toBe('declare const iron: {};');
    expect(emptyAll.describe('Tx')).toBe('interface Tx {}');
    expect(emptyAll.describe('ui')).toBe('declare const ui: {};');
    expect(emptyAll.describe('Empty')).toBe('interface Empty {}');

    const nestedEmpty = fromSource(`
declare const iron: {
  empty: {};
  [k: string]: unknown;
  sub: {
    ok(): void;
  };
};
`);
    expect(nestedEmpty.describe('iron.empty')).toBe('empty: {};');
    expect(nestedEmpty.describe('iron.sub.ok')).toBe('ok(): void;');
  });

  test('union formatting variations slice SceneItem variants cleanly', () => {
    const uiBlock = `
declare const ui: {
  circle(p: Omit<Extract<SceneItem, { kind: 'circle' }>, 'kind'>): SceneItem;
};
interface Paint { fill?: string }
`;

    // No leading '|' on the first variant.
    const noLeadingPipe = fromSource(`
type SceneItem =
  { kind: 'circle'; cx: number } & Paint
  | { kind: 'rect'; x: number } & Paint;
${uiBlock}`);
    expect(noLeadingPipe.describe('ui.circle')).toBe(
      "circle(p: Omit<Extract<SceneItem, { kind: 'circle' }>, 'kind'>): SceneItem;\n{ kind: 'circle'; cx: number } & Paint",
    );
    expect(noLeadingPipe.describe('ui.circle')).not.toContain('=');
    expect(noLeadingPipe.describe('ui.rect')).toContain("| { kind: 'rect'; x: number } & Paint;");

    // Single-line union (no leading '|' and mid-line '|').
    const singleLine = fromSource(`
type SceneItem = { kind: 'circle'; cx: number } | { kind: 'rect'; x: number };
${uiBlock}`);
    expect(singleLine.describe('ui.circle')).toBe(
      "circle(p: Omit<Extract<SceneItem, { kind: 'circle' }>, 'kind'>): SceneItem;\n{ kind: 'circle'; cx: number }",
    );
    expect(singleLine.describe('ui.rect')).toBe(
      "rect(p: Omit<Extract<SceneItem, { kind: 'rect' }>, 'kind'>): SceneItem;\n{ kind: 'rect'; x: number };",
    );

    // Trailing '|' at line end with doc comment on the following variant.
    const trailingPipe = fromSource(`
type SceneItem =
  { kind: 'circle'; cx: number } |
  // a box
  { kind: 'rect'; x: number };
${uiBlock}`);
    expect(trailingPipe.describe('ui.circle')).toBe(
      "circle(p: Omit<Extract<SceneItem, { kind: 'circle' }>, 'kind'>): SceneItem;\n{ kind: 'circle'; cx: number }",
    );
    expect(trailingPipe.describe('ui.rect')).toBe(
      "rect(p: Omit<Extract<SceneItem, { kind: 'rect' }>, 'kind'>): SceneItem;\n// a box\n{ kind: 'rect'; x: number };",
    );

    // Single-variant non-union SceneItem.
    const singleVariant = fromSource(`
type SceneItem = { kind: 'circle'; cx: number };
${uiBlock}`);
    expect(singleVariant.describe('ui.circle')).toBe(
      "circle(p: Omit<Extract<SceneItem, { kind: 'circle' }>, 'kind'>): SceneItem;\n{ kind: 'circle'; cx: number };",
    );

    // Parenthesized and reordered intersection variants, plus leading doc above first variant.
    const complexUnion = fromSource(`
type SceneItem =
  // dot
  | (Paint & { kind: 'circle'; cx: number })
  // box
  | ({ kind: 'rect'; x: number } & Paint);
${uiBlock}`);
    expect(complexUnion.describe('ui.circle')).toContain('// dot');
    expect(complexUnion.describe('ui.circle')).toContain("(Paint & { kind: 'circle'; cx: number })");
    expect(complexUnion.describe('ui.rect')).toContain('// box');
    expect(complexUnion.describe('ui.rect')).toContain("({ kind: 'rect'; x: number } & Paint);");
  });
});
