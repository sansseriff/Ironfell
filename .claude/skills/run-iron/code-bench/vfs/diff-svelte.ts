/**
 * `.iron.svelte` parser + true AST differ + component-file compiler.
 *
 * Uses `svelte/compiler` (`parse(..., { modern: true })`) as the front-end parser
 * and emits minimal atomic `tx.*` scripts for `window.__iron.code.run(...)`.
 *
 * Supports:
 *   - Compositions (`main.iron.svelte`, `<comp>.iron.svelte`):
 *       True AST diff (`before` freshly projected from live Iron doc vs `after` edited file).
 *       - Untouched nodes with `id="#..."` emit 0 ops (preserving all human edits).
 *       - Changed attributes on `id="#..."` emit `tx.set(id, onlyChangedProps)`.
 *       - Moved `id="#..."` nodes emit `tx.reparent(id, newParent)`.
 *       - New nodes without `id` emit create calls (`tx.place`, `tx.stack`, `tx.grid`, `tx.createCodeModel`, `tx.createNode`).
 *       - Removed `id="#..."` nodes emit `tx.delete(id)`.
 *       - No-op edits emit `{ opCount: 0, script: "" }`.
 *   - Components (`components/<Name>.iron.svelte`):
 *       - New file -> `tx.defineComponent(Name, { inputs, outputs, width, height, body(c) { ... } })`.
 *       - Existing file -> diffs existing nodes / kernel / props in-place without breaking placed instances.
 *   - Imports:
 *       - `import Stage from "./components/Stage.iron.svelte"` -> resolves to Iron component `"Stage"`.
 *       - `import fanout from "./models/fanout.ts"` -> resolves live or staged `.ts` code model source.
 *       - `import { Plot, PlotLine, ... } from "iron/std"` -> standard library parts (optional).
 */
import { parse } from "svelte/compiler";
import ts from "typescript";
import { STD_TAGS } from "../e3/lower-shared";
import { DIFFER_NAMES, normalizeModelSource, pascalCase, type VfsSnapshot } from "./project";

export type AttrVal =
  | { kind: "lit"; value: unknown }
  | { kind: "expr"; code: string };

export interface ParsedNode {
  tag: string;
  id?: string;
  attrs: Record<string, AttrVal>;
  children: ParsedNode[];
  text?: string;
}

export interface ParsedDecl {
  kind: "state" | "overrides";
  name: string;
  init?: string;
  id?: string;
  docName?: string;
}

export interface ParsedProp {
  name: string;
  defaultExpr?: string;
}

export interface ParsedSvelteFile {
  /** Imported component tag -> component name (e.g. `Stage` -> `"Stage"`). */
  compImports: Map<string, string>;
  /** Imported model identifier -> resolved VFS path (e.g. `fanoutRun` -> `"models/fanout.ts"`). */
  modelImports: Map<string, string>;
  /** `$props()` destructured inputs (for component files). */
  props: ParsedProp[];
  /** Optional `export const outputs = ...` or `// @iron-outputs { ... }`. */
  declaredOutputs: Record<string, string>;
  /** Top-level `$state` / `$overrides` declarations. */
  decls: ParsedDecl[];
  /** Other top-level JS/TS statements (inline `function run(...)`, constants, helpers). */
  prelude: string[];
  /** Root markup nodes. */
  roots: ParsedNode[];
}

export interface DiffResult {
  opCount: number;
  script: string;
  summary: string[];
}

const camel = (s: string) => s.replace(/-([a-z])/g, (_, c) => c.toUpperCase());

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

function stripTsExpr(code: string): string {
  const out = ts.transpileModule(`const __e = (${code});`, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext },
  }).outputText.trim();
  const m = out.match(/^const __e = \(([\s\S]*)\);?$/);
  return m ? m[1].trim() : out.replace(/^const __e = /, "").replace(/;$/, "").trim();
}

function stripTsStmt(code: string): string {
  return ts.transpileModule(code, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext },
  }).outputText.trim();
}

function resolveVfsPath(fromFile: string, specifier: string): string {
  const baseParts = fromFile.split("/").slice(0, -1);
  for (const part of specifier.split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") baseParts.pop();
    else baseParts.push(part);
  }
  return baseParts.join("/");
}

/** Normalize an `AttrVal` for equality comparison (ignores trivial whitespace differences). */
function normAttrKey(v: AttrVal | undefined): string {
  if (!v) return "undefined";
  if (v.kind === "lit") return "L:" + JSON.stringify(v.value);
  return "E:" + v.code.replace(/\s+/g, " ").trim();
}

function valToJs(v: AttrVal | undefined): string {
  if (!v) return "undefined";
  return v.kind === "lit" ? JSON.stringify(v.value) : `(${v.code})`;
}

function objExpr(entries: [string, string][]): string {
  if (!entries.length) return "{}";
  return `{ ${entries.map(([k, v]) => `${JSON.stringify(k)}: ${v}`).join(", ")} }`;
}

function identOf(node: ParsedNode, fallback: string): string {
  const ok = (v: string) => /^[A-Za-z_$][\w$]*$/.test(v) && !DIFFER_NAMES.has(v); // never shadow the script's own locals
  const r = node.attrs.ref ?? node.attrs.var;
  if (r?.kind === "lit" && typeof r.value === "string" && ok(r.value)) return r.value;
  if (r?.kind === "expr" && ok(r.code.trim())) return r.code.trim();
  const n = node.attrs.name;
  if (n?.kind === "lit" && typeof n.value === "string" && ok(n.value)) return n.value;
  return fallback;
}

