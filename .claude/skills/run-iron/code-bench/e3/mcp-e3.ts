/**
 * Stdio MCP server for BL-22 E3: supports `--mode tx | tsx | svelte` over a live Iron PageHost.
 * All three modes execute against the exact same Iron WASM engine and log every tool call.
 */
import { appendFileSync, readFileSync } from "node:fs";
import { lowerSvelteToTx } from "./lower-svelte";
import { lowerTsxToTx } from "./lower-tsx";
import { printDocAsDialect } from "./lower-shared";

const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const MODE = arg("--mode", "tx") as "tx" | "tsx" | "svelte";
const HOST = arg("--host", "http://localhost:5201");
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
function toJs(ts: string): string {
  const wrapped = `async function __script__() {\n${ts}\n}`;
  const js = transpiler.transformSync(wrapped);
  const start = js.indexOf("{") + 1;
  return js.slice(start, js.lastIndexOf("}"));
}

type Content = { type: "text"; text: string } | { type: "image"; data: string; mimeType: string };
type Tool = { name: string; description: string; inputSchema: object; run: (a: any) => Promise<{ content: Content[]; isError?: boolean }> };
const text = (v: unknown): Content => ({ type: "text", text: typeof v === "string" ? v : JSON.stringify(v, null, 1) });

const SHARED_READ_TOOLS: Tool[] = [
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
          const path = `/tmp/iron-e3-view-${process.pid}.png`;
          await post("/shot", { path });
          out.push(text("Live view with 3D drawn:"));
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
    description: "The document outline as JSON: compositions, params, sliders, placed parts, overrides records, code models, other nodes, selection.",
    inputSchema: { type: "object", properties: {} },
    run: async () => ({ content: [text(await evalPage(`return await window.__iron.code.index()`))] }),
  },
  {
    name: "iron_library",
    description: "The component library: with no name, lists all placeable parts; with a name, returns its TypeScript interface, example, and full template/kernel source.",
    inputSchema: { type: "object", properties: { name: { type: "string" } } },
    run: async ({ name }) => {
      const r = await evalPage(name ? `return await window.__iron.code.library.describe(${JSON.stringify(name)})` : `return await window.__iron.code.library.list()`);
      return { content: [text(r)] };
    },
  },
  {
    name: "iron_human_delta",
    description: "What the person changed since your last turn: param changes, drag overrides, deleted drawn items, annotations, deletions, selection.",
    inputSchema: { type: "object", properties: {} },
    run: async () => ({ content: [text(await evalPage(`return await window.__iron.code.humanDelta()`))] }),
  },
];

const TX_TOOLS: Tool[] = [
  {
    name: "iron_run",
    description: "Run a TypeScript/JavaScript script against the `iron` SDK. Writes happen through `const tx = await iron.tx(); ...; await tx.commit(label)`.",
    inputSchema: { type: "object", properties: { script: { type: "string" } }, required: ["script"] },
    run: async ({ script }) => {
      let js: string;
      try { js = toJs(script); } catch (e) { return { content: [text(`TypeScript did not parse: ${e instanceof Error ? e.message : e}`)], isError: true }; }
      const r = await evalPage(`return await window.__iron.code.run(${JSON.stringify(js)})`);
      return { content: [text(r)], isError: !r.ok };
    },
  },
  ...SHARED_READ_TOOLS,
];

const SVELTE_TOOLS: Tool[] = [
  {
    name: "iron_apply_svelte",
    description: "Parse an Iron Svelte 5 dialect document (`<script lang=\"ts\">` + markup) and apply it as ONE atomic, undoable Iron transaction. Elements without `id` create write-once; elements with `id=\"#...\"` patch or append children without deleting omitted siblings.",
    inputSchema: { type: "object", properties: { source: { type: "string" }, label: { type: "string" } }, required: ["source"] },
    run: async ({ source, label }) => {
      let js: string;
      try { js = lowerSvelteToTx(source, label ?? "svelte edit"); } catch (e) { return { content: [text(e instanceof Error ? e.message : String(e))], isError: true }; }
      const r = await evalPage(`return await window.__iron.code.run(${JSON.stringify(js)})`);
      return { content: [text(r)], isError: !r.ok };
    },
  },
  {
    name: "iron_read_svelte",
    description: "Read the current live Iron document printed in Iron's Svelte 5 dialect with stable `id=\"#...\"` attributes, reflecting all human edits (reparents, overrides, omitted drawn items, drags).",
    inputSchema: { type: "object", properties: { composition: { type: "string" } } },
    run: async ({ composition }) => {
      const saved = await evalPage(`return await window.__iron.save()`) as string;
      return { content: [text(printDocAsDialect(saved, "svelte", composition ?? "main"))] };
    },
  },
  ...SHARED_READ_TOOLS,
];

const TSX_TOOLS: Tool[] = [
  {
    name: "iron_apply_tsx",
    description: "Parse an Iron TSX document and apply it as ONE atomic, undoable Iron transaction. Elements without `id` create write-once; elements with `id=\"#...\"` patch or append children without deleting omitted siblings.",
    inputSchema: { type: "object", properties: { source: { type: "string" }, label: { type: "string" } }, required: ["source"] },
    run: async ({ source, label }) => {
      let js: string;
      try { js = lowerTsxToTx(source, label ?? "tsx edit"); } catch (e) { return { content: [text(e instanceof Error ? e.message : String(e))], isError: true }; }
      const r = await evalPage(`return await window.__iron.code.run(${JSON.stringify(js)})`);
      return { content: [text(r)], isError: !r.ok };
    },
  },
  {
    name: "iron_read_tsx",
    description: "Read the current live Iron document printed in Iron's TSX dialect with stable `id=\"#...\"` props, reflecting all human edits (reparents, overrides, omitted drawn items, drags).",
    inputSchema: { type: "object", properties: { composition: { type: "string" } } },
    run: async ({ composition }) => {
      const saved = await evalPage(`return await window.__iron.save()`) as string;
      return { content: [text(printDocAsDialect(saved, "tsx", composition ?? "main"))] };
    },
  },
  ...SHARED_READ_TOOLS,
];

const TOOLS = MODE === "svelte" ? SVELTE_TOOLS : MODE === "tsx" ? TSX_TOOLS : TX_TOOLS;

function log(entry: object) {
  if (LOG) appendFileSync(LOG, JSON.stringify({ t: Date.now(), ...entry }) + "\n");
}

async function handle(msg: any): Promise<any> {
  const { id, method, params } = msg;
  switch (method) {
    case "initialize":
      return { protocolVersion: params?.protocolVersion ?? "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: `iron-e3-${MODE}`, version: "0.1.0" } };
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
      if (id === undefined) return undefined;
      throw Object.assign(new Error(`unknown method ${method}`), { code: -32601 });
  }
}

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
