/**
 * Bidirectional live Iron document -> Virtual File System projector.
 *
 * Projects a live `iron_document` JSON snapshot into clean virtual files:
 *   - `main.iron.svelte` (and `<comp>.iron.svelte` for extra compositions)
 *   - `components/<Name>.iron.svelte` (non-`std:*` user component Definitions)
 *   - `models/<slug>.ts` (every `code_model` in compositions and user Definitions)
 *
 * For the fair `vfs-tx` control arm, the exact same `models/*.ts` live-editable
 * files are projected alongside read-only `components/<Name>.d.ts` summaries.
 *
 * Key invariant: every projected `.iron.svelte` file parses cleanly with
 * `svelte/compiler` (`modern: true`) and produces 0 ops on a no-op diff.
 */
import { STD_TAGS } from "../e3/lower-shared";

export interface IronDoc {
  nodes: Record<string, { order: string; parent: string | null; ty: string; tombstoned?: number }>;
  facets: Record<string, Record<string, Record<string, unknown>>>;
  relations: { id: string; from: string; to: string; rel: string }[];
}

export type VfsFileKind =
  | "composition"
  | "component"
  | "model"
  | "staged-model"
  | "component-decl";

export interface VfsFile {
  path: string;
  kind: VfsFileKind;
  content: string;
  /** Underlying Iron node ID (`#...`) if backed by a live node. */
  nodeId?: string;
  /** Human-readable node/definition name. */
  name?: string;
  /** Whether edits directly mutate Iron (`false` for read-only `.d.ts` views). */
  writable: boolean;
}

export interface VfsSnapshot {
  files: Map<string, VfsFile>;
  /** `code_model` node ID -> projected `models/<slug>.ts` path. */
  modelPathById: Map<string, string>;
  /** `definition` node ID -> projected `components/<Name>.iron.svelte` path. */
  compPathByDefId: Map<string, string>;
  /** `definition` name -> projected `components/<Name>.iron.svelte` path. */
  compPathByName: Map<string, string>;
  /** `composition` node ID -> projected `<slug>.iron.svelte` path. */
  compoPathById: Map<string, string>;
  /** Raw parsed document. */
  doc: IronDoc;
}

const DEF_TO_TAG: Record<string, string> = Object.fromEntries(
  Object.entries(STD_TAGS).map(([tag, def]) => [def, tag]),
);

const INTERNAL_COMPS = new Set(["library", "timeline"]);

/** Names a projected reference must not take: the differ's script locals and JS reserved words. */
export const DIFFER_NAMES = new Set((
  "tx page out val formula iron ids c __ids __idx __comp __res __fnSource __rootBox " +
  "break case catch class const continue debugger default delete do else enum export extends false finally for " +
  "function if import in instanceof new null return super switch this throw true try typeof var void while with " +
  "yield let static implements interface package private protected public await arguments eval undefined NaN Infinity"
).split(" "));

export function unwrapVal(v: unknown): unknown {
  if (!v || typeof v !== "object") return v;
  const o = v as Record<string, unknown>;
  if (o.num === "NaN") return undefined;
  if ("enum" in o) return o.enum;
  if ("ref" in o) return o.ref;
  if ("rgba" in o && Array.isArray(o.rgba)) {
    const [r, g, b, a] = o.rgba as number[];
    const hex = "#" + [r, g, b].map((c) => Math.round(Math.max(0, Math.min(1, c)) * 255).toString(16).padStart(2, "0")).join("");
    if (typeof a === "number" && a < 0.999) {
      return hex + Math.round(Math.max(0, Math.min(1, a)) * 255).toString(16).padStart(2, "0");
    }
    return hex;
  }
  if ("ser" in o && Array.isArray(o.ser)) return o.ser[0];
  return v;
}

function isBind(v: unknown): v is { bind: string } {
  return !!v && typeof v === "object" && "bind" in (v as object) && typeof (v as any).bind === "string";
}

function deepEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== typeof b || a === null || b === null || typeof a !== "object") return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  if (Array.isArray(a) && Array.isArray(b)) {
    return a.length === b.length && a.every((x, i) => deepEqual(x, b[i]));
  }
  const ka = Object.keys(a as object), kb = Object.keys(b as object);
  return ka.length === kb.length && ka.every((k) => deepEqual((a as any)[k], (b as any)[k]));
}

export function slugify(name: string, fallback: string): string {
  const s = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return s || fallback;
}

export function validIdent(name: string, fallback: string): string {
  const cleaned = name
    .trim()
    .replace(/[^A-Za-z0-9_$]+/g, "_")
    .replace(/^_+/, "");
  if (!cleaned) return fallback;
  return /^[A-Za-z_$]/.test(cleaned) ? cleaned : "_" + cleaned;
}

export function pascalCase(name: string, fallback: string): string {
  const parts = name.trim().replace(/[^A-Za-z0-9]+/g, " ").trim().split(/\s+/).filter(Boolean);
  if (!parts.length) return fallback;
  const joined = parts.map((p) => p[0].toUpperCase() + p.slice(1)).join("");
  return /^[A-Za-z]/.test(joined) ? joined : "Comp" + joined;
}

