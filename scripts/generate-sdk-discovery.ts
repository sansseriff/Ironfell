/**
 * Generates src-ui/model/discovery.generated.ts: where each SDK entry lives in IRON_D_TS
 * (code-prompt.ts), found with the TypeScript parser at build time so the app ships no
 * compiler and no declaration text twice. Entries: each top-level declaration; each member
 * of `iron` (nested ones such as `iron.library.list` too), `Tx` and `ui`; and `ui.<kind>`
 * for every SceneItem kind. Each carries the comments that belong to it: those directly
 * above (a member's first comments stay with its owner), on its line, and lines indented
 * past the next sibling or attached below with a blank line after.
 *
 *   bun scripts/generate-sdk-discovery.ts          # write
 *   bun scripts/generate-sdk-discovery.ts --check  # fail if stale (bun run check)
 */
import ts from 'typescript';
import { IRON_D_TS } from '../src-ui/model/code-prompt';

const OUT = new URL('../src-ui/model/discovery.generated.ts', import.meta.url);

/** [start, end) in IRON_D_TS, and the indent to strip from its continuation lines. */
export type Span = [start: number, end: number, indent?: number];
type Item = { name: string; start: number; end: number; node: ts.Node };

export function sdkEntries(text = IRON_D_TS): Map<string, (string | Span)[]> {
  const sf = ts.createSourceFile('iron.d.ts', text, ts.ScriptTarget.Latest, true);
  const col = (pos: number) => pos - text.lastIndexOf('\n', pos - 1) - 1;
  const blank = (from: number, to: number) => /\n[ \t]*\n/.test(text.slice(from, to));
  const entries = new Map<string, (string | Span)[]>();
  const span = (start: number, end: number): Span => (col(start) ? [start, end, col(start)] : [start, end]);

  /** Siblings' spans, each widened by the comments that belong to it. */
  function widen(items: Item[]) {
    items.forEach((item, i) => {
      const next = items[i + 1];
      let end = ts.getTrailingCommentRanges(text, item.end)?.at(-1)?.end ?? item.end;
      const own = ts.getLeadingCommentRanges(text, item.end) ?? [];
      let k = 0;
      while (k < own.length && !blank(end, own[k].pos) && (!next || col(own[k].pos) > col(next.start))) end = own[k++].end;
      let doc = own.length;
      if (next) while (doc > k && !blank(own[doc - 1].end, doc === own.length ? next.start : own[doc].pos)) doc--;
      while (k < doc && !blank(end, own[k].pos)) end = own[k++].end;
      item.end = end;
      if (next && doc < own.length) next.start = own[doc].pos;
    });
    return items;
  }

  function members(owner: string, list: ts.NodeArray<ts.TypeElement>) {
    const items = widen(list.map((m) => ({ name: `${owner}.${m.name!.getText(sf)}`, start: m.getStart(sf), end: m.end, node: m })));
    items[0].start = items[0].node.getStart(sf); // comments above the first member are the owner's
    for (const item of items) {
      const same = entries.get(item.name)?.[0] as Span | undefined; // an overload extends the previous signature
      entries.set(item.name, [span(same?.[0] ?? item.start, item.end)]);
      const type = ts.isPropertySignature(item.node) ? item.node.type : undefined;
      if (type && ts.isTypeLiteralNode(type)) members(item.name, type.members);
    }
  }

  const name = (s: ts.Statement) =>
    ts.isVariableStatement(s) ? s.declarationList.declarations[0].name.getText(sf)
      : ts.isInterfaceDeclaration(s) || ts.isTypeAliasDeclaration(s) ? s.name.text : '';
  const top = widen(sf.statements.map((s) => ({ name: name(s), start: s.getStart(sf), end: s.end, node: s })));
  for (const { name, start, end, node } of top) {
    if (!name) continue;
    entries.set(name, [span(start, end)]);
    if (!['iron', 'Tx', 'ui'].includes(name)) continue;
    const body = ts.isVariableStatement(node) ? (node.declarationList.declarations[0].type as ts.TypeLiteralNode) : (node as ts.InterfaceDeclaration);
    members(name.toLowerCase(), body.members);
  }

  // ui.<kind>: ui.circle's signature with the kind swapped in, then that kind's SceneItem variant(s).
  const sceneItem = top.find((t) => t.name === 'SceneItem')!;
  const union = (sceneItem.node as ts.TypeAliasDeclaration).type as ts.UnionTypeNode;
  const variants = widen(union.types.map((v) => {
    const literal = ts.isIntersectionTypeNode(v) ? v.types[0] : v;
    const kind = ts.isTypeLiteralNode(literal) ? literal.members.find((m) => m.name?.getText(sf) === 'kind') : undefined;
    const value = kind && ts.isPropertySignature(kind) && kind.type && ts.isLiteralTypeNode(kind.type) ? kind.type.literal : undefined;
    return { name: value && ts.isStringLiteral(value) ? value.text : '', start: v.pos - 1, end: v.end, node: v }; // from its '|'
  }));
  variants.at(-1)!.end = sceneItem.end;
  const ui = (top.find((t) => t.name === 'ui')!.node as ts.VariableStatement).declarationList.declarations[0].type as ts.TypeLiteralNode;
  const signature = ui.members.find((m) => m.name?.getText(sf) === 'circle')!.getText(sf);
  for (const kind of new Set(variants.map((v) => v.name).filter(Boolean)))
    entries.set(`ui.${kind}`, [signature.replaceAll('circle', kind), ...variants.filter((v) => v.name === kind).map((v) => span(v.start, v.end))]);
  return entries;
}

export function render(entries = sdkEntries()): string {
  // The implementation imports these same SDK contracts as types. They
  // disappear from the runtime bundle and cannot drift from discovery.
  const contracts = new Set(['Vec3', 'CameraView', 'MeshInfo', 'MeshHit', 'Visibility', 'ModelInput', 'NodeOwner']);
  const file = ts.createSourceFile('iron.d.ts', IRON_D_TS, ts.ScriptTarget.Latest, true);
  const types = file.statements.filter(node =>
    (ts.isTypeAliasDeclaration(node) || ts.isInterfaceDeclaration(node)) && contracts.has(node.name.text)
  ).map(node => 'export ' + node.getText(file)).join('\n');
  const lines = [...entries].map(([name, parts]) => `  ${JSON.stringify(name)}: ${JSON.stringify(parts)},`);
  return `// Generated by scripts/generate-sdk-discovery.ts from IRON_D_TS (code-prompt.ts). Do not edit.
// Regenerate with: bun scripts/generate-sdk-discovery.ts
/** Each SDK entry's text: literal strings and [start, end, indent?] spans of IRON_D_TS. */
export const SDK_ENTRIES: Record<string, (string | [number, number, number?])[]> = {
${lines.join('\n')}
};
export const SDK_SOURCE_LENGTH = ${IRON_D_TS.length};
${types}
`;
}

if (import.meta.main) {
  const fresh = render();
  if (process.argv.includes('--check')) {
    const current = await Bun.file(OUT).text().catch(() => '');
    if (current !== fresh) {
      console.error('src-ui/model/discovery.generated.ts is stale: run bun scripts/generate-sdk-discovery.ts');
      process.exit(1);
    }
  } else await Bun.write(OUT, fresh);
}
