/**
 * Offline tests for the `.iron.svelte` projection (`project.ts`) and its round trip through the differ
 * (`diff-svelte.ts`): drawn items a person deleted (`repeat.omit`) show, and formulas read placed
 * components' outputs by the instance's and port's names. Run by explicit path (Bun skips dot-dirs):
 *   bun test ./.claude/skills/run-iron/code-bench/vfs/project.test.ts
 */
import { expect, test } from "bun:test";
import { parse } from "svelte/compiler";
import { diffIronSvelte } from "./diff-svelte";
import { projectDocToVfs } from "./project";

// A hand-built document in the saved shape: a `Bank` component with output port "z" (port_spec #F), placed
// as "bulk" and five more ways that must not print as a name (duplicate "dup" x2, the differ's own `page`,
// and `lplane`, which a `$state` param already holds), a code model reading them, and its scene group.
const node = (order: string, parent: string | null, ty: string) => ({ order, parent, ty });
const placed: [string, string, string][] = [["#U", "#E", "bulk"], ["#U2", "#E2", "dup"], ["#U3", "#E3", "dup"], ["#U4", "#E4", "page"], ["#U5", "#E5", "lplane"]];
function fixture(omit: string[]) {
  const nodes: Record<string, ReturnType<typeof node>> = {
    "#1": node("a0", null, "composition"), "#A": node("a1", null, "definition"), "#F": node("a0", "#A", "port_spec"),
    "#L": node("a0", "#1", "let"), "#O": node("b0", "#1", "code_model"), "#P": node("b1", "#1", "group"),
  };
  const facets: Record<string, Record<string, Record<string, unknown>>> = {
    name: { "#1": { text: "main" }, "#A": { text: "Bank" }, "#F": { text: "z" }, "#L": { text: "lplane" }, "#O": { text: "zsum" }, "#P": { text: "zsum scene" } },
    port: { "#F": { dir: { enum: "out" }, datatype: "any", signal: { bind: "0" } } },
    let: { "#L": { value: 35 } },
    query: { "#O": { source: "function run() { return { data: {}, scene: [] }; }", input: { bind:
      "record(bulk: #E/F.port.signal, d2: #E2/F.port.signal, d3: #U3.z, pg: #E4/F.port.signal, lp: #E5/F.port.signal, k: #L.let.value)" } } },
    repeat: { "#P": { each: { bind: "get(#O.query.value, 'scene', list())" }, omit: { list: omit } } },
    instance: {}, args: {},
  };
  const relations: { id: string; from: string; to: string; rel: string }[] = [];
  placed.forEach(([use, ent, name], i) => {
    nodes[use] = node(`a${i + 1}`, "#1", "use");
    nodes[ent] = node(`a${i}`, "#A", "entity");
    facets.name[use] = facets.name[ent] = { text: name };
    facets.instance[ent] = { def: { ref: "#A" } };
    facets.args[ent] = {};
    relations.push({ id: `r${i}`, from: use, to: ent, rel: "figures" });
  });
  // A second reader: "bulk" passes the model's `zmax` on as its own input
  facets.args["#E"] = { C: { bind: "get(get(#O.query.value, 'data', record()), 'zmax', 0)" } };
  return JSON.stringify({ nodes, facets, relations });
}

const project = (omit: string[] = ["c6"]) => projectDocToVfs(fixture(omit), "vfs-svelte");
const main = (omit?: string[]) => project(omit).files.get("main.iron.svelte")!.content;

test("a person's deletions from a model's drawing show beside it, and only when there are some", () => {
  const src = main(["c6", "c7"]);
  const lines = src.split("\n");
  const note = lines.findIndex((l) => l.includes("@iron-omitted"));
  expect(lines[note]).toContain(`<!-- @iron-omitted id=#P keys=["c6","c7"]: deleted by hand from what zsum draws.`);
  expect(lines[note - 1]).toContain(`<CodeModel id="#O"`);
  expect(main([])).not.toContain("@iron-omitted");
});

test("component outputs read by the placed instance's name and the port's name", () => {
  const src = main();
  expect(src).toContain(`bulk: out(bulk, "z")`); // `#E/F.port.signal`: entity -> its use, port_spec #F -> "z"
  expect(src).toContain(`d2: out("#U2", "z")`); // a duplicate name stays an id
  expect(src).toContain(`d3: out("#U3", "z")`); // the `#use.z` form `tx.out` writes
  expect(src).toContain(`pg: out("#U4", "z")`); // `page` is the differ's own local
  expect(src).toContain(`lp: out("#U5", "z")`); // `lplane` is the param's variable
  expect(src).toContain(`k: lplane`);
  expect(src).toContain(`C={out(zsum, "zmax")}`); // a code model by its name
  expect(src).not.toMatch(/out\("#E/);
  parse(src, { modern: true });
});

test("the projection round-trips: no-op diff is 0 ops, an edit lowers names to the same ids", async () => {
  const snap = project();
  const before = snap.files.get("main.iron.svelte")!.content;
  const opts = { compositionId: "#1", compositionName: "main" };
  expect(diffIronSvelte("main.iron.svelte", before, before, snap, "noop", opts).opCount).toBe(0);

  const after = before.replace("k: lplane }", "k: lplane, extra: 1 }");
  const diff = diffIronSvelte("main.iron.svelte", before, after, snap, "edit", opts);
  expect(diff.summary).toEqual(["update inputs #O"]);

  // Run the script against a stub `tx` whose `out` behaves like code-tools.ts: a use's output is `#use.port`,
  // and an entity id (what the old projection printed) is refused.
  const types: Record<string, string> = { "#O": "code_model", "#L": "let" };
  for (const [use, ent] of placed) { types[use] = "use"; types[ent] = "entity"; }
  const calls: unknown[] = [];
  const tx = {
    out: (id: string, port?: string) => {
      if (types[id] === "use") return { formula: `${id}.${port}` };
      if (types[id] === "code_model") return { formula: port ? `get(${id}.data, '${port}')` : `${id}.data` };
      throw new Error(`${id} is a ${types[id]}: out() reads placed components, code models and params`);
    },
    setCodeModel: (id: string, patch: unknown) => calls.push([id, patch]),
    commit: async () => ({ ok: true }),
  };
  const iron = { index: async () => ({ compositions: [{ id: "#1", name: "main", dims: "2d" }] }), tx: async () => tx };
  await new (Object.getPrototypeOf(async () => {}).constructor)("iron", diff.script)(iron);
  expect(calls).toEqual([["#O", { inputs: {
    bulk: { formula: "#U.z" }, d2: { formula: "#U2.z" }, d3: { formula: "#U3.z" }, pg: { formula: "#U4.z" },
    lp: { formula: "#U5.z" }, k: "#L", extra: 1,
  } }]]);
});
