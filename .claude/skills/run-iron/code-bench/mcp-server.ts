/**
 * A stdio MCP server giving an agent CLI (claude, codex) the tools of one
 * benchmark arm (plans/specs/code-model-experiment.md §2.5.B, §4.1). It
 * forwards each call to a page host (page-host.ts) that holds the page.
 *
 *   bun mcp-server.ts --mode iron --host http://localhost:5199
 *   bun mcp-server.ts --mode html --host http://localhost:5198 --dir <arm dir>
 *
 * iron: iron_run (a TypeScript script against the `iron` SDK), iron_capture,
 *       iron_index, iron_library, iron_human_delta.
 * html: screenshot (loads <dir>/index.html fresh, returns a PNG and the
 *       console's errors).
 *
 * Each call is appended to <log> (--log) as one JSON line, so the harness
 * counts tool calls and failures per turn.
 */
import { appendFileSync, readFileSync } from "node:fs";

const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const MODE = arg("--mode", "iron");
const HOST = arg("--host", "http://localhost:5199");
const DIR = arg("--dir", ".");
const LOG = arg("--log", "");

async function post(path: string, body: unknown): Promise<any> {
  const r = await fetch(HOST + path, { method: "POST", body: JSON.stringify(body) });
  return r.json();
}
async function evalPage(js: string): Promise<any> {
  const r = await post("/eval", { js });
  if (!r.ok) throw new Error(r.error);
  return r.value;
}
const transpiler = new Bun.Transpiler({ loader: "ts", target: "browser" });
/** TypeScript to JavaScript; top-level await and return kept (wrapped in a function so they parse). */
function toJs(ts: string): string {
  const wrapped = `async function __script__() {\n${ts}\n}`;
  const js = transpiler.transformSync(wrapped);
  const start = js.indexOf("{") + 1;
  return js.slice(start, js.lastIndexOf("}"));
}

type Content = { type: "text"; text: string } | { type: "image"; data: string; mimeType: string };
type Tool = { name: string; description: string; inputSchema: object; run: (a: any) => Promise<{ content: Content[]; isError?: boolean }> };
const text = (v: unknown): Content => ({ type: "text", text: typeof v === "string" ? v : JSON.stringify(v, null, 1) });

const IRON: Tool[] = [
  {
    name: "iron_run",
    description: "Run a TypeScript/JavaScript script against the Iron document via the `iron` SDK (see the system prompt for its types). Top-level await and `return` are allowed; `console.log` output and the returned value come back. Writes happen only through `const tx = await iron.tx(); ...; await tx.commit(label)` (one undo step each).",
    inputSchema: { type: "object", properties: { script: { type: "string", description: "The script body." } }, required: ["script"] },
    run: async ({ script }) => {
      let js: string;
      try { js = toJs(script); } catch (e) { return { content: [text(`TypeScript did not parse: ${e instanceof Error ? e.message : e}`)], isError: true }; }
      const r = await evalPage(`return await window.__iron.code.run(${JSON.stringify(js)})`);
      return { content: [text(r)], isError: !r.ok };
    },
  },
  {
    name: "iron_capture",
    description: "A PNG of a composition's content (by name or #id), as rendered by Iron, without editor chrome. Use it to check visual results.",
    inputSchema: { type: "object", properties: { composition: { type: "string" } }, required: ["composition"] },
    run: async ({ composition }) => {
      try {
        const c = await evalPage(`return await window.__iron.code.capture(${JSON.stringify(composition)})`);
        const out: Content[] = [];
        if (c.image) out.push({ type: "image", data: c.image.data, mimeType: c.image.mediaType ?? "image/png" });
        if (c.is3d || c.shows3d) {
          // 3D draws only in the live view: a screenshot of the person's viewer (the main 2D page).
          const rect = await evalPage(`return JSON.parse(JSON.stringify(document.querySelector('[data-panel-id="viewer"]').getBoundingClientRect()))`);
          const path = `/tmp/iron-view-${process.pid}.png`;
          await post("/shot", { path, clip: { x: rect.x, y: rect.y, width: rect.width, height: rect.height } });
          out.push(text(c.is3d ? "A 3D composition is seen through an embed in a 2D page; this is the person's live view of the main page:" : "3D views are blank in the picture above; this is the person's live view, with them drawn:"));
          out.push({ type: "image", data: readFileSync(path).toString("base64"), mimeType: "image/png" });
        }
        return { content: out };
      } catch (e) {
        return { content: [text(`capture failed: ${e instanceof Error ? e.message : e}`)], isError: true };
      }
    },
  },
  {
    name: "iron_index",
    description: "The document outline as JSON: compositions, params, sliders, overrides records, code models (status, error, data keys, scene item counts), other nodes, selection. Same as `await iron.index()`.",
    inputSchema: { type: "object", properties: {} },
    run: async () => ({ content: [text(await evalPage(`return await window.__iron.code.index()`))] }),
  },
  {
    name: "iron_library",
    description: "The component library: with no name, every part you can place (std:slider, std:button, std:clock, std:plot, …) with one line each; with a name, its inputs and outputs as TypeScript and an example tx.place call. Same as `iron.library.list()` / `iron.library.describe(name)`.",
    inputSchema: { type: "object", properties: { name: { type: "string", description: "A part to describe, e.g. std:plot." } } },
    run: async ({ name }) => {
      const r = await evalPage(name ? `return await window.__iron.code.library.describe(${JSON.stringify(name)})` : `return await window.__iron.code.library.list()`);
      return { content: [text(r)] };
    },
  },
  {
    name: "iron_human_delta",
    description: "What the person changed since your last turn: param changes, overrides entries written by drags, shapes they drew (annotations) with the scene item each marks (target) and every item it covers, marks from earlier turns still on the page (outstanding: delete them once acted on), deletions, selection. Same as `await iron.humanDelta()`.",
    inputSchema: { type: "object", properties: {} },
    run: async () => ({ content: [text(await evalPage(`return await window.__iron.code.humanDelta()`))] }),
  },
];

