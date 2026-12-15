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

/** Deterministic content digest so equal-length edits to IRON_D_TS invalidate generated spans. */
import { sdkSourceHash } from '../src-ui/model/sdk-hash';
export { sdkSourceHash };

export function sdkEntries(text = IRON_D_TS): Map<string, (string | Span)[]> {
  const sf = ts.createSourceFile('iron.d.ts', text, ts.ScriptTarget.Latest, true);
  const lineStart = (pos: number) => (pos === 0 ? 0 : text.lastIndexOf('\n', pos - 1) + 1);
  const col = (pos: number) => pos - lineStart(pos);
  const indent = (pos: number) => text.slice(lineStart(pos), pos).match(/^ */)?.[0].length ?? 0;
  const blank = (from: number, to: number) => /\n[ \t]*\n/.test(text.slice(from, to));
  const entries = new Map<string, (string | Span)[]>();
  const span = (start: number, end: number): Span => (indent(start) ? [start, end, indent(start)] : [start, end]);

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

  function leadingDocStart(from: number, targetStart: number): number {
    const leading = ts.getLeadingCommentRanges(text, from) ?? [];
    let doc = leading.length;
    while (doc > 0 && !blank(leading[doc - 1].end, doc === leading.length ? targetStart : leading[doc].pos)) doc--;
    return doc < leading.length ? leading[doc].pos : targetStart;
  }

  function members(owner: string, list: ts.NodeArray<ts.TypeElement>) {
    if (!list.length) return;
    const items = widen(list.map((m) => ({ name: m.name ? `${owner}.${m.name.getText(sf)}` : '', start: m.getStart(sf), end: m.end, node: m })));
    items[0].start = items[0].node.getStart(sf); // comments above the first member are the owner's
    for (const item of items) {
      if (!item.name) continue;
      const same = entries.get(item.name)?.[0] as Span | undefined; // an overload extends the previous signature
      entries.set(item.name, [span(same?.[0] ?? item.start, item.end)]);
      const type = ts.isPropertySignature(item.node) ? item.node.type : undefined;
      if (type && ts.isTypeLiteralNode(type)) members(item.name, type.members);
    }
  }

  const membersOf = (node: ts.Node | undefined): ts.NodeArray<ts.TypeElement> | undefined => {
    const target = node && ts.isVariableStatement(node) ? node.declarationList.declarations[0]?.type
      : node && ts.isTypeAliasDeclaration(node) ? node.type : node;
    return target && (ts.isTypeLiteralNode(target) || ts.isInterfaceDeclaration(target)) ? target.members : undefined;
  };

  const name = (s: ts.Statement) =>
    ts.isVariableStatement(s) ? (s.declarationList.declarations[0]?.name.getText(sf) ?? '')
      : ts.isInterfaceDeclaration(s) || ts.isTypeAliasDeclaration(s) ? s.name.text : '';
  const top = widen(sf.statements.map((s) => ({ name: name(s), start: s.getStart(sf), end: s.end, node: s })));
  for (const { name, start, end, node } of top) {
    if (!name) continue;
    entries.set(name, [span(start, end)]);
    if (!['iron', 'Tx', 'ui'].includes(name)) continue;
    const body = membersOf(node);
    if (body) members(name.toLowerCase(), body);
  }

  // ui.<kind>: ui.circle's signature with the kind swapped in, then that kind's SceneItem variant(s).
  const sceneItem = top.find((t) => t.name === 'SceneItem');
  const uiMembers = membersOf(top.find((t) => t.name === 'ui')?.node);
  const signature = uiMembers?.find((m) => m.name?.getText(sf) === 'circle')?.getText(sf);
  if (sceneItem && ts.isTypeAliasDeclaration(sceneItem.node) && signature) {
    let sceneType: ts.TypeNode = sceneItem.node.type;
    while (ts.isParenthesizedTypeNode(sceneType)) sceneType = sceneType.type;
    const rawTypes = ts.isUnionTypeNode(sceneType) ? sceneType.types : [sceneType];

    const variantKind = (node: ts.TypeNode): string => {
      while (ts.isParenthesizedTypeNode(node)) node = node.type;
      const parts = ts.isIntersectionTypeNode(node) ? node.types : [node];
      for (let part of parts) {
        while (ts.isParenthesizedTypeNode(part)) part = part.type;
        if (!ts.isTypeLiteralNode(part)) continue;
        const kind = part.members.find((m) => m.name?.getText(sf) === 'kind');
        const value = kind && ts.isPropertySignature(kind) && kind.type && ts.isLiteralTypeNode(kind.type) ? kind.type.literal : undefined;
        if (value && ts.isStringLiteral(value)) return value.text;
      }
      return '';
    };

    const variantStart = (v: ts.TypeNode) => {
      const start = v.getStart(sf);
      const pipe = v.pos > 0 && text[v.pos - 1] === '|' ? v.pos - 1 : -1;
      if (pipe >= 0 && text.slice(lineStart(pipe), pipe).trim() === '' && !text.slice(pipe + 1, start).includes('\n')) return pipe;
      return leadingDocStart(v.pos, start);
    };

    const variants = widen(rawTypes.map((v) => ({ name: variantKind(v), start: variantStart(v), end: v.end, node: v })));
    if (variants.length) {
      variants[0].start = leadingDocStart(sceneType.pos, variants[0].start);
      variants[variants.length - 1].end = sceneItem.end;
    }
    for (const kind of new Set(variants.map((v) => v.name).filter(Boolean)))
      entries.set(`ui.${kind}`, [signature.replaceAll('circle', kind), ...variants.filter((v) => v.name === kind).map((v) => span(v.start, v.end))]);
  }
  return entries;
}

export function render(entries?: Map<string, (string | Span)[]>, text = IRON_D_TS): string {
  const map = entries ?? sdkEntries(text);
  // The implementation imports these same SDK contracts as types. They
  // disappear from the runtime bundle and cannot drift from discovery.
  const contracts = new Set(['Vec3', 'CameraView', 'MeshInfo', 'MeshHit', 'Visibility', 'ModelInput', 'NodeOwner']);
  const file = ts.createSourceFile('iron.d.ts', text, ts.ScriptTarget.Latest, true);
  const types = file.statements.filter(node =>
    (ts.isTypeAliasDeclaration(node) || ts.isInterfaceDeclaration(node)) && contracts.has(node.name.text)
  ).map(node => 'export ' + node.getText(file)).join('\n');
  const lines = [...map].map(([name, parts]) => `  ${JSON.stringify(name)}: ${JSON.stringify(parts)},`);
  return `// Generated by scripts/generate-sdk-discovery.ts from IRON_D_TS (code-prompt.ts). Do not edit.
// Regenerate with: bun scripts/generate-sdk-discovery.ts
/** Each SDK entry's text: literal strings and [start, end, indent?] spans of IRON_D_TS. */
export const SDK_ENTRIES: Record<string, (string | [number, number, number?])[]> = {
${lines.join('\n')}
};
export const SDK_SOURCE_HASH = ${JSON.stringify(sdkSourceHash(text))};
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
