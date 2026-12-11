/**
 * Shared IR -> `tx.*` code generator and live Iron JSON -> dialect printer helpers
 * for BL-22 E3 (comparing improved `tx.*`, TSX, and Svelte 5 on identical Iron capabilities).
 */

export type ExprVal =
  | { kind: "lit"; value: unknown }
  | { kind: "expr"; code: string };

export interface IrNode {
  tag: string;
  attrs: Record<string, ExprVal>;
  children: IrNode[];
  /** Optional text content (e.g. `<Text>Hello</Text>`). */
  text?: string;
}

export interface IrDoc {
  /** Verbatim top-level JS/TS statements from `<script>` (Svelte) or before default export/root JSX (TSX). */
  prelude: string[];
  /** Top-level `let x = $state(v)` / `const x = state(v)` params. */
  params: { name: string; init: string }[];
  /** Top-level `let ov = $overrides()` / `const ov = overridesRecord()` declarations. */
  overrides: { name: string }[];
  /** Root markup elements. */
  roots: IrNode[];
}

export const STD_TAGS: Record<string, string> = {
  Slider: "std:slider",
  Button: "std:button",
  Clock: "std:clock",
  Field: "std:field",
  Readout: "std:readout",
  Plot: "std:plot",
  PlotLine: "std:plot_line",
  PlotArea: "std:plot_area",
  PlotAxis: "std:plot_axis",
  PlotGrid: "std:plot_grid",
  PlotLegend: "std:plot_legend",
  Dimension: "std:dimension",
  Callout: "std:callout",
  Legend: "std:legend",
  Laser: "std:laser",
  Fiber: "std:fiber",
  SignalFiber: "std:signal_fiber",
  Meter: "std:meter",
  Energy: "std:energy",
};

const LAYOUT_BOX_KEYS = new Set([
  "x", "y", "width", "height", "name",
  "flexDirection", "gap", "rowGap", "padding", "alignItems", "justifyContent",
  "gridTemplateColumns", "gridTemplateRows",
  "flexGrow", "alignSelf", "position", "gridColumn", "gridRow", "slot",
]);

const PLACE_BOX_KEYS = new Set([
  "x", "y", "width", "height", "name", "overrides",
  "flexGrow", "alignSelf", "position", "gridColumn", "gridRow", "slot",
]);

function valToJs(v: ExprVal | undefined): string {
  if (!v) return "undefined";
  return v.kind === "lit" ? JSON.stringify(v.value) : `(${v.code})`;
}

function isStaticId(v: ExprVal | undefined): string | null {
  if (v && v.kind === "lit" && typeof v.value === "string" && /^#[\w/~]+$/.test(v.value)) {
    return v.value;
  }
  return null;
}

function objExpr(entries: [string, string][]): string {
  if (!entries.length) return "{}";
  return `{ ${entries.map(([k, v]) => `${JSON.stringify(k)}: ${v}`).join(", ")} }`;
}

function identOf(node: IrNode, fallback: string): string {
  const r = node.attrs.ref ?? node.attrs.var;
  if (r?.kind === "lit" && typeof r.value === "string" && /^[A-Za-z_$][\w$]*$/.test(r.value)) return r.value;
  if (r?.kind === "expr" && /^[A-Za-z_$][\w$]*$/.test(r.code.trim())) return r.code.trim();
  const n = node.attrs.name;
  if (n?.kind === "lit" && typeof n.value === "string" && /^[A-Za-z_$][\w$]*$/.test(n.value)) return n.value;
  return fallback;
}

/**
 * Compile an IR document (from either Svelte 5 or TSX) into a clean `tx.*` JS script
 * executed inside `window.__iron.code.run(...)`.
 */
