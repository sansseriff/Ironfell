/**
 * TSX dialect -> Iron `tx.*` lowerer (uses official TypeScript 5.7 TSX AST parser).
 */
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

export function lowerTsxToTx(source: string, label = "tsx edit"): string {
  const sf = ts.createSourceFile("doc.tsx", source, ts.ScriptTarget.ESNext, true, ts.ScriptKind.TSX);
  // Check for syntax diagnostics
  const diags = (sf as any).parseDiagnostics as ts.Diagnostic[] | undefined;
  if (diags && diags.length) {
    const msg = diags.map((d) => ts.flattenDiagnosticMessageText(d.messageText, " ")).join("; ");
    throw new Error(`TSX parse error: ${msg}`);
  }

  const ir: IrDoc = { prelude: [], params: [], overrides: [], roots: [] };

  function slice(node: ts.Node): string {
    return source.slice(node.getStart(sf), node.getEnd());
  }

  function convertJsxNode(node: ts.Node): IrNode[] {
    if (ts.isParenthesizedExpression(node)) return convertJsxNode(node.expression);
    if (ts.isJsxFragment(node)) {
      return node.children.flatMap((c) => convertJsxNode(c));
    }
    if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node)) {
      const opening = ts.isJsxElement(node) ? node.openingElement : node;
      const rawTag = opening.tagName.getText(sf);
      const tag = rawTag === "div" ? "Stack" : rawTag === "span" || rawTag === "p" ? "Text" : rawTag;
      const attrs: Record<string, ExprVal> = {};

      for (const prop of opening.attributes.properties) {
        if (!ts.isJsxAttribute(prop)) {
          throw new Error(`Spread attributes ({...}) are not supported on <${rawTag}> in Iron TSX.`);
        }
        const name = prop.name.getText(sf);
        if (name === "className" || name === "class") {
          throw new Error(`className/class is not supported (no CSS cascade). Use CSS props directly like flexDirection="row", gap={16}, padding={16}.`);
        }
        if (!prop.initializer) {
          attrs[camel(name)] = { kind: "lit", value: true };
        } else if (ts.isStringLiteral(prop.initializer)) {
          attrs[camel(name)] = { kind: "lit", value: prop.initializer.text };
        } else if (ts.isJsxExpression(prop.initializer) && prop.initializer.expression) {
          const expr = prop.initializer.expression;
          // Flatten `style={{ gap: 16, padding: 12 }}` directly into element CSS props!
          if (name === "style" && ts.isObjectLiteralExpression(expr)) {
            for (const sp of expr.properties) {
              if (ts.isPropertyAssignment(sp)) {
                const sk = camel(sp.name.getText(sf).replace(/^['"]|['"]$/g, ""));
                if (ts.isStringLiteral(sp.initializer)) attrs[sk] = { kind: "lit", value: sp.initializer.text };
                else if (ts.isNumericLiteral(sp.initializer)) attrs[sk] = { kind: "lit", value: Number(sp.initializer.text) };
                else attrs[sk] = { kind: "expr", code: stripTsExpr(slice(sp.initializer)) };
              }
            }
          } else if (ts.isStringLiteral(expr)) {
            attrs[camel(name)] = { kind: "lit", value: expr.text };
          } else if (ts.isNumericLiteral(expr)) {
            attrs[camel(name)] = { kind: "lit", value: Number(expr.text) };
          } else if (expr.kind === ts.SyntaxKind.TrueKeyword) {
            attrs[camel(name)] = { kind: "lit", value: true };
          } else if (expr.kind === ts.SyntaxKind.FalseKeyword) {
            attrs[camel(name)] = { kind: "lit", value: false };
          } else {
            attrs[camel(name)] = { kind: "expr", code: stripTsExpr(slice(expr)) };
          }
        }
      }

      const children: IrNode[] = [];
      let text: string | undefined;
      if (ts.isJsxElement(node)) {
        const textParts: string[] = [];
        for (const ch of node.children) {
          if (ts.isJsxText(ch)) {
            const t = ch.getText(sf).trim();
            if (t) textParts.push(t);
          } else if (ts.isJsxElement(ch) || ts.isJsxSelfClosingElement(ch) || ts.isJsxFragment(ch)) {
            children.push(...convertJsxNode(ch));
          } else if (ts.isJsxExpression(ch) && ch.expression) {
            const cText = ch.expression.getText(sf).trim();
            if (cText === "children" || cText === "props.children") {
              children.push({ tag: "Slot", attrs: { name: { kind: "lit", value: "default" } }, children: [] });
            } else {
              // e.g. <Text>{title}</Text>
              attrs.content = { kind: "expr", code: stripTsExpr(slice(ch.expression)) };
            }
          }
        }
        if (children.length === 0 && textParts.length) text = textParts.join(" ");
      }
      return [{ tag, attrs, children, text }];
    }
    return [];
  }

  for (const stmt of sf.statements) {
    if (ts.isImportDeclaration(stmt)) continue;
    if (ts.isExportAssignment(stmt)) {
      ir.roots.push(...convertJsxNode(stmt.expression));
      continue;
    }
    if (ts.isExpressionStatement(stmt)) {
      const inner = ts.isParenthesizedExpression(stmt.expression) ? stmt.expression.expression : stmt.expression;
      if (ts.isJsxElement(inner) || ts.isJsxSelfClosingElement(inner) || ts.isJsxFragment(inner)) {
        ir.roots.push(...convertJsxNode(inner));
        continue;
      }
    }
    if (ts.isFunctionDeclaration(stmt) && stmt.modifiers?.some((m) => m.kind === ts.SyntaxKind.DefaultKeyword) && stmt.body) {
      // `export default function Page() { ... return (<.../>); }`
      for (const s of stmt.body.statements) {
        if (ts.isReturnStatement(s) && s.expression) {
          ir.roots.push(...convertJsxNode(s.expression));
        } else {
          const js = stripTsStmt(slice(s));
          if (js) ir.prelude.push(js);
        }
      }
      continue;
    }
    if (ts.isVariableStatement(stmt) && stmt.declarationList.declarations.length === 1) {
      const decl = stmt.declarationList.declarations[0];
      if (ts.isIdentifier(decl.name) && decl.initializer && ts.isCallExpression(decl.initializer) && ts.isIdentifier(decl.initializer.expression)) {
        const fn = decl.initializer.expression.text;
        if (fn === "state" || fn === "$state") {
          const arg = decl.initializer.arguments[0];
          ir.params.push({ name: decl.name.text, init: arg ? stripTsExpr(slice(arg)) : "0" });
          continue;
        }
        if (fn === "overridesRecord" || fn === "$overrides") {
          ir.overrides.push({ name: decl.name.text });
          continue;
        }
      }
    }
    const jsStmt = stripTsStmt(slice(stmt));
    if (jsStmt) ir.prelude.push(jsStmt);
  }

  return irToTxScript(ir, label);
}