/** Parse a `.iron.svelte` source file into our structured AST. */
export function parseIronSvelte(filePath: string, source: string): ParsedSvelteFile {
  let ast: any;
  try {
    ast = parse(source, { modern: true });
  } catch (e: any) {
    throw new Error(`Svelte parse error in ${filePath}: ${e?.message ?? e}`);
  }
  if (ast.css) {
    throw new Error(
      `${filePath}: <style> blocks are not supported in Iron (no CSS cascade). Use props or style: directives like gap={16}, padding={16}, fill="#212529".`,
    );
  }

  const compImports = new Map<string, string>();
  const modelImports = new Map<string, string>();
  const props: ParsedProp[] = [];
  const declaredOutputs: Record<string, string> = {};
  const decls: ParsedDecl[] = [];
  const prelude: string[] = [];

  // Check for `@iron-outputs { ... }` annotation in script comments
  const outComment = source.match(/\/\/\s*@iron-outputs\s+(\{[^}]+\})/);
  if (outComment) {
    try {
      const parsed = new Function(`return (${outComment[1]});`)();
      if (parsed && typeof parsed === "object") {
        for (const [k, v] of Object.entries(parsed)) declaredOutputs[k] = String(v);
      }
    } catch { /* ignore malformed comment */ }
  }

  // 1. Walk <script> statements
  if (ast.instance?.content?.body) {
    for (const stmt of ast.instance.content.body) {
      const raw = source.slice(stmt.start, stmt.end);
      // Capture trailing same-line comment for `// @iron id=#... name="..."`
      const lineEnd = source.indexOf("\n", stmt.end);
      const trailing = lineEnd >= 0 ? source.slice(stmt.end, lineEnd) : source.slice(stmt.end);

      if (stmt.type === "ImportDeclaration") {
        const spec = String(stmt.source?.value ?? "");
        if (spec === "iron" || spec === "iron/std") continue;
        const resolved = resolveVfsPath(filePath, spec);
        for (const sp of stmt.specifiers ?? []) {
          const local = sp.local?.name;
          if (!local) continue;
          if (spec.endsWith(".iron.svelte") || spec.endsWith(".svelte")) {
            const base = resolved.split("/").pop()!.replace(/\.iron\.svelte$|\.svelte$/, "");
            compImports.set(local, base);
          } else if (spec.endsWith(".ts") || spec.endsWith(".js") || resolved.startsWith("models/")) {
            const p = resolved.endsWith(".ts") || resolved.endsWith(".js") ? resolved : resolved + ".ts";
            modelImports.set(local, p);
          }
        }
        continue;
      }

      if (/(?:^|[^\w$])\$effect\b/.test(raw)) {
        throw new Error(`${filePath}: $effect is not supported in Iron. Put side effects in button/drag actions.`);
      }
      if (/(?:^|[^\w$])\$derived\b/.test(raw)) {
        throw new Error(`${filePath}: $derived is not supported in Iron (not browser Svelte). Put derived math inside a models/*.ts CodeModel and bind outputs via out(model, "field").`);
      }

      // `export const outputs = { ... }` or `export const outputs = ["ABCD", "fc"]`
      if (stmt.type === "ExportNamedDeclaration" && stmt.declaration?.type === "VariableDeclaration") {
        const d0 = stmt.declaration.declarations?.[0];
        if (d0?.id?.name === "outputs" && d0.init) {
          try {
            const val = new Function(`return (${stripTsExpr(source.slice(d0.init.start, d0.init.end))});`)();
            if (Array.isArray(val)) for (const k of val) declaredOutputs[String(k)] = "any";
            else if (val && typeof val === "object") for (const [k, v] of Object.entries(val)) declaredOutputs[k] = String(v);
          } catch { /* ignore */ }
          continue;
        }
      }

      if (stmt.type === "VariableDeclaration" && stmt.declarations?.length === 1) {
        const decl = stmt.declarations[0];
        const init = decl.init;
        const callee = init?.type === "CallExpression" && init.callee?.type === "Identifier" ? init.callee.name : null;

        // `let { R = 10, C = 10 } = $props();`
        if (callee === "$props" && decl.id?.type === "ObjectPattern") {
          for (const prop of decl.id.properties ?? []) {
            if (prop.type !== "Property") continue;
            const pname = prop.key?.name ?? prop.key?.value;
            if (!pname) continue;
            if (prop.value?.type === "AssignmentPattern" && prop.value.right) {
              props.push({ name: pname, defaultExpr: stripTsExpr(source.slice(prop.value.right.start, prop.value.right.end)) });
            } else {
              props.push({ name: pname });
            }
          }
          continue;
        }

        // `let x = $state(init)` or `let ov = $overrides()`
        if (decl.id?.type === "Identifier" && (callee === "$state" || callee === "$overrides")) {
          const idMatch = trailing.match(/@iron\s+id=(#[\w/~]+)/);
          const nameMatch = trailing.match(/name=("(?:[^"\\]|\\.)*")/);
          const docName = nameMatch ? JSON.parse(nameMatch[1]) : decl.id.name;
          if (callee === "$state") {
            const arg = init.arguments?.[0];
            const initCode = arg ? stripTsExpr(source.slice(arg.start, arg.end)) : "0";
            decls.push({ kind: "state", name: decl.id.name, init: initCode, id: idMatch?.[1], docName });
          } else {
            decls.push({ kind: "overrides", name: decl.id.name, id: idMatch?.[1], docName });
          }
          continue;
        }
      }

      const jsStmt = stripTsStmt(raw);
      if (jsStmt) prelude.push(jsStmt);
    }
  }

  // 2. Walk template AST
  function convertAttrVal(attr: any): AttrVal {
    if (attr.value === true) return { kind: "lit", value: true };
    if (Array.isArray(attr.value)) {
      if (attr.value.length === 1 && attr.value[0].type === "Text") {
        return { kind: "lit", value: attr.value[0].data };
      }
      if (attr.value.length === 1 && attr.value[0].type === "ExpressionTag") {
        const e = attr.value[0].expression;
        return { kind: "expr", code: stripTsExpr(source.slice(e.start, e.end)) };
      }
      const parts = attr.value.map((chunk: any) =>
        chunk.type === "Text"
          ? chunk.data.replace(/`/g, "\\`").replace(/\$/g, "\\$")
          : `\${${stripTsExpr(source.slice(chunk.expression.start, chunk.expression.end))}}`,
      );
      return { kind: "expr", code: "`" + parts.join("") + "`" };
    }
    if (attr.value?.type === "ExpressionTag") {
      const e = attr.value.expression;
      return { kind: "expr", code: stripTsExpr(source.slice(e.start, e.end)) };
    }
    return { kind: "lit", value: true };
  }

  function walkNodes(nodes: any[]): ParsedNode[] {
    const out: ParsedNode[] = [];
    for (const n of nodes ?? []) {
      if (n.type === "Text" || n.type === "Comment") continue;
      if (n.type === "Component" || n.type === "RegularElement") {
        const HTML_DISALLOWED = new Set(["h1", "h2", "h3", "h4", "h5", "h6", "svg", "button", "input", "table", "tr", "td", "th", "thead", "tbody", "ul", "ol", "li", "label", "section", "main", "header", "footer", "aside", "nav", "canvas", "form", "select", "option", "a", "img", "br", "hr"]);
        if (n.type === "RegularElement" && HTML_DISALLOWED.has(n.name)) {
          throw new Error(`${filePath}: <${n.name}> is an HTML/SVG tag — Iron is NOT browser DOM. Use Iron components instead (<Text>, <Stack>, <Grid>, <Button>, <Slider>, <Readout>, <Plot>, or <CodeModel run={...} /> for custom drawings/tables).`);
        }
        const tag = n.name === "div" ? "Stack" : n.name === "span" || n.name === "p" ? "Text" : n.name;
        const attrs: Record<string, AttrVal> = {};
        for (const a of n.attributes ?? []) {
          if (a.type === "Attribute") {
            if (a.name === "class") {
              throw new Error(`${filePath}: class=... is not supported (no CSS cascade). Use props like flexDirection="row", gap={16}, padding={16}.`);
            }
            attrs[camel(a.name)] = convertAttrVal(a);
          } else if (a.type === "StyleDirective") {
            attrs[camel(a.name)] = convertAttrVal(a);
          } else if (a.type === "BindDirective") {
            const expr = a.expression ? source.slice(a.expression.start, a.expression.end).trim() : a.name;
            if (a.name === "this" || a.name === "ref") {
              attrs.ref = { kind: "lit", value: expr };
            } else {
              throw new Error(`${filePath}: bind:${a.name}={${expr}} is not supported in Iron (not browser Svelte). Give the control a ref (bind:ref={mySlider} or name="mySlider") and read its live value via mySlider.out("value").`);
            }
          } else if (a.type === "OnDirective") {
            const expr = a.expression ? stripTsExpr(source.slice(a.expression.start, a.expression.end)) : "undefined";
            attrs[`on${a.name}`] = { kind: "expr", code: expr };
          } else {
            throw new Error(`${filePath}: Unsupported Svelte directive ${a.type} on <${n.name}>. Pass attributes explicitly instead of {...spread}.`);
          }
        }
        if (n.fragment?.nodes?.some((c: any) => c.type === "ExpressionTag")) {
          throw new Error(`${filePath}: {expr} body interpolation inside <${n.name}> is not supported in Iron. Pass content={...} or use <Readout value={out(model, "field")} />.`);
        }
        const idAttr = attrs.id;
        const id = idAttr?.kind === "lit" && typeof idAttr.value === "string" && /^#[\w/~]+$/.test(idAttr.value) ? idAttr.value : undefined;
        const children = walkNodes(n.fragment?.nodes ?? []);
        let text: string | undefined;
        if (children.length === 0 && n.fragment?.nodes?.length) {
          const txt = n.fragment.nodes.filter((c: any) => c.type === "Text").map((c: any) => c.data).join("").trim();
          if (txt) text = txt;
        }
        out.push({ tag, id, attrs, children, text });
      } else if (n.type === "RenderTag") {
        out.push({ tag: "Slot", attrs: { name: { kind: "lit", value: "default" } }, children: [] });
      } else if (n.type === "IfBlock" || n.type === "EachBlock") {
        throw new Error(`${filePath}: {#${n.type === "IfBlock" ? "if" : "each"}} is not lowered to live DOM; use <CodeModel run={...}/> for dynamic/repeated items or static component composition.`);
      }
    }
    return out;
  }

  const roots = walkNodes(ast.fragment?.nodes ?? []);
  return { compImports, modelImports, props, declaredOutputs, decls, prelude, roots };
}

/** Resolve all `import foo from "./models/foo.ts"` bindings into JS `const foo = <sourceString>` lines. */
function emitModelImportBindings(parsed: ParsedSvelteFile, snapshot: VfsSnapshot): string[] {
  const lines: string[] = [];
  for (const [ident, vfsPath] of parsed.modelImports) {
    const file = snapshot.files.get(vfsPath);
    if (!file) {
      throw new Error(`Imported model "${vfsPath}" does not exist. Create it first with iron_write({ path: ${JSON.stringify(vfsPath)}, content: "..." }).`);
    }
    const src = normalizeModelSource(file.content);
    lines.push(`const ${ident} = ${JSON.stringify(src)};`);
  }
  return lines;
}

const HELPER_PREAMBLE = [
  `function __fnSource(f) {`,
  `  if (typeof f === "string") return f;`,
  `  const s = String(f).trim();`,
  `  if (/^function\\s+run\\b/.test(s)) return s;`,
  `  if (/^function\\s+[A-Za-z_$][\\w$]*\\s*\\(/.test(s)) return s.replace(/^function\\s+[A-Za-z_$][\\w$]*/, "function run");`,
  `  if (/^function\\s*\\(/.test(s)) return s.replace(/^function/, "function run");`,
  `  if (/^run\\s*\\(/.test(s)) return "function " + s;`,
  `  return "const run = " + s + ";";`,
  `}`,
  `const out = (node, port) => (typeof node === "string" ? tx.out(node, port) : node.out(port));`,
  `const val = (node) => (typeof node === "string" ? tx.out(node) : node.out());`,
  `const formula = (expr) => ({ formula: expr });`,
];

/**
 * Compile a NEW `components/<Name>.iron.svelte` file into `tx.defineComponent(...)`.
 */
export function compileNewComponentFile(
  filePath: string,
  afterSource: string,
  snapshot: VfsSnapshot,
  label: string,
): DiffResult {
  const parsed = parseIronSvelte(filePath, afterSource);
  const compRoot = parsed.roots.length === 1 && parsed.roots[0].tag === "Component" ? parsed.roots[0] : null;
  const rawName = (compRoot?.attrs.name?.kind === "lit" ? String(compRoot.attrs.name.value) : null)
    ?? filePath.split("/").pop()!.replace(/\.iron\.svelte$|\.svelte$/, "");
  const compName = pascalCase(rawName, rawName);
  const bodyNodes = compRoot ? compRoot.children : parsed.roots;

  const lines: string[] = [];
  lines.push(`const tx = await iron.tx();`);
  lines.push(...HELPER_PREAMBLE);
  lines.push(...emitModelImportBindings(parsed, snapshot));
  for (const stmt of parsed.prelude) lines.push(stmt);

  // Collect inputs from `$props()`
  const inEntries: string[] = [];
  for (const p of parsed.props) {
    inEntries.push(`${JSON.stringify(p.name)}: ${p.defaultExpr ? `(${p.defaultExpr})` : "0"}`);
  }

  // Collect outputs from `declaredOutputs` AND any `<CodeModel outputs={[...]} />`
  const outSet = new Map<string, string>(Object.entries(parsed.declaredOutputs));
  const scanOutputs = (nodes: ParsedNode[]) => {
    for (const n of nodes) {
      if ((n.tag === "CodeModel" || n.tag === "Kernel") && n.attrs.outputs) {
        try {
          const arr = new Function(`return (${valToJs(n.attrs.outputs)});`)();
          if (Array.isArray(arr)) for (const k of arr) if (!outSet.has(String(k))) outSet.set(String(k), "any");
        } catch { /* dynamic outputs handled at runtime */ }
      }
      scanOutputs(n.children);
    }
  };
  scanOutputs(bodyNodes);
  const outEntries = [...outSet.entries()].map(([k, v]) => `${JSON.stringify(k)}: ${JSON.stringify(v)}`);

  const specParts: string[] = [];
  if (inEntries.length) specParts.push(`inputs: { ${inEntries.join(", ")} }`);
  if (outEntries.length) specParts.push(`outputs: { ${outEntries.join(", ")} }`);
  if (compRoot?.attrs.width) specParts.push(`width: ${valToJs(compRoot.attrs.width)}`);
  if (compRoot?.attrs.height) specParts.push(`height: ${valToJs(compRoot.attrs.height)}`);

  let tmp = 0;
  const fresh = (p = "_c") => `${p}${++tmp}`;
  const bodyLines: string[] = [];
  // Bind each `$props()` input port as a local variable `const R = c.in("R");`
  for (const p of parsed.props) {
    bodyLines.push(`  const ${p.name} = c.in(${JSON.stringify(p.name)});`);
  }
  bodyLines.push(`  const out = (node, port) => (typeof node === "string" ? tx.out(node, port) : node.out(port));`);

  let hasRootBox = false;
  const ensureRootBox = (): string => {
    if (!hasRootBox) {
      hasRootBox = true;
      bodyLines.push(`  const __rootBox = c.stack({ flexDirection: "column", gap: 0 });`);
    }
    return "__rootBox";
  };

  const emitBodyNode = (parentExpr: string | null, node: ParsedNode) => {
    const tag = node.tag;
    if (tag === "Slot") {
      const sName = node.attrs.name ? valToJs(node.attrs.name) : '"default"';
      bodyLines.push(parentExpr ? `  c.slot(${parentExpr}, ${sName});` : `  c.slot(${sName});`);
      return;
    }
    if (tag === "CodeModel" || tag === "Kernel") {
      const kVar = fresh("_k");
      const nameJs = node.attrs.name ? valToJs(node.attrs.name) : '"kernel"';
      const inputsJs = node.attrs.inputs ? valToJs(node.attrs.inputs) : "{}";
      const srcJs = node.attrs.run
        ? `__fnSource(${valToJs(node.attrs.run)})`
        : node.attrs.source
          ? valToJs(node.attrs.source)
          : '""';
      const drawJs = node.attrs.draw ? valToJs(node.attrs.draw) : "false";
      bodyLines.push(`  const ${kVar} = c.kernel({ name: ${nameJs}, inputs: ${inputsJs}, source: ${srcJs}, draw: ${drawJs} });`);
      const vName = identOf(node, "");
      if (vName && vName !== kVar && !parsed.props.some((p) => p.name === vName)) {
        bodyLines.push(`  const ${vName} = ${kVar};`);
      }
      if (node.attrs.outputs) {
        bodyLines.push(`  for (const __on of (${valToJs(node.attrs.outputs)})) c.output(__on, ${kVar}.out(__on));`);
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
      bodyLines.push(parentExpr ? `  const ${bVar} = c.${method}(${parentExpr}, ${objExpr(opts)});` : `  const ${bVar} = c.${method}(${objExpr(opts)});`);
      for (const ch of node.children) emitBodyNode(bVar, ch);
      return;
    }
    if (tag === "Rect" || tag === "Text" || tag === "Ellipse" || tag === "Path" || tag === "Group") {
      const nVar = fresh("_e");
      const propsList: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        propsList.push([k, valToJs(v)]);
      }
      if (tag === "Text" && node.text && !node.attrs.content) propsList.push(["content", JSON.stringify(node.text)]);
      const p = parentExpr ?? ensureRootBox();
      bodyLines.push(`  const ${nVar} = c.node(${p}, ${JSON.stringify(tag.toLowerCase())}, ${objExpr(propsList)});`);
      for (const ch of node.children) emitBodyNode(nVar, ch);
      return;
    }
    // Placed child component inside definition
    const defRef = STD_TAGS[tag]
      ? JSON.stringify(STD_TAGS[tag])
      : node.attrs.def
        ? valToJs(node.attrs.def)
        : parsed.compImports.has(tag)
          ? JSON.stringify(parsed.compImports.get(tag)!)
          : JSON.stringify(tag);
    const pVar = identOf(node, fresh("_p"));
    const boxOpts: [string, string][] = [];
    const inOpts: [string, string][] = [];
    for (const [k, v] of Object.entries(node.attrs)) {
      if (k === "ref" || k === "var" || k === "id" || k === "def" || k === "inputs") continue;
      if (PLACE_BOX_KEYS.has(k)) boxOpts.push([k, valToJs(v)]);
      else inOpts.push([k, valToJs(v)]);
    }
    if (inOpts.length || node.attrs.inputs) {
      const combined = node.attrs.inputs
        ? (inOpts.length ? `{ ...(${valToJs(node.attrs.inputs)}), ...${objExpr(inOpts)} }` : valToJs(node.attrs.inputs))
        : objExpr(inOpts);
      boxOpts.push(["inputs", combined]);
    }
    const p = parentExpr ?? ensureRootBox();
    bodyLines.push(`  const ${pVar} = c.place(${defRef}, ${p}, ${objExpr(boxOpts)});`);
    for (const ch of node.children) emitBodyNode(pVar, ch);
  };

  for (const n of bodyNodes) emitBodyNode(null, n);

  specParts.push(`build(c) {\n${bodyLines.join("\n")}\n}`);
  lines.push(`const __def = tx.defineComponent(${JSON.stringify(compName)}, {\n  ${specParts.join(",\n  ")}\n});`);
  lines.push(`const __res = await tx.commit(${JSON.stringify(label)});`);
  lines.push(`return { ...__res, component: ${JSON.stringify(compName)}, id: __def.id };`);

  return {
    opCount: 1,
    script: lines.join("\n"),
    summary: [`defineComponent ${compName}`],
  };
}

/**
 * Diff an edited `.iron.svelte` composition (or existing component) file against
 * its freshly projected `before` source and emit a minimal atomic `tx.*` script.
 */
export function diffIronSvelte(
  filePath: string,
  beforeSource: string | null,
  afterSource: string,
  snapshot: VfsSnapshot,
  label: string,
  opts: { isComponent?: boolean; compositionId?: string; compositionName?: string } = {},
): DiffResult {
  if (opts.isComponent && beforeSource === null) {
    return compileNewComponentFile(filePath, afterSource, snapshot, label);
  }

  const after = parseIronSvelte(filePath, afterSource);
  const before = beforeSource !== null ? parseIronSvelte(filePath, beforeSource) : null;

  // Build index of `before` nodes by ID (plus parent ID)
  interface BeforeEntry { node: ParsedNode; parentId: string | null }
  const beforeById = new Map<string, BeforeEntry>();
  const indexTree = (nodes: ParsedNode[], parentId: string | null) => {
    for (const n of nodes) {
      if (n.id) beforeById.set(n.id, { node: n, parentId });
      indexTree(n.children, n.id ?? parentId);
    }
  };
  if (before) indexTree(before.roots, null);

  // Collect all IDs still present in `after`
  const afterIds = new Set<string>();
  const collectIds = (nodes: ParsedNode[]) => {
    for (const n of nodes) {
      if (n.id) afterIds.add(n.id);
      collectIds(n.children);
    }
  };
  collectIds(after.roots);

  const opsLines: string[] = [];
  const deferred: string[] = [];
  const summary: string[] = [];
  let opCount = 0;
  let tmp = 0;
  const fresh = (p = "_n") => `${p}${++tmp}`;

  const declaredVars = new Set<string>();
  const varLines: string[] = [];

  // Bind existing `$state` / `$overrides` declarations & diff them
  const beforeDeclsById = new Map<string, ParsedDecl>();
  const beforeDeclsByName = new Map<string, ParsedDecl>();
  for (const d of before?.decls ?? []) {
    if (d.id) beforeDeclsById.set(d.id, d);
    beforeDeclsByName.set(d.name, d);
  }
  const seenDeclIds = new Set<string>();

  for (const d of after.decls) {
    const prev = (d.id ? beforeDeclsById.get(d.id) : undefined) ?? beforeDeclsByName.get(d.name);
    if (prev?.id) {
      seenDeclIds.add(prev.id);
      declaredVars.add(d.name);
      // Keep local JS identifier bound to the live `#id` so expressions like `target={ov}` or `inputs={{ pitch }}` ALWAYS work!
      varLines.push(`const ${d.name} = ${JSON.stringify(prev.id)};`);
      if (d.kind === "state" && prev.kind === "state" && (d.init ?? "").replace(/\s+/g, " ") !== (prev.init ?? "").replace(/\s+/g, " ")) {
        opsLines.push(`tx.setParam(${JSON.stringify(prev.id)}, (${d.init}));`);
        summary.push(`setParam ${prev.id} (${d.name})`);
        opCount++;
      }
    } else {
      declaredVars.add(d.name);
      if (d.kind === "overrides") {
        opsLines.push(`const ${d.name} = tx.createOverrides(page, ${JSON.stringify(d.docName ?? d.name)});`);
        opsLines.push(`__ids[${JSON.stringify(d.name)}] = ${d.name};`);
        summary.push(`createOverrides ${d.name}`);
      } else {
        opsLines.push(`const ${d.name} = tx.createParam(page, ${JSON.stringify(d.docName ?? d.name)}, (${d.init ?? "0"}));`);
        opsLines.push(`__ids[${JSON.stringify(d.name)}] = ${d.name};`);
        summary.push(`createParam ${d.name}`);
      }
      opCount++;
    }
  }
  for (const prev of before?.decls ?? []) {
    if (prev.id && !seenDeclIds.has(prev.id)) {
      opsLines.push(`tx.delete(${JSON.stringify(prev.id)});`);
      summary.push(`delete param ${prev.id}`);
      opCount++;
    }
  }

  // Pre-scan all markup variable names in `after` for forward-ref detection
  const allMarkupVars = new Set<string>();
  const scanVars = (nodes: ParsedNode[]) => {
    for (const n of nodes) {
      if (n.tag !== "Page" && n.tag !== "Component") {
        const v = identOf(n, "");
        if (v) allMarkupVars.add(v);
      }
      scanVars(n.children);
    }
  };
  scanVars(after.roots);

  // Also bind existing nodes that have a valid JS `name` / `ref` to their `#id` so newly added nodes can reference them
  const bindExistingVars = (nodes: ParsedNode[]) => {
    for (const n of nodes) {
      if (n.id && n.tag !== "Page" && n.tag !== "Component") {
        const v = identOf(n, "");
        if (v && !declaredVars.has(v)) {
          declaredVars.add(v);
          varLines.push(`const ${v} = ${JSON.stringify(n.id)};`);
        }
      }
      bindExistingVars(n.children);
    }
  };
  bindExistingVars(after.roots);

  const hasForwardRef = (exprCode: string): boolean => {
    for (const m of exprCode.matchAll(/\b([A-Za-z_$][\w$]*)\b/g)) {
      const id = m[1];
      if (allMarkupVars.has(id) && !declaredVars.has(id)) return true;
    }
    return false;
  };

  // Resolve a `CodeModel`'s effective source string for comparison
  const resolveModelSource = (node: ParsedNode, parsedFile: ParsedSvelteFile): string | null => {
    const runAttr = node.attrs.run;
    if (runAttr?.kind === "expr") {
      const ident = runAttr.code.trim();
      const vfsPath = parsedFile.modelImports.get(ident);
      if (vfsPath) {
        const f = snapshot.files.get(vfsPath);
        return f ? normalizeModelSource(f.content) : null;
      }
      return `EXPR:${ident}`;
    }
    if (node.attrs.source?.kind === "lit") return String(node.attrs.source.value);
    if (node.attrs.source?.kind === "expr") return `EXPR:${node.attrs.source.code.trim()}`;
    return null;
  };

  const emitCreate = (parentExpr: string, node: ParsedNode) => {
    const tag = node.tag;
    if (tag === "Page") {
      for (const ch of node.children) walkAfter(parentExpr, ch);
      return;
    }
    if (tag === "CodeModel" || tag === "Kernel") {
      const varName = identOf(node, fresh("_cm"));
      const decl = declaredVars.has(varName) ? fresh("_cm") : varName;
      declaredVars.add(decl);
      const nameJs = node.attrs.name ? valToJs(node.attrs.name) : JSON.stringify(decl);
      const inputsVal = node.attrs.inputs;
      const deferInputs = inputsVal?.kind === "expr" && hasForwardRef(inputsVal.code);
      const inputsJs = !deferInputs && inputsVal ? valToJs(inputsVal) : "{}";
      const srcExpr = node.attrs.run
        ? `__fnSource(${valToJs(node.attrs.run)})`
        : node.attrs.source
          ? valToJs(node.attrs.source)
          : '""';
      const extra: string[] = [];
      for (const k of ["x", "y", "width", "height"]) {
        if (node.attrs[k]) extra.push(`${k}: ${valToJs(node.attrs[k])}`);
      }
      opsLines.push(`const ${decl} = tx.createCodeModel(${parentExpr}, { name: ${nameJs}, inputs: ${inputsJs}, source: ${srcExpr}${extra.length ? ", " + extra.join(", ") : ""} });`);
      opsLines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      if (deferInputs && inputsVal) deferred.push(`tx.setCodeModel(${decl}, { inputs: ${valToJs(inputsVal)} });`);
      summary.push(`createCodeModel ${decl}`);
      opCount++;
      return;
    }
    if (tag === "Stack" || tag === "Grid") {
      const varName = identOf(node, fresh(tag === "Grid" ? "_grid" : "_stack"));
      const decl = declaredVars.has(varName) ? fresh("_box") : varName;
      declaredVars.add(decl);
      const optsList: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        if (LAYOUT_BOX_KEYS.has(k)) optsList.push([k, valToJs(v)]);
      }
      const method = tag === "Grid" ? "grid" : "stack";
      opsLines.push(`const ${decl} = tx.${method}(${parentExpr}, ${objExpr(optsList)});`);
      opsLines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      summary.push(`create ${tag} ${decl}`);
      opCount++;
      for (const ch of node.children) walkAfter(decl, ch);
      return;
    }
    if (tag === "Rect" || tag === "Text" || tag === "Ellipse" || tag === "Path" || tag === "Group") {
      const varName = identOf(node, fresh("_el"));
      const decl = declaredVars.has(varName) ? fresh("_el") : varName;
      declaredVars.add(decl);
      const propsList: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "ref" || k === "var" || k === "id") continue;
        propsList.push([k, valToJs(v)]);
      }
      if (tag === "Text" && node.text && !node.attrs.content) propsList.push(["content", JSON.stringify(node.text)]);
      opsLines.push(`const ${decl} = tx.createNode(${parentExpr}, ${JSON.stringify(tag.toLowerCase())}, ${objExpr(propsList)});`);
      opsLines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
      summary.push(`createNode ${tag} ${decl}`);
      opCount++;
      for (const ch of node.children) walkAfter(decl, ch);
      return;
    }
    // Placed component (`Slider`, `Plot`, `PlotLine`, `Stage`, `Cascade`, etc.)
    const defRef = STD_TAGS[tag]
      ? JSON.stringify(STD_TAGS[tag])
      : node.attrs.def
        ? valToJs(node.attrs.def)
        : after.compImports.has(tag)
          ? JSON.stringify(after.compImports.get(tag)!)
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
    opsLines.push(`const ${decl} = tx.place(${defRef}, ${parentExpr}, ${objExpr(boxOpts)});`);
    opsLines.push(`__ids[${JSON.stringify(decl)}] = ${decl};`);
    if (deferredIn.length) deferred.push(`tx.set(${decl}, ${objExpr(deferredIn)});`);
    summary.push(`place ${tag} ${decl}`);
    opCount++;
    for (const ch of node.children) walkAfter(decl, ch);
  };

  const walkAfter = (parentExpr: string, node: ParsedNode, parentIdForDiff: string | null = null) => {
    if (node.tag === "Page" || node.tag === "Component") {
      const rootId = node.id ?? opts.compositionId ?? null;
      const rootExpr = rootId ? JSON.stringify(rootId) : "page";
      for (const ch of node.children) walkAfter(rootExpr, ch, rootId);
      return;
    }

    if (!node.id || !beforeById.has(node.id)) {
      emitCreate(parentExpr, node);
      return;
    }

    const prev = beforeById.get(node.id)!;
    const idLit = JSON.stringify(node.id);

    // 1. Reparent if parent changed
    if (parentIdForDiff !== null && prev.parentId !== null && parentIdForDiff !== prev.parentId) {
      opsLines.push(`tx.reparent(${idLit}, ${parentExpr});`);
      summary.push(`reparent ${node.id} -> ${parentIdForDiff}`);
      opCount++;
    }

    // 2. Diff attributes
    if (node.tag === "CodeModel" || node.tag === "Kernel") {
      const cmPatch: string[] = [];
      const beforeInputs = normAttrKey(prev.node.attrs.inputs);
      const afterInputs = normAttrKey(node.attrs.inputs);
      if (beforeInputs !== afterInputs && node.attrs.inputs) {
        const expr = valToJs(node.attrs.inputs);
        if (node.attrs.inputs.kind === "expr" && hasForwardRef(node.attrs.inputs.code)) {
          deferred.push(`tx.setCodeModel(${idLit}, { inputs: ${expr} });`);
        } else {
          cmPatch.push(`inputs: ${expr}`);
        }
        summary.push(`update inputs ${node.id}`);
        opCount++;
      }
      const prevSrc = before ? resolveModelSource(prev.node, before) : null;
      const nextSrc = resolveModelSource(node, after);
      if (nextSrc !== null && nextSrc !== prevSrc) {
        const srcExpr = node.attrs.run
          ? `__fnSource(${valToJs(node.attrs.run)})`
          : node.attrs.source
            ? valToJs(node.attrs.source)
            : '""';
        cmPatch.push(`source: ${srcExpr}`);
        summary.push(`update source ${node.id}`);
        opCount++;
      }
      if (cmPatch.length) {
        opsLines.push(`tx.setCodeModel(${idLit}, { ${cmPatch.join(", ")} });`);
      }
      // Also diff box attrs on CodeModel (x, y, width, height, name)
      const boxDiff: [string, string][] = [];
      for (const k of ["name", "x", "y", "width", "height"]) {
        if (normAttrKey(node.attrs[k]) !== normAttrKey(prev.node.attrs[k]) && node.attrs[k]) {
          boxDiff.push([k, valToJs(node.attrs[k])]);
        }
      }
      if (boxDiff.length) {
        opsLines.push(`tx.set(${idLit}, ${objExpr(boxDiff)});`);
        summary.push(`patch ${node.id} (${boxDiff.map(([k]) => k).join(",")})`);
        opCount++;
      }
    } else {
      const changed: [string, string][] = [];
      const deferredChanged: [string, string][] = [];
      for (const [k, v] of Object.entries(node.attrs)) {
        if (k === "id" || k === "ref" || k === "var" || k === "def" || k === "overrides") continue;
        if (normAttrKey(v) !== normAttrKey(prev.node.attrs[k])) {
          if (v.kind === "expr" && hasForwardRef(v.code)) deferredChanged.push([k, valToJs(v)]);
          else changed.push([k, valToJs(v)]);
        }
      }
      if (node.tag === "Text" && node.text && node.text !== prev.node.text && !node.attrs.content) {
        changed.push(["content", JSON.stringify(node.text)]);
      }
      if (changed.length) {
        opsLines.push(`tx.set(${idLit}, ${objExpr(changed)});`);
        summary.push(`patch ${node.id} (${changed.map(([k]) => k).join(",")})`);
        opCount++;
      }
      if (deferredChanged.length) {
        deferred.push(`tx.set(${idLit}, ${objExpr(deferredChanged)});`);
        summary.push(`patch(deferred) ${node.id} (${deferredChanged.map(([k]) => k).join(",")})`);
        opCount++;
      }
    }

    // 3. Recurse into children
    for (const ch of node.children) walkAfter(idLit, ch, node.id);
  };

  for (const r of after.roots) walkAfter("page", r, opts.compositionId ?? null);

  // 4. Delete any `before` IDs removed in `after` (skipping descendants of already-deleted ancestors)
  const deleted = new Set<string>();
  const isAncestorDeleted = (id: string): boolean => {
    let cur = beforeById.get(id)?.parentId ?? null;
    while (cur) {
      if (deleted.has(cur)) return true;
      cur = beforeById.get(cur)?.parentId ?? null;
    }
    return false;
  };
  for (const [id, entry] of beforeById) {
    if (entry.node.tag === "Page" || entry.node.tag === "Component") continue;
    if (!afterIds.has(id) && !isAncestorDeleted(id)) {
      deleted.add(id);
      opsLines.push(`tx.delete(${JSON.stringify(id)});`);
      summary.push(`delete ${id} (${entry.node.tag})`);
      opCount++;
    }
  }

  if (opCount === 0) {
    return { opCount: 0, script: "", summary: [] };
  }

  const targetComp = opts.compositionName ?? filePath.replace(/\.iron\.svelte$|\.svelte$/, "");
  const fullScript = [
    `const __idx = await iron.index();`,
    `const __comp = __idx.compositions.find((c) => c.name.toLowerCase() === ${JSON.stringify(targetComp.toLowerCase())})?.id ?? __idx.compositions.find((c) => c.dims === "2d")?.id;`,
    `const tx = await iron.tx();`,
    `const page = ${opts.compositionId ? JSON.stringify(opts.compositionId) : `__comp ?? tx.createComposition(${JSON.stringify(targetComp)}, "2d")`};`,
    `const __ids = {};`,
    ...HELPER_PREAMBLE,
    ...emitModelImportBindings(after, snapshot),
    ...after.prelude,
    ...varLines,
    ...opsLines,
    ...deferred,
    `const __res = await tx.commit(${JSON.stringify(label)});`,
    `const ids = Object.fromEntries(Object.entries(__ids).map(([k, v]) => [k, typeof v === "string" ? v : v.id]));`,
    `return { ...__res, ids };`,
  ].join("\n");

  return { opCount, script: fullScript, summary };
}