export function irToTxScript(ir: IrDoc, label: string): string {
  const lines: string[] = [];
  const declaredVars = new Set<string>();
  let tmp = 0;
  const fresh = (prefix = "_n") => `${prefix}${++tmp}`;

  lines.push(`const __idx = await iron.index();`);
  lines.push(`const __main = __idx.compositions.find((c) => c.name.toLowerCase() === "main")?.id ?? __idx.compositions.find((c) => c.dims === "2d")?.id;`);
  lines.push(`const tx = await iron.tx();`);
  lines.push(`const page = __main ?? tx.createComposition("main", "2d");`);
  lines.push(`const __ids = {};`);
  lines.push(`function __fnSource(f) {`);
  lines.push(`  if (typeof f === "string") return f;`);
  lines.push(`  const s = String(f).trim();`);
  lines.push(`  if (/^function\\s+run\\b/.test(s)) return s;`);
  lines.push(`  if (/^function\\s+[A-Za-z_$][\\w$]*\\s*\\(/.test(s)) return s.replace(/^function\\s+[A-Za-z_$][\\w$]*/, "function run");`);
  lines.push(`  if (/^function\\s*\\(/.test(s)) return s.replace(/^function/, "function run");`);
  lines.push(`  if (/^run\\s*\\(/.test(s)) return "function " + s;`);
  lines.push(`  return "const run = " + s + ";";`);
  lines.push(`}`);
  lines.push(`const ref = (id) => id;`);
  lines.push(`const out = (node, port) => (typeof node === "string" ? tx.out(node, port) : node.out(port));`);

  // Emit user helper functions/constants from prelude
  for (const stmt of ir.prelude) lines.push(stmt);

  // Emit params & overrides
  for (const p of ir.params) {
    declaredVars.add(p.name);
    lines.push(`const ${p.name} = tx.createParam(page, ${JSON.stringify(p.name)}, ${p.init});`);
    lines.push(`__ids[${JSON.stringify(p.name)}] = ${p.name};`);
  }
  for (const ov of ir.overrides) {
    declaredVars.add(ov.name);
    lines.push(`const ${ov.name} = tx.createOverrides(page, ${JSON.stringify(ov.name)});`);
    lines.push(`__ids[${JSON.stringify(ov.name)}] = ${ov.name};`);
  }

  // Track user-defined component names declared in this file, and pre-scan all markup variable names for forward refs
  const localDefs = new Set<string>();
  const allMarkupVars = new Set<string>();
  const scanVars = (node: IrNode) => {
    if (node.tag === "Definition") return;
    const v = identOf(node, "");
    if (v) allMarkupVars.add(v);
    for (const ch of node.children) scanVars(ch);
  };
  for (const r of ir.roots) scanVars(r);
  const deferred: string[] = [];
  const hasForwardRef = (exprCode: string): boolean => {
    for (const m of exprCode.matchAll(/\b([A-Za-z_$][\w$]*)\b/g)) {
      const id = m[1];
      if (allMarkupVars.has(id) && !declaredVars.has(id)) return true;
    }
    return false;
  };

  function emitDefBody(cVar: string, parentExpr: string, node: IrNode) {
    const tag = node.tag;
    if (tag === "Slot") {
      const sName = node.attrs.name ? valToJs(node.attrs.name) : '"default"';
      lines.push(`  ${cVar}.slot(${parentExpr}, ${sName});`);
      return;
    }
    if (tag === "CodeModel" || tag === "Kernel") {
      const kVar = fresh("_k");
      const nameJs = node.attrs.name ? valToJs(node.attrs.name) : '"kernel"';
      const inputsJs = node.attrs.inputs ? valToJs(node.attrs.inputs) : "{}";
      const srcExpr = node.attrs.run ? `__fnSource(${valToJs(node.attrs.run)})` : node.attrs.source ? valToJs(node.attrs.source) : '""';
      const drawJs = node.attrs.draw ? valToJs(node.attrs.draw) : "false";
      lines.push(`  const ${kVar} = ${cVar}.kernel({ name: ${nameJs}, inputs: ${inputsJs}, source: ${srcExpr}, draw: ${drawJs} });`);
      const bindVar = identOf(node, "");
      if (bindVar && bindVar !== kVar) lines.push(`  const ${bindVar} = ${kVar};`);
      if (node.attrs.outputs) {
        lines.push(`  for (const __on of (${valToJs(node.attrs.outputs)})) ${cVar}.output(__on, ${kVar}.out(__on));`);
      }
      return;
    }
    if (tag === "Stack" || tag === "Grid") {
      const bVar = fresh("_b");
      const opts: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        opts.push([k, valToJs(v)]);
      }
      const method = tag === "Grid" ? "grid" : "stack";
      lines.push(`  const ${bVar} = ${cVar}.${method}(${parentExpr}, ${objExpr(opts)});`);
      for (const ch of node.children) emitDefBody(cVar, bVar, ch);
      return;
    }
    if (tag === "Rect" || tag === "Text" || tag === "Ellipse" || tag === "Path" || tag === "Group") {
      const ty = tag.toLowerCase();
      const nVar = fresh("_e");
      const props: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        props.push([k, valToJs(v)]);
      }
      if (tag === "Text" && node.text && !node.attrs.content) props.push(["content", JSON.stringify(node.text)]);
      lines.push(`  const ${nVar} = ${cVar}.node(${parentExpr}, ${JSON.stringify(ty)}, ${objExpr(props)});`);
      for (const ch of node.children) emitDefBody(cVar, nVar, ch);
      return;
    }
    // Placed child component inside definition
    const defRef = STD_TAGS[tag]
      ? JSON.stringify(STD_TAGS[tag])
      : node.attrs.def
        ? valToJs(node.attrs.def)
        : localDefs.has(tag)
          ? tag
          : JSON.stringify(tag);
    const pVar = identOf(node, fresh("_p"));
    const boxOpts: [string, string][] = [];
    const inOpts: [string, string][] = [];
    for (const [k, v] of Object.entries(node.attrs)) {
      if (k === "ref" || k === "var" || k === "id" || k === "def") continue;
      if (k === "inputs") {
        // spread explicit inputs object
        continue;
      }
      if (PLACE_BOX_KEYS.has(k)) boxOpts.push([k, valToJs(v)]);
      else inOpts.push([k, valToJs(v)]);
    }
    const inputsCombined = node.attrs.inputs
      ? (inOpts.length ? `{ ...(${valToJs(node.attrs.inputs)}), ...${objExpr(inOpts)} }` : valToJs(node.attrs.inputs))
      : objExpr(inOpts);
    if (inOpts.length || node.attrs.inputs) boxOpts.push(["inputs", inputsCombined]);
    lines.push(`  const ${pVar} = ${cVar}.place(${defRef}, ${parentExpr}, ${objExpr(boxOpts)});`);
    for (const ch of node.children) emitDefBody(cVar, pVar, ch);
  }

  function emitNode(parentExpr: string, node: IrNode) {
    const tag = node.tag;

    // 1. Component definition: <Definition name="Stage" inputs={{ ... }} outputs={{ ... }} kernel={...}>...</Definition>
    if (tag === "Definition") {
      const defName = node.attrs.name?.kind === "lit" ? String(node.attrs.name.value) : fresh("Comp");
      localDefs.add(defName);
      const specEntries: [string, string][] = [];
      if (node.attrs.width) specEntries.push(["width", valToJs(node.attrs.width)]);
      if (node.attrs.height) specEntries.push(["height", valToJs(node.attrs.height)]);
      if (node.attrs.inputs) specEntries.push(["inputs", valToJs(node.attrs.inputs)]);
      if (node.attrs.outputs) specEntries.push(["outputs", valToJs(node.attrs.outputs)]);
      if (node.attrs.slots) specEntries.push(["slots", valToJs(node.attrs.slots)]);
      if (node.attrs.kernel || node.attrs.run) {
        const kExpr = node.attrs.kernel ?? node.attrs.run;
        specEntries.push(["kernel", `__fnSource(${valToJs(kExpr)})`]);
      }
      const hasBuild = node.children.length > 0;
      if (!hasBuild) {
        lines.push(`const ${defName} = tx.defineComponent(${JSON.stringify(defName)}, ${objExpr(specEntries)});`);
      } else {
        lines.push(`const ${defName} = tx.defineComponent(${JSON.stringify(defName)}, {`);
        for (const [k, v] of specEntries) lines.push(`  ${JSON.stringify(k)}: ${v},`);
        lines.push(`  build(c) {`);
        lines.push(`    const inPort = (name) => c.in(name);`);
        // Top-level children of <Definition> attach directly to template (we pass c.stack/c.grid without parent or c.node)
        const defRoot = fresh("_root");
        // If single Stack/Grid child, let it be template's root via c.stack(opts) / c.grid(opts); otherwise wrap/pass directly
        for (const ch of node.children) {
          if ((ch.tag === "Stack" || ch.tag === "Grid") && node.children.length === 1) {
            const opts: [string, string][] = [];
            for (const [k, v] of Object.entries(ch.attrs)) {
              if (k === "ref" || k === "var" || k === "id") continue;
              opts.push([k, valToJs(v)]);
            }
            lines.push(`    const ${defRoot} = c.${ch.tag === "Grid" ? "grid" : "stack"}(${objExpr(opts)});`);
            for (const sub of ch.children) emitDefBody("c", defRoot, sub);
          } else {
            // Multiple root children inside Definition: emit each using a column wrapper if needed or direct c.kernel / c.slot / c.place
            if (ch.tag === "CodeModel" || ch.tag === "Kernel") {
              emitDefBody("c", "undefined", ch);
            } else if (ch.tag === "Slot") {
              const sName = ch.attrs.name ? valToJs(ch.attrs.name) : '"default"';
              lines.push(`    c.slot(${sName});`);
            } else if (ch.tag === "Stack" || ch.tag === "Grid") {
              const bVar = fresh("_b");
              const opts: [string, string][] = [];
              for (const [k, v] of Object.entries(ch.attrs)) {
                if (k === "ref" || k === "var" || k === "id") continue;
                opts.push([k, valToJs(v)]);
              }
              lines.push(`    const ${bVar} = c.${ch.tag === "Grid" ? "grid" : "stack"}(${objExpr(opts)});`);
              for (const sub of ch.children) emitDefBody("c", bVar, sub);
            } else {
              const wrap = fresh("_w");
              lines.push(`    const ${wrap} = c.stack({ gap: 0 });`);
              emitDefBody("c", wrap, ch);
            }
          }
        }
        lines.push(`  }`);
        lines.push(`});`);
      }
      lines.push(`__ids[${JSON.stringify(defName)}] = ${defName};`);
      return;
    }

    // 2. Explicit surgical verbs: <Patch>, <Delete>, <Reparent>, <Override>, <Fork>, <SetOverrides>
    if (tag === "Patch") {
      const idJs = valToJs(node.attrs.id);
      const props: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) if (k !== "id") props.push([k, valToJs(v)]);
      lines.push(`tx.set(${idJs}, ${objExpr(props)});`);
      return;
    }
    if (tag === "Delete") {
      lines.push(`tx.delete(${valToJs(node.attrs.id)});`);
      return;
    }
    if (tag === "Reparent") {
      lines.push(`tx.reparent(${valToJs(node.attrs.id)}, ${valToJs(node.attrs.in ?? node.attrs.to)});`);
      return;
    }
    if (tag === "Override") {
      const ofJs = valToJs(node.attrs.of ?? node.attrs.id);
      const partJs = valToJs(node.attrs.part);
      const props: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) if (k !== "of" && k !== "id" && k !== "part") props.push([k, valToJs(v)]);
      lines.push(`tx.override(${ofJs}, ${partJs}, ${objExpr(props)});`);
      return;
    }
    if (tag === "Fork") {
      const varName = identOf(node, fresh("_fork"));
      lines.push(`const ${varName} = tx.fork(${valToJs(node.attrs.part ?? node.attrs.of)}, ${valToJs(node.attrs.name)});`);
      lines.push(`__ids[${JSON.stringify(varName)}] = ${varName};`);
      return;
    }
    if (tag === "SetOverrides") {
      lines.push(`tx.setOverrides(${valToJs(node.attrs.id)}, ${valToJs(node.attrs.entries)});`);
      return;
    }

    // 3. Composition wrapper: <Page id="#1"> or <Composition name="...">
    if (tag === "Page" || tag === "Composition") {
      const existingId = isStaticId(node.attrs.id);
      let cVar = parentExpr;
      if (existingId) {
        cVar = JSON.stringify(existingId);
      } else if (node.attrs.name) {
        const nm = node.attrs.name.kind === "lit" ? String(node.attrs.name.value) : "";
        if (nm && nm !== "main") {
          cVar = identOf(node, fresh("_comp"));
          const dims = node.attrs.dims ? valToJs(node.attrs.dims) : '"2d"';
          lines.push(`const ${cVar} = tx.createComposition(${valToJs(node.attrs.name)}, ${dims});`);
          lines.push(`__ids[${JSON.stringify(cVar)}] = ${cVar};`);
        }
      }
      for (const ch of node.children) emitNode(cVar, ch);
      return;
    }

    // 4. Existing node patch/append when `id="#..."` is given!
    const existingId = isStaticId(node.attrs.id);
    if (existingId) {
      if (tag === "CodeModel") {
        const patch: [string, string][] = [];
        if (node.attrs.run) patch.push(["source", `__fnSource(${valToJs(node.attrs.run)})`]);
        else if (node.attrs.source) patch.push(["source", valToJs(node.attrs.source)]);
        if (node.attrs.inputs) patch.push(["inputs", valToJs(node.attrs.inputs)]);
        if (patch.length) lines.push(`tx.setCodeModel(${JSON.stringify(existingId)}, ${objExpr(patch)});`);
        return;
      }
      const patchProps: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "id" || k === "ref" || k === "var" || k === "def" || k === "overrides" || k === "omitted") continue;
        patchProps.push([k, valToJs(v)]);
      }
      if (patchProps.length) lines.push(`tx.set(${JSON.stringify(existingId)}, ${objExpr(patchProps)});`);
      if (node.attrs.overrides) {
        lines.push(`for (const [__p, __v] of Object.entries(${valToJs(node.attrs.overrides)})) tx.override(${JSON.stringify(existingId)}, __p, __v);`);
      }
      for (const ch of node.children) emitNode(JSON.stringify(existingId), ch);
      return;
    }

    // 5. CodeModel creation: <CodeModel name="sim" inputs={{ ... }} run={...} />
    if (tag === "CodeModel") {
      const varName = identOf(node, fresh("_m"));
      const decl = declaredVars.has(varName) ? fresh("_m") : varName;
      declaredVars.add(decl);
      const nameJs = node.attrs.name ? valToJs(node.attrs.name) : JSON.stringify(decl);
      const inputsJs = node.attrs.inputs ? valToJs(node.attrs.inputs) : "{}";
      const srcJs = node.attrs.run ? `__fnSource(${valToJs(node.attrs.run)})` : node.attrs.source ? valToJs(node.attrs.source) : '""';
      if (node.attrs.inputs && hasForwardRef(inputsJs)) {
        lines.push(`const ${decl} = tx.createCodeModel(${parentExpr}, { name: ${nameJs}, inputs: {}, source: ${srcJs} });`);
        deferred.push(`tx.setCodeModel(${decl}, { inputs: ${inputsJs} });`);
      } else {
        lines.push(`const ${decl} = tx.createCodeModel(${parentExpr}, { name: ${nameJs}, inputs: ${inputsJs}, source: ${srcJs} });`);
      }
      lines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      return;
    }

    // 6. Stack / Grid
    if (tag === "Stack" || tag === "Grid") {
      const varName = identOf(node, fresh("_box"));
      const decl = declaredVars.has(varName) ? fresh("_box") : varName;
      declaredVars.add(decl);
      const opts: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        if (LAYOUT_BOX_KEYS.has(k) || k.includes("-")) opts.push([k, valToJs(v)]);
      }
      const method = tag === "Grid" ? "grid" : "stack";
      lines.push(`const ${decl} = tx.${method}(${parentExpr}, ${objExpr(opts)});`);
      lines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      for (const ch of node.children) emitNode(decl, ch);
      return;
    }

    // 7. Embed
    if (tag === "Embed") {
      const varName = identOf(node, fresh("_emb"));
      const decl = declaredVars.has(varName) ? fresh("_emb") : varName;
      declaredVars.add(decl);
      const srcJs = valToJs(node.attrs.source);
      const opts: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "source" || k === "ref" || k === "var" || k === "id") continue;
        opts.push([k, valToJs(v)]);
      }
      lines.push(`const ${decl} = tx.embed(${parentExpr}, ${srcJs}, ${objExpr(opts)});`);
      lines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      return;
    }

    // 8. Primitive nodes: Rect, Text, Ellipse, Path, Group
    if (tag === "Rect" || tag === "Text" || tag === "Ellipse" || tag === "Path" || tag === "Group") {
      const varName = identOf(node, fresh("_el"));
      const decl = declaredVars.has(varName) ? fresh("_el") : varName;
      declaredVars.add(decl);
      const props: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        props.push([k, valToJs(v)]);
      }
      if (tag === "Text" && node.text && !node.attrs.content) props.push(["content", JSON.stringify(node.text)]);
      lines.push(`const ${decl} = tx.createNode(${parentExpr}, ${JSON.stringify(tag.toLowerCase())}, ${objExpr(props)});`);
      lines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      for (const ch of node.children) emitNode(decl, ch);
      return;
    }

    // 9. Placed standard or document component (Slider, Plot, PlotArea, PlotLine, Readout, Button, Stage, Cascade, Part...)
    const defRef = STD_TAGS[tag]
      ? JSON.stringify(STD_TAGS[tag])
      : node.attrs.def
        ? valToJs(node.attrs.def)
        : localDefs.has(tag)
          ? tag
          : JSON.stringify(tag);
    const varName = identOf(node, fresh("_part"));
    const decl = declaredVars.has(varName) ? fresh("_part") : varName;
    declaredVars.add(decl);
    const boxOpts: [string, string][] = [];
    const inOpts: [string, string][] = [];
    const deferredIn: [string, string][] = [];
    for (const [k, v] of Object.entries(node.attrs)) {
      if (k === "ref" || k === "var" || k === "id" || k === "def" || k === "inputs") continue;
      const js = valToJs(v);
      if (PLACE_BOX_KEYS.has(k)) boxOpts.push([k, js]);
      else if (v.kind === "expr" && hasForwardRef(v.code)) deferredIn.push([k, js]);
      else inOpts.push([k, js]);
    }
    const inputsCombined = node.attrs.inputs
      ? (inOpts.length ? `{ ...(${valToJs(node.attrs.inputs)}), ...${objExpr(inOpts)} }` : valToJs(node.attrs.inputs))
      : objExpr(inOpts);
    if (inOpts.length || node.attrs.inputs) boxOpts.push(["inputs", inputsCombined]);
    lines.push(`const ${decl} = tx.place(${defRef}, ${parentExpr}, ${objExpr(boxOpts)});`);
    lines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
    if (deferredIn.length) deferred.push(`tx.set(${decl}, ${objExpr(deferredIn)});`);
    for (const ch of node.children) emitNode(decl, ch);
  }

  for (const r of ir.roots) emitNode("page", r);
  for (const d of deferred) lines.push(d);

  lines.push(`const __res = await tx.commit(${JSON.stringify(label)});`);
  lines.push(`const ids = Object.fromEntries(Object.entries(__ids).map(([k, v]) => [k, typeof v === "string" ? v : v.id]));`);
  lines.push(`return { ...__res, ids };`);
  return lines.join("\n");
}

