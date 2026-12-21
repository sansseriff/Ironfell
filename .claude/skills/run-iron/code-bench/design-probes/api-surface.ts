/**
 * What the agent's public surface says and allows about colour, theme and flex
 * layout, read from the sources that build it (no browser, no model):
 *
 *   bun .claude/skills/run-iron/code-bench/design-probes/api-surface.ts [--json]
 *
 * Each finding's verdict is computed from what the source contains now, with the
 * file and line it rests on, so closing a gap flips the verdict here without
 * editing this file. The browser smoke (design-smoke.ts) measures what these
 * paths actually do; this survey says whether an agent can find and name them.
 */
import { readFileSync, readdirSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { hueName, toRgb, type Finding, type Verdict } from "./measure";

export const ROOT = resolve(import.meta.dir, "../../../../..");

export interface Evidence { file: string; line: number; text: string }
export interface ApiFinding extends Finding { evidence: { at: Evidence[]; [k: string]: unknown } }

const text = (rel: string) => readFileSync(join(ROOT, rel), "utf8");

/** Lines of `rel` matching `re` (first `limit`), as evidence. */
function grep(rel: string, re: RegExp, limit = 3, within?: [number, number]): Evidence[] {
  const lines = text(rel).split("\n"), out: Evidence[] = [];
  const [lo, hi] = within ?? [0, lines.length];
  for (let i = lo; i < hi && out.length < limit; i++) if (re.test(lines[i])) out.push({ file: rel, line: i + 1, text: lines[i].trim().slice(0, 200) });
  return out;
}

/** The [start, end) line range of a template literal `export const NAME = ...\`` up to its closing "`;" line. */
function block(rel: string, name: string): [number, number] {
  const lines = text(rel).split("\n");
  const start = lines.findIndex((l) => l.startsWith(`export const ${name}`));
  if (start < 0) return [0, 0];
  let end = start + 1;
  while (end < lines.length && !/^`;\s*$/.test(lines[end])) end++;
  return [start, end + 1];
}
const slice = (rel: string, [a, b]: [number, number]) => text(rel).split("\n").slice(a, b).join("\n");

const PROMPT = "src-ui/model/code-prompt.ts";
const TOOLS = "src-ui/model/code-tools.ts";
const SCENE = "src-ui/model/scene.ts";
const STANDARD = "core/iron_document/src/standard.rs";
const PALETTE = "core/iron_document/src/palette.rs";
const STD = "core/iron_document/src/std";
const LAYOUT = "core/iron_document/src/layout.rs";
const PROTOCOL = "src-ui/runtime/protocol.generated.ts";

export function builtInTokens(): { name: string; light: string; dark: string; line: number }[] {
  return text(PALETTE).split("\n").flatMap((l, i) => {
    const m = /^\s*\("([\w-]+)",\s*"(#[0-9a-f]{6})",\s*"(#[0-9a-f]{6})"\)/i.exec(l);
    return m ? [{ name: m[1], light: m[2], dark: m[3], line: i + 1 }] : [];
  });
}

/** The colour ports and drawn colours of each standard component's markup. */
export function stdColour(): { key: string; file: string; colourPorts: string[]; tokens: string[]; literals: string[]; input: boolean }[] {
  return readdirSync(join(ROOT, STD)).filter((f) => f.endsWith(".xml")).sort().map((f) => {
    const src = text(`${STD}/${f}`);
    const ports = [...src.matchAll(/<port_spec[^>]*name="(\w+)"[^>]*datatype="[^"]*color[^"]*"/g)].map((m) => m[1]);
    return {
      key: f.replace(/\.xml$/, ""), file: `${STD}/${f}`, colourPorts: ports,
      tokens: [...new Set([...src.matchAll(/@([a-z][\w-]*)/g)].map((m) => m[1]))],
      literals: [...new Set([...src.matchAll(/#[0-9a-f]{6}\b/gi)].map((m) => m[0]))],
      input: /context\.name="std:(input|field)"/.test(src),
    };
  });
}

export function survey(): ApiFinding[] {
  const dts = block(PROMPT, "IRON_D_TS"), idioms = block(PROMPT, "IDIOMS"), rule = block(PROMPT, "CODE_RULE");
  const dtsText = slice(PROMPT, dts), idiomText = slice(PROMPT, idioms), ruleText = slice(PROMPT, rule);
  const examples = [...text(STANDARD).matchAll(/example: "((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
  const tokens = builtInTokens();
  const tok = (n: string) => tokens.find((t) => t.name === n);
  const std = stdColour();
  const slider = std.find((s) => s.key === "slider");
  const sliderSrc = text(`${STD}/slider.xml`);
  const out: ApiFinding[] = [];
  const add = (f: Omit<ApiFinding, "evidence"> & { evidence: ApiFinding["evidence"] }) => out.push(f);
  const v = (cond: boolean, yes: Verdict, no: Verdict) => (cond ? yes : no);

  // ---- slider colour ---------------------------------------------------------------
  const defaultExpr = /slider\.color="([^"]*)"/.exec(sliderSrc)?.[1] ?? "";
  const defaultToken = /: @([\w-]+)\}?$/.exec(defaultExpr.replace(/\}$/, ""))?.[1] ?? /@([\w-]+)/.exec(defaultExpr)?.[1] ?? "";
  const accent = tok(defaultToken);
  const own = tokens.filter((t) => /^slider-accent$/.test(t.name));
  add({
    id: "slider-default-accent", concern: "slider-colour", verdict: defaultToken === "accent" && !own.length ? "ok" : "observed",
    summary: accent
      ? `std:slider draws its level in @${defaultToken} unless color is given: light ${accent.light} (${hueName(toRgb(accent.light)!)}), dark ${accent.dark} (${hueName(toRgb(accent.dark)!)})${defaultToken === "accent" ? ", the theme's accent, as a primary button is" : ""}. The hover highlight uses the same slider.color.`
      : `std:slider's default level colour ${defaultExpr} names no built-in token`,
    evidence: { at: [...grep(`${STD}/slider.xml`, /slider\.color=/), ...(accent ? [{ file: PALETTE, line: accent.line, text: `("${accent.name}", "${accent.light}", "${accent.dark}")` }] : []), ...grep("core/iron_document/src/facet.rs", /color: Color = Slot::bound\(crate::expr::Expr::parse\("@/), ...grep("engine-bevy/src/bevy_app/select.rs", /leaf\("slider\.color"\)/)], default: defaultExpr },
  });
  const sliderExamples = [...examples, idiomText].filter((e) => /std:slider/.test(e));
  const showsColour = sliderExamples.some((e) => /std:slider[^;]*\bcolor\s*:/.test(e));
  add({
    id: "slider-colour-port", concern: "slider-colour",
    verdict: !slider?.colourPorts.includes("color") ? "gap-api" : showsColour ? "ok" : "gap-docs",
    summary: !slider?.colourPorts.includes("color")
      ? "std:slider has no colour input"
      : showsColour ? `std:slider takes color (a colour or @token); ${sliderExamples.filter((e) => /std:slider[^;]*\bcolor\s*:/.test(e)).length} of the ${sliderExamples.length} slider examples in the prompt and catalogue pass it.`
      : `std:slider takes color (a colour or @token, via iron.library.describe), but none of the ${sliderExamples.length} slider examples in the prompt and catalogue pass it, so the default accent is what agents get.`,
    evidence: { at: [...grep(`${STD}/slider.xml`, /name="color"/), ...grep(PROMPT, /std:slider/, 2, idioms), ...grep(STANDARD, /key: "slider"/)] },
  });
  const trackPort = slider?.colourPorts.some((p) => /track|thumb/.test(p)) ?? false;
  add({
    id: "slider-track-thumb-ports", concern: "slider-colour", verdict: v(trackPort, "ok", "gap-api"),
    summary: trackPort ? `std:slider takes ${slider?.colourPorts.join(", ")}: level, track and thumb colours as inputs (a colour or @token), so a design restyles it without tx.override.` : "std:slider exposes only the level colour; track (@slider-track) and thumb (@slider-thumb) are template leaves, reachable only by tx.override(slider, 'slider', { 'slider.track_color': ... }) or by editing the document's tokens. The smoke measures whether that override renders.",
    evidence: { at: [...grep("core/iron_document/src/facet.rs", /track_color: Color|thumb_color: Color/, 2)], ports: slider?.colourPorts },
  });
  const inputs = std.filter((s) => s.input && s.key !== "slider");
  const noColour = inputs.filter((s) => s.colourPorts.length === 0);
  add({
    id: "input-colour-ports", concern: "slider-colour", verdict: v(noColour.length === 0, "ok", "gap-api"),
    summary: `Other standard inputs: ${inputs.map((s) => `std:${s.key} [${s.colourPorts.join(", ") || "no colour input"}; draws ${s.tokens.map((t) => "@" + t).join(" ")}]`).join("; ")}. ${noColour.length ? "Their tokens follow the theme, but a design cannot give them an accent without forking." : "Each takes a colour or @token; without one it draws the theme's."}`,
    evidence: { at: noColour.length ? noColour.flatMap((s) => grep(s.file, /<template/, 1)) : inputs.flatMap((s) => grep(s.file, /name="color"/, 1)) },
  });
  const literalHex = [idiomText, ...examples].join("\n").match(/#[0-9a-f]{6}\b/gi) ?? [];
  const tokenUse = [idiomText, ...examples].join("\n").match(/['"]@[a-z][\w-]*['"]/g) ?? [];
  const orange = literalHex.filter((h) => hueName(toRgb(h)!) === "orange" || hueName(toRgb(h)!) === "brown");
  add({
    id: "example-colours", concern: "theme-tokens", verdict: tokenUse.length > 0 && literalHex.length === 0 ? "ok" : tokenUse.length > 0 ? "observed" : "gap-docs",
    summary: `The prompt's idioms and catalogue examples use ${literalHex.length} literal hex colours${orange.length ? ` (${orange.length} orange: ${[...new Set(orange)].join(", ")})` : ""} and ${tokenUse.length} @token colours. Agents copy these.`,
    evidence: { at: [...grep(PROMPT, /#[0-9a-f]{6}\b/i, 3, idioms), ...grep(PROMPT, /'@series-1'/, 2, idioms)], literals: [...new Set(literalHex)], tokens: tokenUse },
  });

  // ---- theme tokens ------------------------------------------------------------------
  const dtsToken = /['"]@[a-z][\w-]*['"]/.test(dtsText) || /\btoken/i.test(dtsText);
  add({
    id: "token-syntax-documented", concern: "theme-tokens", verdict: v(dtsToken, "ok", "gap-docs"),
    summary: dtsToken ? `iron.d.ts documents '@name' colours and names the built-ins (${tokens.filter((t) => dtsText.includes(`'@${t.name}'`)).length} of ${tokens.length} by name, the series as a range).` : `iron.d.ts never shows the '@name' colour syntax or lists token names; only CODE_RULE says "${/a colour to a token/.test(ruleText) ? "a colour to a token" : "…"}". The planner does accept '@accent' in createNode/set props and place inputs.`,
    evidence: { at: [...grep(PROMPT, /a colour to a token/, 1), ...grep(PROMPT, /^\/\/ COLOURS:/, 1, dts), ...grep("core/iron_document/src/markup.rs", /starts_with\('@'\)/, 1), ...grep("core/iron_document/src/compose.rs", /starts_with\('@'\)/, 1)] },
  });
  const ironStart = dtsText.indexOf("declare const iron"), ironText = dtsText.slice(ironStart, dtsText.indexOf("\n};\n", ironStart));
  const listApi = /^\s+\w*(token|theme|palette)\w*\s*[(:]/im.test(ironText);
  add({
    id: "token-list-api", concern: "theme-tokens", verdict: v(listApi, "ok", "gap-api"),
    summary: listApi ? "iron.tokens() lists every token with its light and dark colour, and the theme shown." : `No iron.* read names tokens or their light/dark values; an agent must guess names (${tokens.length} built-ins: ${tokens.map((t) => t.name).join(", ")}) or use iron.find({ type: 'token', leaves: true }).`,
    evidence: { at: [...tokens.slice(0, 1).map((t) => ({ file: PALETTE, line: t.line, text: t.name })), ...grep(PROMPT, /^\s+tokens\(\): Promise/, 1, dts)], builtIns: tokens },
  });
  const txStart = dtsText.indexOf("interface Tx {"), txText = dtsText.slice(txStart, dtsText.indexOf("\n}\n", txStart));
  const createApi = /^\s+\w*(token|palette|theme)\w*\s*\(/im.test(txText);
  add({
    id: "token-create-api", concern: "theme-tokens", verdict: v(createApi, "ok", "gap-api"),
    summary: createApi ? "tx.token(name, { light, dark }) makes a token (and the palette, with the built-in theme) or recolours one." : "Tx has no token constructor. tx.createNode(paletteId, 'token', { name, 'token.light', 'token.dark' }) is the only route, it is undocumented, and the palette exists only after the first built-in @token use. The smoke measures it.",
    evidence: { at: [...grep(PALETTE, /pub fn add_ops/, 1), ...grep(PROMPT, /^\s+token\(name: string/, 1, dts)] },
  });
  const capture = text(PROTOCOL).split("\n").find((l) => /interface CaptureOptions|CaptureOptions\s*=/.test(l)) ?? "";
  const themeOpt = /\b(theme|dark|appearance)\b/i.test(dtsText) || /\b(theme|dark)\b/.test(capture);
  add({
    id: "theme-preview-api", concern: "theme-tokens", verdict: v(themeOpt, "ok", "gap-api"),
    summary: themeOpt ? "iron.capture and tx.preview take theme: 'light' | 'dark'; another theme than the app's is drawn in a throwaway copy, so the app never switches." : "An agent cannot capture or preview the other theme: iron.capture/tx.preview take no theme option and nothing in iron.* switches it. It cannot check its own dark-mode result.",
    evidence: { at: [...grep(PROTOCOL, /CaptureOptions/, 1), ...grep("src-ui/model/capture.d.ts", /theme\?: 'light' \| 'dark'/, 1), ...grep("src-ui/runtime/document_client.svelte.ts", /private async themedPicture/, 1)] },
  });
  const sceneToken = /'@'|"@"|startsWith\('@'\)|\^@/.test(text(SCENE));
  add({
    id: "code-model-token-colours", concern: "theme-tokens", verdict: v(sceneToken, "ok", "gap-api"),
    summary: sceneToken ? "Code-model scene colours accept '@name': the model's _ui input carries the theme's token colours, so a switch reruns it." : "Code-model scene items take CSS colours only: hexColour('@accent') throws, so a generated drawing cannot follow the theme by naming a token.",
    evidence: { at: grep(SCENE, /export function hexColour|is not a theme token/, 2) },
  });
  const outToken = /case 'token'/.test(text(TOOLS));
  add({
    id: "token-as-model-input", concern: "theme-tokens", verdict: v(outToken, "ok", "gap-api"),
    summary: outToken ? "tx.out(token) and a token as a code-model input read its colour in the theme shown." : "tx.out(token) throws (it reads placed parts, code models and params), so a code model cannot take a token as an input. A param bound to '@accent' is the untested workaround the smoke measures.",
    evidence: { at: grep(TOOLS, /out\(\) reads placed components, code models|case 'token'/, 2) },
  });

  // ---- flex usage and sizing -----------------------------------------------------------
  const flexDecl = ["stack(parent", "grid(parent", "flexGrow", "alignSelf", "maxWidth"].filter((s) => dtsText.includes(s));
  const alignDefault = /layout\.align': normAlign\(o\.alignItems \?\? '(\w+)'\)/.exec(text(TOOLS))?.[1] ?? "?";
  add({
    id: "flex-in-sdk", concern: "flex-usage", verdict: v(flexDecl.length >= 4, "ok", "gap-api"),
    summary: `iron.d.ts declares ${flexDecl.join(", ")}. tx.stack defaults alignItems to '${alignDefault}'${alignDefault === "stretch" ? ", as CSS does: children without a width take the stack's" : " (not CSS's stretch), so children keep their own widths unless asked"}.`,
    evidence: { at: [...grep(PROMPT, /stack\(parent: NodeRef/, 1, dts), ...grep(TOOLS, /layout\.align': normAlign\(o\.alignItems \?\? '/, 1)] },
  });
  const stacks = (idiomText.match(/tx\d?\.(stack|grid)\(/g) ?? []).length;
  const absolute = (idiomText.match(/\b(x|cx|y|cy): \d+/g) ?? []).length;
  const growUse = [idiomText, ...examples].join("\n").match(/flexGrow|alignSelf/g)?.length ?? 0;
  add({
    id: "flex-in-idioms", concern: "flex-usage", verdict: v(growUse > 0 && /flexDirection: 'row'/.test(idiomText), "ok", "gap-docs"),
    summary: `Idioms: ${stacks} tx.stack/grid calls, ${absolute} literal x/y coordinates (the root's, and points inside model drawings), ${growUse} flexGrow/alignSelf uses across idioms and catalogue examples${/flexDirection: 'row'/.test(idiomText) ? "; IDIOM 1 nests a row in a column, with a flexGrow column beside a fixed one" : ". Nothing shows a row that shares its width or a nested row-in-column"}.`,
    evidence: { at: [...grep(PROMPT, /tx\.stack\((page|root|row|controls)/, 3, idioms)] },
  });
  const modelSig = grep(PROMPT, /createCodeModel\(parent: NodeRef, o: /, 1, dts);
  const modelFlex = modelSig.some((e) => /flexGrow|BoxOpts|width/.test(e.text));
  add({
    id: "code-model-flex", concern: "flex-sizing", verdict: v(modelFlex, "ok", "gap-api"),
    summary: modelFlex ? "createCodeModel takes BoxOpts (width, height, flexGrow, alignSelf): its scene box is laid out like any item, and run reads what it got as ui.size." : "A code model in a stack takes the size its run returns (size: [w, h]) and nothing else: createCodeModel has no flexGrow/alignSelf, layout never stretches its scene group, and run() is never told the width it was given. A defineComponent kernel reads c.size.width instead (the working pattern).",
    evidence: { at: [...modelSig, ...grep(LAYOUT, /Some\("group"\) if store\.tree\(\)\.has\(id, FacetKind::Size\) && store\.tree\(\)\.has\(id, FacetKind::Repeat\)/, 1), ...grep(PROMPT, /size: \{ width: number; height: number \};/, 1)] },
  });
  const labelAbove = /name="label"[^>]*y="-\d+/.test(sliderSrc), valueRight = /name="value"[^>]*x="\{= \$T\.size\.w \+/.test(sliderSrc);
  add({
    id: "slider-draws-outside-box", concern: "flex-sizing", verdict: v(!(labelAbove || valueRight), "ok", "observed"),
    summary: labelAbove || valueRight ? `std:slider's box is its track only: ${labelAbove ? "the label is drawn above it (y < 0)" : ""}${labelAbove && valueRight ? " and " : ""}${valueRight ? "the readout right of it (x > width)" : ""}. A stack reserves the box, so neighbours may sit under them; the smoke measures by how much.`
      : "std:slider lays out a header (label, wrapping, and value) over its track inside its own box; a stack reserves all of it.",
    evidence: { at: grep(`${STD}/slider.xml`, /<text name="(label|value)"|<group name="(body|header)"/, 3) },
  });
  const button = text(`${STD}/button.xml`);
  const fixedLabel = /text\.sizing="fixed"/.test(button);
  add({
    id: "button-label-fit", concern: "flex-sizing", verdict: v(!fixedLabel, "ok", "observed"),
    summary: fixedLabel ? `std:button is ${/size\.w="(\d+)"/.exec(button)?.[1]} px wide unless given width, with its label in a fixed box: a longer label cannot grow it. The smoke measures overflow.` : "std:button hugs its label (a padded row); given a width, or stretched, its label wraps inside it.",
    evidence: { at: grep(`${STD}/button.xml`, /<template|text\.sizing|layout\.mode/, 2) },
  });
  return out;
}

if (import.meta.main) {
  const found = survey();
  if (process.argv.includes("--json")) console.log(JSON.stringify(found, null, 2));
  else for (const f of found) {
    console.log(`${f.verdict.padEnd(13)} ${f.id}\n  ${f.summary}`);
    for (const e of f.evidence.at) console.log(`  ${relative(ROOT, join(ROOT, e.file))}:${e.line}  ${e.text}`);
  }
}
