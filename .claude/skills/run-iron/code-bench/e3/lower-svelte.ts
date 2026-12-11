/**
 * Svelte 5 dialect -> Iron `tx.*` lowerer (uses `svelte/compiler` `parse()` front-end only).
 */
import { parse } from "svelte/compiler";
import ts from "typescript";
import { irToTxScript, type ExprVal, type IrDoc, type IrNode } from "./lower-shared";

const camel = (s: string) => s.replace(/-([a-z])/g, (_, c) => c.toUpperCase());

function stripTsExpr(code: string): string {
  const out = ts.transpileModule(`const __e = (${code});`, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext },
  }).outputText.trim();
  const m = out.match(/^const __e = \(([\s\S]*)\);?$/);
  return m ? m[1] : out.replace(/^const __e = /, "").replace(/;$/, "");
}

function stripTsStmt(code: string): string {
  return ts.transpileModule(code, {
    compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext },
  }).outputText.trim();
}

export function lowerSvelteToTx(source: string, label = "svelte edit"): string {
  let ast: any;
  try {
    ast = parse(source, { modern: true });
  } catch (e: any) {
    throw new Error(`Svelte parse error: ${e?.message ?? e}`);
  }
  if (ast.css) {
    throw new Error("<style> blocks are not supported in Iron (no CSS cascade). Style elements directly with props or style: directives (e.g. gap={16}, style:padding={16}).");
  }

  const ir: IrDoc = { prelude: [], params: [], overrides: [], roots: [] };

  // 1. Parse <script> block
  if (ast.instance?.content?.body) {
    for (const stmt of ast.instance.content.body) {
      if (stmt.type === "ImportDeclaration") continue; // drop `import ... from "iron"`
      const raw = source.slice(stmt.start, stmt.end);
      if (/\$(effect|props)\b/.test(raw) && raw.includes("$effect")) {
        throw new Error("$effect is not supported in Iron. Put side effects in button/drag actions.");
      }
      if (stmt.type === "VariableDeclaration" && stmt.declarations?.length === 1) {
        const decl = stmt.declarations[0];
        if (decl.id?.type === "Identifier" && decl.init?.type === "CallExpression" && decl.init.callee?.type === "Identifier") {
          const callee = decl.init.callee.name;
          if (callee === "$state") {
            const arg = decl.init.arguments?.[0];
            const initCode = arg ? stripTsExpr(source.slice(arg.start, arg.end)) : "0";
            ir.params.push({ name: decl.id.name, init: initCode });
            continue;
          }
          if (callee === "$overrides") {
            ir.overrides.push({ name: decl.id.name });
            continue;
          }
        }
      }
      const jsStmt = stripTsStmt(raw);
      if (jsStmt) ir.prelude.push(jsStmt);
    }
  }

  // 2. Walk template AST
  function convertAttrVal(attr: any): ExprVal {
    if (attr.value === true) return { kind: "lit", value: true };
    if (Array.isArray(attr.value)) {
      if (attr.value.length === 1 && attr.value[0].type === "Text") {
        return { kind: "lit", value: attr.value[0].data };
      }
      if (attr.value.length === 1 && attr.value[0].type === "ExpressionTag") {
        const e = attr.value[0].expression;
        return { kind: "expr", code: stripTsExpr(source.slice(e.start, e.end)) };
      }
      // Interpolated string: build template literal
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

  function walkNodes(nodes: any[]): IrNode[] {
    const out: IrNode[] = [];
    for (const n of nodes ?? []) {
      if (n.type === "Text" || n.type === "Comment") continue;
      if (n.type === "Component" || n.type === "RegularElement") {
        const tag = n.name === "div" ? "Stack" : n.name === "span" || n.name === "p" ? "Text" : n.name;
        const attrs: Record<string, ExprVal> = {};
        for (const a of n.attributes ?? []) {
          if (a.type === "Attribute") {
            if (a.name === "class") {
              throw new Error(`class=... is not supported (no CSS cascade). Use props or style: directives like flexDirection="row", gap={16}, padding={16}.`);
            }
            attrs[camel(a.name)] = convertAttrVal(a);
          } else if (a.type === "StyleDirective") {
            const prop = camel(a.name);
            attrs[prop] = convertAttrVal(a);
          } else if (a.type === "BindDirective") {
            const expr = a.expression ? source.slice(a.expression.start, a.expression.end).trim() : a.name;
            if (a.name === "this" || a.name === "ref") attrs.ref = { kind: "lit", value: expr };
            else attrs[camel(a.name)] = { kind: "expr", code: stripTsExpr(expr) };
          } else if (a.type === "OnDirective") {
            const expr = a.expression ? stripTsExpr(source.slice(a.expression.start, a.expression.end)) : "undefined";
            attrs[`on${a.name}`] = { kind: "expr", code: expr };
          } else {
            throw new Error(`Unsupported Svelte directive ${a.type} on <${n.name}>.`);
          }
        }
        const children = walkNodes(n.fragment?.nodes ?? []);
        let text: string | undefined;
        if (children.length === 0 && n.fragment?.nodes?.length) {
          const txt = n.fragment.nodes.filter((c: any) => c.type === "Text").map((c: any) => c.data).join("").trim();
          if (txt) text = txt;
        }
        out.push({ tag, attrs, children, text });
      } else if (n.type === "RenderTag") {
        out.push({ tag: "Slot", attrs: { name: { kind: "lit", value: "default" } }, children: [] });
      } else if (n.type === "IfBlock" || n.type === "EachBlock") {
        throw new Error(`Top-level {#${n.type === "IfBlock" ? "if" : "each"}} is for reactive template repeats/conditionals; for dynamic scenes use <CodeModel run={...}/> or static component composition.`);
      }
    }
    return out;
  }

  ir.roots = walkNodes(ast.fragment?.nodes ?? []);
  return irToTxScript(ir, label);
}