// ---- Shared Iron JSON -> Svelte / TSX read-back printer ----
interface IronDoc {
  nodes: Record<string, { order: string; parent: string | null; ty: string; tombstoned?: number }>;
  facets: Record<string, Record<string, Record<string, unknown>>>;
  relations: { id: string; from: string; to: string; rel: string }[];
}

const DEF_TO_TAG: Record<string, string> = Object.fromEntries(
  Object.entries(STD_TAGS).map(([tag, def]) => [def, tag]),
);

function unwrap(v: unknown): unknown {
  if (!v || typeof v !== "object") return v;
  const o = v as Record<string, unknown>;
  if (o.num === "NaN") return undefined;
  if ("enum" in o) return o.enum;
  if ("ref" in o) return o.ref;
  if ("rgba" in o && Array.isArray(o.rgba)) {
    const [r, g, b] = o.rgba as number[];
    return "#" + [r, g, b].map((c) => Math.round(Math.max(0, Math.min(1, c)) * 255).toString(16).padStart(2, "0")).join("");
  }
  if ("ser" in o && Array.isArray(o.ser)) return o.ser[0];
  return v;
}

export function printDocAsDialect(savedJson: string, dialect: "svelte" | "tsx", compName = "main"): string {
  const doc: IronDoc = JSON.parse(savedJson);
  const live = Object.entries(doc.nodes)
    .filter(([, n]) => n.tombstoned === undefined)
    .map(([id, n]) => ({ id, ...n }));
  const kidsOf = (p: string | null) => live.filter((n) => n.parent === p).sort((a, b) => (a.order < b.order ? -1 : a.order > b.order ? 1 : 0));
  const f = (facet: string, id: string) => doc.facets[facet]?.[id];
  const nameOf = (id: string) => {
    const t = f("name", id)?.text;
    return typeof t === "string" ? t : "";
  };
  const comp = live.find((n) => n.ty === "composition" && (nameOf(n.id).toLowerCase() === compName.toLowerCase() || n.id === compName))
    ?? live.find((n) => n.ty === "composition" && nameOf(n.id) !== "library" && nameOf(n.id) !== "timeline");
  if (!comp) return `// no composition ${compName}`;

  const figures = new Map<string, string>();
  for (const r of doc.relations) if (r.rel === "figures") figures.set(r.from, r.to);
  const defNames = new Map<string, string>();
  for (const n of live) {
    if (n.ty === "definition") {
      const imp = unwrap(f("import", n.id)?.source);
      defNames.set(n.id, typeof imp === "string" ? imp : nameOf(n.id) || n.id);
    }
  }

  const fmtVal = (v: unknown): string | null => {
    if (v === undefined) return null;
    if (v && typeof v === "object" && "bind" in (v as any)) return `{${(v as any).bind}}`;
    const u = unwrap(v);
    if (u === undefined) return null;
    if (typeof u === "string") return /[{}]/.test(u) ? `{${JSON.stringify(u)}}` : JSON.stringify(u);
    return `{${JSON.stringify(u)}}`;
  };

  const scriptLines: string[] = [];
  const markupLines: string[] = [];

  // List non-std document definitions
  for (const n of live.filter((x) => x.ty === "definition")) {
    const nm = defNames.get(n.id) ?? n.id;
    if (!nm.startsWith("std:")) {
      const ports = kidsOf(n.id).filter((k) => k.ty === "port_spec").map((p) => `${nameOf(p.id)}:${unwrap(f("port", p.id)?.dir) ?? "in"}`);
      scriptLines.push(`  // Definition ${nm} (${n.id}): ports=[${ports.join(", ")}]`);
    }
  }

  const emit = (id: string, indent: string) => {
    const n = doc.nodes[id];
    if (!n || n.tombstoned !== undefined) return;
    if (n.ty === "let") {
      const nm = nameOf(id);
      const val = f("let", id)?.value;
      const vStr = val && typeof val === "object" && "bind" in (val as any) ? (val as any).bind : JSON.stringify(unwrap(val));
      scriptLines.push(dialect === "svelte"
        ? `  let ${nm.replace(/\W+/g, "_") || "p_" + id.slice(1)} = $state(${vStr}); // id=${id} name=${JSON.stringify(nm)}`
        : `  const ${nm.replace(/\W+/g, "_") || "p_" + id.slice(1)} = state(${vStr}); // id=${id} name=${JSON.stringify(nm)}`);
      return;
    }
    if (n.ty === "code_model") {
      const nm = nameOf(id);
      const inp = f("query", id)?.input;
      const inpStr = inp && typeof inp === "object" && "bind" in (inp as any) ? (inp as any).bind : "{}";
      const src = String(unwrap(f("query", id)?.source) ?? "");
      const lineCount = src.split("\n").length;
      markupLines.push(`${indent}<CodeModel id=${JSON.stringify(id)} name=${JSON.stringify(nm)} inputs={${inpStr}} sourceLines={${lineCount}} />`);
      return;
    }
    const attrs: string[] = [`id=${JSON.stringify(id)}`];
    const nm = nameOf(id);
    if (nm) attrs.push(`name=${JSON.stringify(nm)}`);
    let tag = "Group";

    if (n.ty === "use") {
      const ent = figures.get(id);
      const defId = ent ? String(unwrap(f("instance", ent)?.def) ?? "") : "";
      const defLabel = defNames.get(defId) ?? defId;
      tag = DEF_TO_TAG[defLabel] ?? (defLabel.replace(/[^A-Za-z0-9]/g, "") || "Part");
      if (!DEF_TO_TAG[defLabel]) attrs.push(`def=${JSON.stringify(defLabel)}`);
      if (ent) {
        for (const [k, v] of Object.entries(f("args", ent) ?? {})) {
          const av = fmtVal(v);
          if (av !== null) attrs.push(`${k}=${av}`);
        }
      }
      const ovs = kidsOf(id).filter((k) => k.ty === "override");
      if (ovs.length) {
        const ovObj: Record<string, Record<string, unknown>> = {};
        for (const ov of ovs) {
          const target = String(unwrap(f("override", ov.id)?.target) ?? ov.id);
          const entry: Record<string, unknown> = {};
          for (const [fn, tbl] of Object.entries(doc.facets)) {
            if (fn === "override" || fn === "name" || !tbl[ov.id]) continue;
            for (const [field, val] of Object.entries(tbl[ov.id])) entry[`${fn}.${field}`] = unwrap(val);
          }
          ovObj[target] = entry;
        }
        attrs.push(`overrides={${JSON.stringify(ovObj)}}`);
      }
    } else if (n.ty === "group") {
      const lay = f("layout", id);
      const mode = unwrap(lay?.mode);
      tag = mode === "row" || mode === "column" ? "Stack" : mode === "grid" ? "Grid" : "Group";
      if (mode === "row" || mode === "column") attrs.push(`flexDirection=${JSON.stringify(mode)}`);
      if (lay?.gap !== undefined) { const av = fmtVal(lay.gap); if (av) attrs.push(`gap=${av}`); }
      if (lay?.columns !== undefined) { const av = fmtVal(lay.columns); if (av) attrs.push(`gridTemplateColumns=${av}`); }
      const rep = f("repeat", id);
      if (rep?.omit && Array.isArray(rep.omit) && rep.omit.length) {
        attrs.push(`omitted={${JSON.stringify(rep.omit)}}`);
      }
      if (rep?.each) return; // hide internal scene repeat prototype children unless omitted
    } else if (n.ty === "rect") tag = "Rect";
    else if (n.ty === "text") tag = "Text";
    else if (n.ty === "path") tag = "Path";
    else if (n.ty === "embed") tag = "Embed";

    const tr = f("transform2d", id);
    if (tr) {
      for (const k of ["x", "y"]) {
        const av = fmtVal(tr[k]);
        if (av !== null && av !== "{0}") attrs.push(`${k}=${av}`);
      }
    }
    const sz = f("size", id);
    if (sz) {
      const w = fmtVal(sz.w), h = fmtVal(sz.h);
      if (w !== null && w !== "{0}") attrs.push(`width=${w}`);
      if (h !== null && h !== "{0}") attrs.push(`height=${h}`);
    }
    const fill = f("fill", id);
    if (fill?.color !== undefined) { const av = fmtVal(fill.color); if (av) attrs.push(`fill=${av}`); }
    const txt = f("text", id);
    if (txt?.content !== undefined) { const av = fmtVal(txt.content); if (av) attrs.push(`content=${av}`); }

    const kids = kidsOf(id).filter((k) => k.ty !== "override");
    if (kids.length === 0) {
      markupLines.push(`${indent}<${tag} ${attrs.join(" ")} />`);
    } else {
      markupLines.push(`${indent}<${tag} ${attrs.join(" ")}>`);
      for (const k of kids) emit(k.id, indent + "  ");
      markupLines.push(`${indent}</${tag}>`);
    }
  };

  // Emit omitted scene items explicitly if any scene group has `repeat.omit`
  for (const g of live.filter((x) => x.ty === "group")) {
    const omit = f("repeat", g.id)?.omit;
    if (Array.isArray(omit) && omit.length) {
      scriptLines.push(`  // Human-deleted drawn items on ${g.id} (${nameOf(g.id)}): omitted=${JSON.stringify(omit)}`);
    }
  }
  for (const c of kidsOf(comp.id)) emit(c.id, "  ");

  if (dialect === "svelte") {
    return [
      `<script lang="ts">`,
      `  // Page ${nameOf(comp.id)} (${comp.id})`,
      ...scriptLines,
      `</script>`,
      `<Page id=${JSON.stringify(comp.id)} name=${JSON.stringify(nameOf(comp.id))}>`,
      ...markupLines,
      `</Page>`,
    ].join("\n");
  }
  return [
    `// Page ${nameOf(comp.id)} (${comp.id})`,
    ...scriptLines.map((l) => l.replace(/^  /, "")),
    `export default (`,
    `  <Page id=${JSON.stringify(comp.id)} name=${JSON.stringify(nameOf(comp.id))}>`,
    ...markupLines.map((l) => "  " + l),
    `  </Page>`,
    `);`,
  ].join("\n");
}