const HTML: Tool[] = [
  {
    name: "screenshot",
    description: "Load index.html (from your working directory) fresh in a headless browser (1600×1000) and return a PNG screenshot plus any console errors or uncaught exceptions.",
    inputSchema: { type: "object", properties: { full_page: { type: "boolean", description: "Capture the whole scrollable page (default false)." } } },
    run: async ({ full_page }) => {
      await post("/logs", {});
      const nav = await post("/goto", { url: `file://${DIR}/index.html` });
      if (!nav.ok) return { content: [text(`could not load index.html: ${nav.error}`)], isError: true };
      await post("/mouse", { steps: [{ t: "wait", ms: 600 }] });
      const path = `${DIR}/.shot.png`;
      await post("/shot", { path, full: !!full_page });
      const logs = await (await fetch(HOST + "/logs")).json();
      const data = readFileSync(path).toString("base64");
      const errs = logs.errors?.length ? `console errors:\n${logs.errors.join("\n")}` : "no console errors";
      return { content: [{ type: "image", data, mimeType: "image/png" }, text(errs)] };
    },
  },
];

const TOOLS = MODE === "html" ? HTML : IRON;

function log(entry: object) {
  if (LOG) appendFileSync(LOG, JSON.stringify({ t: Date.now(), ...entry }) + "\n");
}

async function handle(msg: any): Promise<any> {
  const { id, method, params } = msg;
  switch (method) {
    case "initialize":
      return { protocolVersion: params?.protocolVersion ?? "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: `iron-bench-${MODE}`, version: "0.1.0" } };
    case "tools/list":
      return { tools: TOOLS.map(({ name, description, inputSchema }) => ({ name, description, inputSchema })) };
    case "tools/call": {
      const tool = TOOLS.find((t) => t.name === params.name);
      if (!tool) throw Object.assign(new Error(`no tool ${params.name}`), { code: -32602 });
      const started = Date.now();
      try {
        const r = await tool.run(params.arguments ?? {});
        log({ tool: tool.name, ms: Date.now() - started, ok: !r.isError, args: params.arguments, result: r.content.filter((c) => c.type === "text").map((c: any) => c.text.slice(0, 4000)) });
        return r;
      } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        log({ tool: tool.name, ms: Date.now() - started, ok: false, args: params.arguments, error: message });
        return { content: [text(`tool failed: ${message}`)], isError: true };
      }
    }
    case "ping":
      return {};
    default:
      if (id === undefined) return undefined; // a notification
      throw Object.assign(new Error(`unknown method ${method}`), { code: -32601 });
  }
}

// JSON-RPC over stdio, one message per line.
let buf = "";
const write = (o: object) => process.stdout.write(JSON.stringify(o) + "\n");
process.stdin.on("data", async (chunk) => {
  buf += chunk.toString();
  let nl: number;
  while ((nl = buf.indexOf("\n")) >= 0) {
    const line = buf.slice(0, nl).trim();
    buf = buf.slice(nl + 1);
    if (!line) continue;
    let msg: any;
    try { msg = JSON.parse(line); } catch { continue; }
    try {
      const result = await handle(msg);
      if (msg.id !== undefined && result !== undefined) write({ jsonrpc: "2.0", id: msg.id, result });
    } catch (e: any) {
      if (msg.id !== undefined) write({ jsonrpc: "2.0", id: msg.id, error: { code: e.code ?? -32000, message: e.message } });
    }
  }
});
