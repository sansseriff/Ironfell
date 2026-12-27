/**
 * What the document's programs draw, read from a page: each shape with the leaves it is
 * drawn from. A shape is a node of its own kind (plans/specs/one-graph.md, OG-11), at its
 * item's id and that kind's node in the program's group. Reads only.
 */
import LEAVES from "../../../../core/iron_document/src/drawn.json";

/** `about` holds what is not drawn: `key`, `name`, `meta`, `drag`. */
export type Shape = { composition: string; model: string | null; key: string; kind: string; about: Record<string, any>; leaves: Record<string, any> };

/** Page JS: `await shapesOf(await iron.sceneItems())`, a `Shape` for each. */
export const SHAPES_JS = String.raw`
async function shapesOf(items) {
  const nodes = [], shapes = items.map((i) => ({ composition: i.composition, model: i.model, key: i.key, kind: i.kind, about: {}, leaves: {} }));
  if (!items.length) return shapes;
  const kinds = {};
  for (const g of new Set(items.map((i) => i.group))) kinds[g] = (await window.__iron.code.tree(g, { depth: 1 })).children.map((c) => c.id.replace('#', ''));
  items.forEach((i, at) => { for (const k of kinds[i.group]) nodes.push([at, i.id + '/' + k]); });
  const read = (ids, leaf) => window.__iron.command({ op: 'leaf_json', nodes: ids, leaf });
  const about = await read(items.map((i) => i.id), 'item.value');
  items.forEach((i, at) => { shapes[at].about = about[i.id] ?? {}; });
  for (const leaf of ${JSON.stringify([...new Set(Object.values(LEAVES).flat())])}) {
    const got = await read(nodes.map((n) => n[1]), leaf);
    for (const [at, id] of nodes) if (got[id] !== undefined && got[id] !== null) shapes[at].leaves[leaf] = got[id];
  }
  return shapes;
}
`;