/** What a projected file calls the nodes its formulas read. */
export interface Refs {
  /** Node id -> JS expression: a `$state` var, or a markup node's name that the differ binds to its id. */
  vars: Map<string, string>;
  /** In a component file: its own input port_spec id -> prop name. */
  props?: Map<string, string>;
  /** Any definition's port_spec id -> port name, so `#inst/F.port.signal` reads as port `"z"`. */
  ports?: Map<string, string>;
  /** Placed instance entity id -> the `use` node that shows it (what `tx.out(id, port)` accepts). */
  useOf?: Map<string, string>;
}

/** The expression for a node a formula reads: its name in this file, else its (use's) quoted id. */
function refExpr(nid: string, refs: Refs): string {
  const id = refs.useOf?.get(nid) ?? nid;
  return refs.vars.get(id) ?? JSON.stringify(id);
}

/**
 * Convert an Iron formula string (from `{ bind: "..." }`) into a valid JS/TS
 * expression that parses cleanly with `svelte/compiler` and round-trips cleanly
 * through our differ.
 */
export function formulaToSvelteExpr(rawBind: string, refs: Refs): string {
  const s = rawBind.trim();

  // Direct port_spec reference inside a component definition: `#p.port.signal`
  const portMatch = s.match(/^(#[\w/~]+)\.port\.signal$/);
  if (portMatch && refs.props?.has(portMatch[1])) {
    return refs.props.get(portMatch[1])!;
  }

  // `get(get(#A.query.value, 'data', record()), 'field', 0)` -> `out(model, "field")` or `out("#A", "field")`
  const outField = s.match(/^get\(\s*get\(\s*(#[\w/~]+)\.query\.value\s*,\s*['"]data['"]\s*,\s*record\(\)\s*\)\s*,\s*['"]([^'"]+)['"]\s*,\s*[^)]+\)$/);
  if (outField) {
    const [, nid, field] = outField;
    return `out(${refExpr(nid, refs)}, ${JSON.stringify(field)})`;
  }

  // `get(#A.query.value, 'data', record())` -> `out(model)` or `out("#A")`
  const outAll = s.match(/^get\(\s*(#[\w/~]+)\.query\.value\s*,\s*['"]data['"]\s*,\s*record\(\)\s*\)$/);
  if (outAll) return `out(${refExpr(outAll[1], refs)})`;

  // Direct slider/param/let reference: `#Y.slider.value`, `#Y.let.value`
  const letVal = s.match(/^(#[\w/~]+)\.(let\.value|slider\.value)$/);
  if (letVal) {
    const [, nid] = letVal;
    if (refs.vars.has(nid)) return refs.vars.get(nid)!;
    return `val(${JSON.stringify(nid)})`;
  }

  // Placed component output: the engine stores `#entity/<port_spec id>.port.signal` (`#1U/F`), and
  // `tx.out(use, "z")` writes `#use.z`. Both print as `out(<use's name or id>, "<port name>")`.
  const placedPort = s.match(/^(#[\w~]+)\/([\w-]+)\.port\.signal$/);
  if (placedPort) {
    const [, nid, port] = placedPort;
    return `out(${refExpr(nid, refs)}, ${JSON.stringify(refs.ports?.get("#" + port) ?? port)})`;
  }
  const dotPort = s.match(/^(#[\w~]+)\.([A-Za-z_]\w*)$/);
  if (dotPort) {
    const [, nid, port] = dotPort;
    return `out(${refExpr(nid, refs)}, ${JSON.stringify(port)})`;
  }

  // CodeModel `input` record: `record(a: ..., b: ...)` -> JS object literal `{ a: ..., b: ... }`
  // Handled separately by `recordFormulaToJsObj` when projecting `inputs={...}`.

  // General Iron formula fallback (guaranteed valid Svelte/TS expression!)
  return `formula(${JSON.stringify(s)})`;
}

/** Split top-level comma-separated entries respecting nested parens/brackets/quotes. */
function splitTopLevel(s: string): string[] {
  const parts: string[] = [];
  let depth = 0, quote: string | null = null, esc = false, start = 0;
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (esc) { esc = false; continue; }
    if (quote) {
      if (ch === "\\") esc = true;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === "'" || ch === '"') { quote = ch; continue; }
    if (ch === "(" || ch === "[" || ch === "{") depth++;
    else if (ch === ")" || ch === "]" || ch === "}") depth--;
    else if (ch === "," && depth === 0) {
      parts.push(s.slice(start, i).trim());
      start = i + 1;
    }
  }
  const tail = s.slice(start).trim();
  if (tail) parts.push(tail);
  return parts;
}

/** Convert `record(k1: expr1, k2: expr2)` to `{ k1: ..., k2: ... }` if valid, else `formula(...)`. */
function recordFormulaToJsObj(rawBind: string, refs: Refs): string {
  const s = rawBind.trim();
  if (s === "record()") return "{}";
  if (!s.startsWith("record(") || !s.endsWith(")")) {
    return formulaToSvelteExpr(s, refs);
  }
  const inner = s.slice(7, -1).trim();
  if (!inner) return "{}";
  const entries: string[] = [];
  for (const part of splitTopLevel(inner)) {
    const colon = part.indexOf(":");
    if (colon <= 0) return formulaToSvelteExpr(s, refs);
    const key = part.slice(0, colon).trim();
    const valRaw = part.slice(colon + 1).trim();
    if (!/^[A-Za-z_$][\w$]*$/.test(key)) return formulaToSvelteExpr(s, refs);
    // Check if value is a literal number/bool/string
    let valExpr: string;
    if (/^-?\d+(?:\.\d+)?$/.test(valRaw) || valRaw === "true" || valRaw === "false") {
      valExpr = valRaw;
    } else if (/^'(?:[^'\\]|\\.)*'$/.test(valRaw) || /^"(?:[^"\\]|\\.)*"$/.test(valRaw)) {
      valExpr = valRaw;
    } else {
      valExpr = formulaToSvelteExpr(valRaw, refs);
    }
    entries.push(valExpr === key ? key : `${key}: ${valExpr}`);
  }
  return `{ ${entries.join(", ")} }`;
}

function fmtAttrVal(v: unknown, refs: Refs): string | null {
  if (v === undefined) return null;
  if (isBind(v)) {
    return `{${formulaToSvelteExpr(v.bind, refs)}}`;
  }
  const u = unwrapVal(v);
  if (u === undefined) return null;
  if (typeof u === "string") {
    // Svelte 5 treats `{` / `}` inside quoted attributes as expression tags!
    return /[{}]/.test(u) ? `{${JSON.stringify(u)}}` : JSON.stringify(u);
  }
  return `{${JSON.stringify(u)}}`;
}

/**
 * Normalize a `code_model` source into a clean ES module (`export default function run(...)`)
 * when projecting to `models/<slug>.ts`, while keeping the body verbatim.
 */
function formatModelFile(source: string, meta: { id: string; name: string; owner: string }): string {
  const trimmed = source.trim();
  const header = `// @iron-model id=${meta.id} name=${JSON.stringify(meta.name)} owner=${meta.owner}\n`;
  if (!trimmed) return header + `export default function run(inputs: any, ui: any) {\n  return { data: {}, scene: [] };\n}\n`;
  if (/^export\s+default\b/m.test(trimmed)) return header + trimmed + "\n";
  if (/^function\s+run\b/.test(trimmed)) return header + "export default " + trimmed + "\n";
  return header + trimmed + "\nexport default run;\n";
}

/** Strip the `@iron-model` header and `export default` wrapper back into Iron `code_model.source`. */
export function normalizeModelSource(fileContent: string): string {
  let s = fileContent.replace(/^\/\/\s*@iron-model[^\n]*\n/, "").trim();
  s = s.replace(/^export\s+default\s+(?=function\b)/, "");
  s = s.replace(/\nexport\s+default\s+run\s*;?\s*$/, "").trim();
  return s;
}

/**
 * Project a live Iron JSON snapshot into a `VfsSnapshot`.
 * `mode`:
 *   - `"vfs-svelte"`: full `.iron.svelte` compositions + `components/*.iron.svelte` + `models/*.ts`
 *   - `"vfs-tx"`: `models/*.ts` (live editable!) + read-only `components/<Name>.d.ts` + `doc.summary.md`
 */
export function projectDocToVfs(
  savedJson: string,
  mode: "vfs-svelte" | "vfs-tx",
  stagedFiles: Map<string, string> = new Map(),
): VfsSnapshot {
  const doc: IronDoc = JSON.parse(savedJson);
  const files = new Map<string, VfsFile>();
  const modelPathById = new Map<string, string>();
  const compPathByDefId = new Map<string, string>();
  const compPathByName = new Map<string, string>();
  const compoPathById = new Map<string, string>();

  const live = Object.entries(doc.nodes)
    .filter(([, n]) => n.tombstoned === undefined)
    .map(([id, n]) => ({ id, ...n }));
  const liveById = new Map(live.map((n) => [n.id, n]));
  const kidsOf = (p: string | null) =>
    live
      .filter((n) => n.parent === p)
      .sort((a, b) => (a.order < b.order ? -1 : a.order > b.order ? 1 : 0));
  const f = (facet: string, id: string) => doc.facets[facet]?.[id];
  const nameOf = (id: string) => {
    const t = f("name", id)?.text;
    return typeof t === "string" ? t : "";
  };

  // Relations: `use` -> `instance` via `figures`
  const figures = new Map<string, string>();
  for (const r of doc.relations) if (r.rel === "figures") figures.set(r.from, r.to);
  // What formulas name: a placed instance's entity -> its `use`, and every port_spec -> its port name
  const useOf = new Map<string, string>();
  for (const [use, ent] of figures) if (liveById.has(use) && !useOf.has(ent)) useOf.set(ent, use);
  const ports = new Map<string, string>();
  for (const n of live) if (n.ty === "port_spec" && nameOf(n.id)) ports.set(n.id, nameOf(n.id));

  // Build definition catalog & default port values (to suppress noisy defaults like Plot's 41-pt `xs`/`ys`!)
  const defNames = new Map<string, string>();
  const defDefaults = new Map<string, Record<string, unknown>>();
  for (const n of live) {
    if (n.ty !== "definition") continue;
    const imp = unwrapVal(f("import", n.id)?.source);
    const label = typeof imp === "string" ? imp : nameOf(n.id) || n.id;
    defNames.set(n.id, label);
    const defs: Record<string, unknown> = {};
    for (const k of kidsOf(n.id)) {
      if (k.ty === "port_spec" && unwrapVal(f("port", k.id)?.dir) === "in") {
        const pname = nameOf(k.id);
        if (pname) defs[pname] = unwrapVal(f("port", k.id)?.signal);
      }
    }
    defDefaults.set(n.id, defs);
  }

  // Reserve unique `models/<slug>.ts` paths for every live `code_model` (excluding `std:*` definitions!)
  const usedModelPaths = new Set<string>();
  const reserveModelPath = (baseSlug: string): string => {
    let p = `models/${baseSlug}.ts`;
    let i = 2;
    while (usedModelPaths.has(p)) {
      p = `models/${baseSlug}-${i++}.ts`;
    }
    usedModelPaths.add(p);
    return p;
  };

  // Helper to check if a node lives inside a `std:*` definition (never expose std internals as user models)
  const ancestorDef = (id: string): string | null => {
    let cur = liveById.get(id)?.parent ?? null;
    while (cur) {
      const n = liveById.get(cur);
      if (!n) break;
      if (n.ty === "definition") return n.id;
      cur = n.parent;
    }
    return null;
  };

  // 1. Project every user `code_model` (in compositions or user definitions) to `models/<slug>.ts`
  for (const n of live) {
    if (n.ty !== "code_model") continue;
    const defId = ancestorDef(n.id);
    if (defId && (defNames.get(defId) ?? "").startsWith("std:")) continue;
    const ownerLabel = defId
      ? `component:${defNames.get(defId) ?? defId}`
      : `comp:${nameOf(n.parent ?? "") || n.parent || "root"}`;
    const nm = nameOf(n.id) || "model";
    const prefix = defId ? `${slugify(defNames.get(defId) ?? "comp", "comp")}-` : "";
    const slug = slugify(nm, `model-${n.id.replace(/[^a-zA-Z0-9]/g, "")}`);
    const path = reserveModelPath(prefix && !slug.startsWith(prefix) ? `${prefix}${slug}` : slug);
    const src = String(unwrapVal(f("query", n.id)?.source) ?? "");
    modelPathById.set(n.id, path);
    files.set(path, {
      path,
      kind: "model",
      content: formatModelFile(src, { id: n.id, name: nm, owner: ownerLabel }),
      nodeId: n.id,
      name: nm,
      writable: true,
    });
  }

  // Track user-defined component names -> `components/<PascalName>.iron.svelte`
  const userDefs = live.filter((n) => n.ty === "definition" && !(defNames.get(n.id) ?? "").startsWith("std:"));
  for (const def of userDefs) {
    const rawName = defNames.get(def.id) ?? def.id;
    const compName = pascalCase(rawName, `Comp_${def.id.slice(1)}`);
    const path = mode === "vfs-svelte" ? `components/${compName}.iron.svelte` : `components/${compName}.d.ts`;
    compPathByDefId.set(def.id, path);
    compPathByName.set(rawName, path);
    compPathByName.set(compName, path);
  }

  // Helper to emit a node subtree in `.iron.svelte` syntax
  const emitSubtree = (
    rootKids: { id: string }[],
    ctx: {
      refs: Refs;
      stdImports: Set<string>;
      compImports: Map<string, string>;
      modelImports: Map<string, string>;
      inComponent?: boolean;
      relPrefix: string; // "./" in root, "../" in components/
    },
    indent: string,
    outLines: string[],
    scriptLines: string[],
  ) => {
    const emitNode = (id: string, ind: string) => {
      const n = liveById.get(id);
      if (!n) return;

      if (n.ty === "let") {
        const nm = nameOf(id);
        const vName = ctx.refs.vars.get(id) ?? validIdent(nm, "p_" + id.slice(1));
        const val = f("let", id)?.value;
        const isOv = nm.toLowerCase().includes("override") || unwrapVal(val) === "{}";
        if (isOv && !isBind(val) && unwrapVal(val) === "{}") {
          scriptLines.push(`  let ${vName} = $overrides(); // @iron id=${id} name=${JSON.stringify(nm)}`);
        } else {
          const vStr = isBind(val)
            ? formulaToSvelteExpr(val.bind, ctx.refs)
            : JSON.stringify(unwrapVal(val));
          scriptLines.push(`  let ${vName} = $state(${vStr}); // @iron id=${id} name=${JSON.stringify(nm)}`);
        }
        return;
      }

      if (n.ty === "code_model") {
        const nm = nameOf(id);
        const mPath = modelPathById.get(id);
        const fnVar = validIdent(nm + "Run", "run_" + id.replace(/[^a-zA-Z0-9]/g, ""));
        if (mPath) ctx.modelImports.set(fnVar, ctx.relPrefix + mPath);
        const inp = f("query", id)?.input;
        const inpStr = isBind(inp)
          ? recordFormulaToJsObj(inp.bind, ctx.refs)
          : "{}";
        const attrs = [`id=${JSON.stringify(id)}`];
        if (nm) attrs.push(`name=${JSON.stringify(nm)}`);
        if (inpStr !== "{}") attrs.push(`inputs={${inpStr}}`);
        if (mPath) attrs.push(`run={${fnVar}}`);
        outLines.push(`${ind}<CodeModel ${attrs.join(" ")} />`);
        return;
      }

      // Skip a model's generated scene group, but show the drawn items a person deleted (its `repeat.omit`)
      if (n.ty === "group") {
        const rep = f("repeat", id);
        if (rep?.each) {
          const omit = rep.omit as unknown;
          const keys = Array.isArray(omit) ? omit : (omit as { list?: unknown[] } | undefined)?.list;
          if (Array.isArray(keys) && keys.length) {
            const src = isBind(rep.each) ? rep.each.bind.match(/(#[\w/~]+)\.query\.value/)?.[1] : undefined;
            const model = src ? nameOf(src) || src : "its model";
            const note = `@iron-omitted id=${id} keys=${JSON.stringify(keys)}: deleted by hand from what ${model} draws. `
              + `Iron hides them whatever the model returns (read-only here; set ${id}'s repeat.omit to [] to bring them back)`;
            outLines.push(`${ind}<!-- ${note.replace(/--/g, "- -")} -->`);
          }
          return;
        }
      }

      const attrs: string[] = [`id=${JSON.stringify(id)}`];
      const nm = nameOf(id);
      if (nm) attrs.push(`name=${JSON.stringify(nm)}`);
      let tag = "Group";

      if (n.ty === "use") {
        const ent = figures.get(id);
        const defId = ent ? String(unwrapVal(f("instance", ent)?.def) ?? "") : "";
        const defLabel = defNames.get(defId) ?? defId;
        if (DEF_TO_TAG[defLabel]) {
          tag = DEF_TO_TAG[defLabel];
          ctx.stdImports.add(tag);
        } else if (compPathByDefId.has(defId)) {
          tag = pascalCase(defLabel, "Part");
          const relTarget = ctx.relPrefix === "../"
            ? "./" + compPathByDefId.get(defId)!.replace(/^components\//, "")
            : "./" + compPathByDefId.get(defId)!;
          ctx.compImports.set(tag, relTarget);
        } else {
          tag = pascalCase(defLabel, "Part");
          attrs.push(`def=${JSON.stringify(defLabel)}`);
        }

        if (ent) {
          const defaults = defDefaults.get(defId) ?? {};
          for (const [k, v] of Object.entries(f("args", ent) ?? {})) {
            // Suppress unchanged default values (especially std:plot's 41-point `xs`/`ys`!)
            if (!isBind(v) && k in defaults && deepEqual(unwrapVal(v), defaults[k])) continue;
            const av = fmtAttrVal(v, ctx.refs);
            if (av !== null) attrs.push(`${k}=${av}`);
          }
        }

        const ovs = kidsOf(id).filter((k) => k.ty === "override");
        if (ovs.length) {
          const ovObj: Record<string, Record<string, unknown>> = {};
          for (const ov of ovs) {
            const target = String(unwrapVal(f("override", ov.id)?.target) ?? ov.id);
            const entry: Record<string, unknown> = {};
            for (const [fn, tbl] of Object.entries(doc.facets)) {
              if (fn === "override" || fn === "name" || !tbl[ov.id]) continue;
              for (const [field, val] of Object.entries(tbl[ov.id])) {
                entry[`${fn}.${field}`] = unwrapVal(val);
              }
            }
            ovObj[target] = entry;
          }
          attrs.push(`overrides={${JSON.stringify(ovObj)}}`);
        }
      } else if (n.ty === "group") {
        const slot = f("slot", id);
        if (slot?.name !== undefined) {
          const sName = String(unwrapVal(slot.name) ?? "default");
          outLines.push(`${ind}<Slot id=${JSON.stringify(id)} name=${JSON.stringify(sName)} />`);
          return;
        }
        const lay = f("layout", id);
        const modeVal = unwrapVal(lay?.mode);
        tag = modeVal === "row" || modeVal === "column" ? "Stack" : modeVal === "grid" ? "Grid" : "Group";
        if (modeVal === "row" || modeVal === "column") attrs.push(`flexDirection=${JSON.stringify(modeVal)}`);
        if (lay?.gap !== undefined) { const av = fmtAttrVal(lay.gap, ctx.refs); if (av && av !== "{0}") attrs.push(`gap=${av}`); }
        if (lay?.row_gap !== undefined) { const av = fmtAttrVal(lay.row_gap, ctx.refs); if (av && av !== "{0}") attrs.push(`rowGap=${av}`); }
        if (lay?.columns !== undefined) {
          const av = fmtAttrVal(lay.columns, ctx.refs);
          if (av && av !== '""') attrs.push(`gridTemplateColumns=${av}`);
        }
        if (lay?.rows !== undefined) {
          const av = fmtAttrVal(lay.rows, ctx.refs);
          if (av && av !== '""') attrs.push(`gridTemplateRows=${av}`);
        }
        if (lay?.padding !== undefined) { const av = fmtAttrVal(lay.padding, ctx.refs); if (av && av !== "{0}") attrs.push(`padding=${av}`); }
        if (lay?.align !== undefined) { const av = fmtAttrVal(lay.align, ctx.refs); if (av && av !== '"start"') attrs.push(`alignItems=${av}`); }
        if (lay?.justify !== undefined) { const av = fmtAttrVal(lay.justify, ctx.refs); if (av && av !== '"start"') attrs.push(`justifyContent=${av}`); }
      } else if (n.ty === "rect") tag = "Rect";
      else if (n.ty === "text") tag = "Text";
      else if (n.ty === "ellipse") tag = "Ellipse";
      else if (n.ty === "path") tag = "Path";
      else if (n.ty === "embed") tag = "Embed";
      else return; // skip internal nodes (entity, instance, etc.)

      const tr = f("transform2d", id);
      if (tr) {
        for (const k of ["x", "y"]) {
          const av = fmtAttrVal(tr[k], ctx.refs);
          if (av !== null && av !== "{0}") attrs.push(`${k}=${av}`);
        }
      }
      const sz = f("size", id);
      if (sz) {
        const w = fmtAttrVal(sz.w, ctx.refs);
        const h = fmtAttrVal(sz.h, ctx.refs);
        if (w !== null && w !== "{0}") attrs.push(`width=${w}`);
        if (h !== null && h !== "{0}") attrs.push(`height=${h}`);
      }
      const fill = f("fill", id);
      if (fill?.color !== undefined) { const av = fmtAttrVal(fill.color, ctx.refs); if (av) attrs.push(`fill=${av}`); }
      const stroke = f("stroke", id);
      if (stroke?.color !== undefined) { const av = fmtAttrVal(stroke.color, ctx.refs); if (av) attrs.push(`stroke=${av}`); }
      if (stroke?.width !== undefined) { const av = fmtAttrVal(stroke.width, ctx.refs); if (av && av !== "{0}") attrs.push(`strokeWidth=${av}`); }
      const txt = f("text", id);
      if (txt?.content !== undefined) { const av = fmtAttrVal(txt.content, ctx.refs); if (av) attrs.push(`content=${av}`); }
      if (txt?.size !== undefined) { const av = fmtAttrVal(txt.size, ctx.refs); if (av) attrs.push(`fontSize=${av}`); }
      const lc = f("layout_child", id);
      if (lc) {
        if (lc.grow !== undefined) { const av = fmtAttrVal(lc.grow, ctx.refs); if (av && av !== "{0}") attrs.push(`flexGrow=${av}`); }
        if (lc.position !== undefined) { const av = fmtAttrVal(lc.position, ctx.refs); if (av && av !== '"flow"') attrs.push(`position=${av}`); }
        if (lc.col !== undefined) { const av = fmtAttrVal(lc.col, ctx.refs); if (av && av !== '""') attrs.push(`gridColumn=${av}`); }
        if (lc.row !== undefined) { const av = fmtAttrVal(lc.row, ctx.refs); if (av && av !== '""') attrs.push(`gridRow=${av}`); }
      }
      const slotChild = f("slot_child", id);
      if (slotChild?.slot !== undefined) {
        const av = fmtAttrVal(slotChild.slot, ctx.refs);
        if (av && av !== '"default"') attrs.push(`slot=${av}`);
      }

      const kids = kidsOf(id).filter((k) => k.ty !== "override" && k.ty !== "entity" && k.ty !== "port_spec");
      if (kids.length === 0) {
        outLines.push(`${ind}<${tag} ${attrs.join(" ")} />`);
      } else {
        outLines.push(`${ind}<${tag} ${attrs.join(" ")}>`);
        for (const k of kids) emitNode(k.id, ind + "  ");
        outLines.push(`${ind}</${tag}>`);
      }
    };

    for (const k of rootKids) emitNode(k.id, indent);
  };

  // 2. Project user Definitions -> `components/<Name>.iron.svelte` (or `.d.ts` in `vfs-tx`)
  for (const def of userDefs) {
    const rawName = defNames.get(def.id) ?? def.id;
    const compName = pascalCase(rawName, `Comp_${def.id.slice(1)}`);
    const path = compPathByDefId.get(def.id)!;
    const defKids = kidsOf(def.id);
    const inPorts = defKids.filter((k) => k.ty === "port_spec" && unwrapVal(f("port", k.id)?.dir) === "in");
    const outPorts = defKids.filter((k) => k.ty === "port_spec" && unwrapVal(f("port", k.id)?.dir) === "out");
    const kernels = defKids.filter((k) => k.ty === "code_model");
    const tmpl = defKids.find((k) => k.ty === "template");

    if (mode === "vfs-tx") {
      const lines = [
        `// Read-only projection of Iron component "${rawName}" (${def.id})`,
        `// Edit its kernel in models/*.ts or modify via iron_run.`,
        `export interface ${compName}Props {`,
        ...inPorts.map((p) => `  ${nameOf(p.id)}?: ${unwrapVal(f("port", p.id)?.datatype) ?? "any"}; // default=${JSON.stringify(unwrapVal(f("port", p.id)?.signal))}`),
        `}`,
        `export interface ${compName}Outputs {`,
        ...outPorts.map((p) => `  ${nameOf(p.id)}: ${unwrapVal(f("port", p.id)?.datatype) ?? "any"};`),
        `}`,
        ...kernels.map((k) => `// kernel ${k.id} -> ${modelPathById.get(k.id)}`),
      ];
      files.set(path, { path, kind: "component-decl", content: lines.join("\n") + "\n", nodeId: def.id, name: rawName, writable: false });
      continue;
    }

    const props = new Map<string, string>();
    for (const p of inPorts) props.set(p.id, nameOf(p.id));
    const refs: Refs = { vars: new Map(), props, ports, useOf };
    const stdImports = new Set<string>();
    const compImports = new Map<string, string>();
    const modelImports = new Map<string, string>();
    const scriptLines: string[] = [];
    const markupLines: string[] = [];

    if (inPorts.length) {
      const propSpecs = inPorts.map((p) => {
        const pn = nameOf(p.id);
        const dv = unwrapVal(f("port", p.id)?.signal);
        return dv !== undefined ? `${pn} = ${JSON.stringify(dv)}` : pn;
      });
      scriptLines.push(`  let { ${propSpecs.join(", ")} } = $props();`);
    }
    if (outPorts.length) {
      const outMap = outPorts.map((p) => `${nameOf(p.id)}: ${JSON.stringify(String(unwrapVal(f("port", p.id)?.datatype) ?? "any"))}`);
      scriptLines.push(`  // @iron-outputs { ${outMap.join(", ")} }`);
    }

    // Emit definition kernels (with `outputs={[...]}` if they drive outPorts)
    for (const k of kernels) {
      const mPath = modelPathById.get(k.id);
      const nm = nameOf(k.id) || "kernel";
      const fnVar = validIdent(nm + "Run", "kernelRun");
      if (mPath) modelImports.set(fnVar, "../" + mPath);
      const inp = f("query", k.id)?.input;
      const inpStr = isBind(inp) ? recordFormulaToJsObj(inp.bind, refs) : "{}";
      const attrs = [`id=${JSON.stringify(k.id)}`, `name=${JSON.stringify(nm)}`];
      if (inpStr !== "{}") attrs.push(`inputs={${inpStr}}`);
      if (mPath) attrs.push(`run={${fnVar}}`);
      const driven = outPorts
        .filter((op) => isBind(f("port", op.id)?.signal) && (f("port", op.id)!.signal as any).bind.includes(k.id))
        .map((op) => nameOf(op.id));
      if (driven.length) attrs.push(`outputs={${JSON.stringify(driven)}}`);
      // Check if template has a repeat scene group bound to this kernel
      const hasDraw = tmpl ? kidsOf(tmpl.id).some((c) => c.ty === "group" && isBind(f("repeat", c.id)?.each) && (f("repeat", c.id)!.each as any).bind.includes(k.id)) : false;
      if (hasDraw) attrs.push("draw");
      markupLines.push(`  <CodeModel ${attrs.join(" ")} />`);
    }

    if (tmpl) {
      emitSubtree(
        kidsOf(tmpl.id),
        { refs, stdImports, compImports, modelImports, inComponent: true, relPrefix: "../" },
        "  ",
        markupLines,
        scriptLines,
      );
    }

    const importLines: string[] = [];
    if (stdImports.size) importLines.push(`  import { ${[...stdImports].sort().join(", ")} } from "iron/std";`);
    for (const [tag, p] of compImports) importLines.push(`  import ${tag} from ${JSON.stringify(p)};`);
    for (const [fn, p] of modelImports) importLines.push(`  import ${fn} from ${JSON.stringify(p)};`);

    const sz = tmpl ? f("size", tmpl.id) : undefined;
    const defAttrs = [`id=${JSON.stringify(def.id)}`, `name=${JSON.stringify(rawName)}`];
    if (sz?.w) { const w = fmtAttrVal(sz.w, refs); if (w && w !== "{0}") defAttrs.push(`width=${w}`); }
    if (sz?.h) { const h = fmtAttrVal(sz.h, refs); if (h && h !== "{0}") defAttrs.push(`height=${h}`); }

    const content = [
      `<script lang="ts">`,
      `  // @iron-component id=${def.id} name=${JSON.stringify(rawName)} (Iron virtual component — NOT browser DOM)`,
      ...importLines,
      ...scriptLines,
      `</script>`,
      `<Component ${defAttrs.join(" ")}>`,
      ...markupLines,
      `</Component>`,
      "",
    ].join("\n");

    files.set(path, { path, kind: "component", content, nodeId: def.id, name: rawName, writable: true });
  }

  // 3. Project Compositions -> `<name>.iron.svelte` (in `vfs-svelte`) or `doc.summary.md` (in `vfs-tx`)
  const comps = live.filter((n) => n.ty === "composition" && !INTERNAL_COMPS.has(nameOf(n.id).toLowerCase()));
  if (mode === "vfs-svelte") {
    for (const comp of comps) {
      const cname = nameOf(comp.id) || "main";
      const path = `${slugify(cname, "main")}.iron.svelte`;
      compoPathById.set(comp.id, path);

      // Assign stable readable local variable names to top-level `let` nodes so bindings read cleanly
      const idToVar = new Map<string, string>();
      const usedVars = new Set<string>();
      for (const k of kidsOf(comp.id)) {
        if (k.ty === "let") {
          let base = validIdent(nameOf(k.id), "p_" + k.id.slice(1));
          let v = base, idx = 2;
          while (usedVars.has(v)) v = `${base}${idx++}`;
          usedVars.add(v);
          idToVar.set(k.id, v);
        }
      }

      // Two passes: the first prints the markup; every name that appears once there as `<Tag id=.. name="ident">`
      // is what the differ binds (`const ident = "#id"`), so the second pass prints references by that name.
      const render = (refs: Refs) => {
        const out = { stdImports: new Set<string>(), compImports: new Map<string, string>(), modelImports: new Map<string, string>(),
          scriptLines: [] as string[], markupLines: [] as string[] };
        emitSubtree(kidsOf(comp.id), { refs, ...out, relPrefix: "./" }, "  ", out.markupLines, out.scriptLines);
        return out;
      };
      const first = render({ vars: idToVar, ports, useOf });
      const named = new Map<string, string[]>();
      for (const line of first.markupLines) {
        const m = line.match(/^\s*<\w+ id="(#[^"]+)" name="([A-Za-z_$][\w$]*)"/);
        if (m) named.set(m[2], [...(named.get(m[2]) ?? []), m[1]]);
      }
      const vars = new Map(idToVar);
      for (const [name, ids] of named) {
        if (ids.length === 1 && !usedVars.has(name) && !first.modelImports.has(name) && !DIFFER_NAMES.has(name)) vars.set(ids[0], name);
      }
      const { stdImports, compImports, modelImports, scriptLines, markupLines } = render({ vars, ports, useOf });

      const importLines: string[] = [];
      if (stdImports.size) importLines.push(`  import { ${[...stdImports].sort().join(", ")} } from "iron/std";`);
      for (const [tag, p] of compImports) importLines.push(`  import ${tag} from ${JSON.stringify(p)};`);
      for (const [fn, p] of modelImports) importLines.push(`  import ${fn} from ${JSON.stringify(p)};`);

      const content = [
        `<script lang="ts">`,
        `  // @iron-page id=${comp.id} name=${JSON.stringify(cname)} (Iron virtual scene — NOT browser DOM: no HTML/CSS/$derived/{#each}; edit logic in models/*.ts)`,
        ...importLines,
        ...scriptLines,
        `</script>`,
        `<Page id=${JSON.stringify(comp.id)} name=${JSON.stringify(cname)}>`,
        ...markupLines,
        `</Page>`,
        "",
      ].join("\n");

      files.set(path, { path, kind: "composition", content, nodeId: comp.id, name: cname, writable: true });
    }
  } else {
    // `vfs-tx`: provide a concise read-only workspace manifest of live models & compositions
    const lines = [
      `# Iron Document Virtual Workspace (tx mode)`,
      ``,
      `Edit live code models directly with \`iron_edit\` / \`iron_write\` in \`models/*.ts\`, or stage new \`.ts\` modules and load them in \`iron_run\` via \`vfs.read("models/foo.ts")\`.`,
      ``,
      `## Compositions`,
      ...comps.map((c) => `- ${nameOf(c.id) || c.id} (${c.id})`),
      ``,
      `## Live Code Models`,
      ...[...files.values()].filter((x) => x.kind === "model").map((x) => `- \`${x.path}\` (${x.nodeId}, ${x.content.split("\n").length} lines)`),
    ];
    files.set("WORKSPACE.md", { path: "WORKSPACE.md", kind: "component-decl", content: lines.join("\n") + "\n", writable: false });
  }

  // 4. Overlay staged (unmounted) `models/*.ts` files that haven't been bound to a live node yet
  for (const [path, content] of stagedFiles) {
    if (!files.has(path)) {
      files.set(path, { path, kind: "staged-model", content, writable: true });
    }
  }

  return { files, modelPathById, compPathByDefId, compPathByName, compoPathById, doc };
}
