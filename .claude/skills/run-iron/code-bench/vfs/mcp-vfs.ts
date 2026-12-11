/**
 * Stdio MCP server for the fair Virtual-FS comparison:
 *   `--mode vfs-svelte` (projected `.iron.svelte` + `models/*.ts` + `iron_inspect` + `iron_patch`)
 *   `--mode vfs-tx`     (`iron_run` `tx.*` + identical `models/*.ts` VFS + `iron_inspect`)
 *
 * Both arms talk to the exact same Iron WASM engine over PageHost and log every call.
 */
import { appendFileSync, readFileSync } from "node:fs";
import { IronVfs, type VfsMode } from "./vfs-tools";

const arg = (k: string, d = "") => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const MODE = arg("--mode", "vfs-svelte") as VfsMode;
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
function toJs(tsCode: string): string {
  const wrapped = `async function __script__() {\n${tsCode}\n}`;
  const js = transpiler.transformSync(wrapped);
  const start = js.indexOf("{") + 1;
  return js.slice(start, js.lastIndexOf("}"));
}

const vfs = new IronVfs(MODE, {
  saveDoc: () => evalPage(`return await window.__iron.save()`),
  runCode: (js) => evalPage(`return await window.__iron.code.run(${JSON.stringify(js)})`),
  evalPage,
});

type Content = { type: "text"; text: string } | { type: "image"; data: string; mimeType: string };
type Tool = { name: string; description: string; inputSchema: object; run: (a: any) => Promise<{ content: Content[]; isError?: boolean }> };
const text = (v: unknown): Content => ({ type: "text", text: typeof v === "string" ? v : JSON.stringify(v, null, 1) });

const SHARED_VFS_TOOLS: Tool[] = [
  {
    name: "iron_ls",
    description: "List virtual files projected from the live Iron document (path, kind, line count, linked #id, writable).",
    inputSchema: { type: "object", properties: { path: { type: "string", description: "Optional directory prefix (e.g. 'models' or 'components')." } } },
    run: async ({ path }) => ({ content: [text(await vfs.ls(path))] }),
  },
  {
    name: "iron_read",
    description: "Read a virtual file with 1-indexed line numbers. Always reflects live document state including human canvas edits.",
    inputSchema: {
      type: "object",
      properties: {
        path: { type: "string" },
        startLine: { type: "number" },
        endLine: { type: "number" },
      },
      required: ["path"],
    },
    run: async ({ path, startLine, endLine }) => ({ content: [text(await vfs.read(path, startLine, endLine))] }),
  },
  {
    name: "iron_edit",
    description: "Surgical find-and-replace edit on a virtual file (`models/*.ts`" + (MODE === "vfs-svelte" ? ", `main.iron.svelte`, or `components/*.iron.svelte`" : "") + "). Commits immediately as ONE atomic, undoable Iron transaction while preserving untouched human edits.",
    inputSchema: {
      type: "object",
      properties: {
        path: { type: "string" },
        oldString: { type: "string" },
        newString: { type: "string" },
        replaceAll: { type: "boolean" },
        label: { type: "string" },
      },
      required: ["path", "oldString", "newString"],
    },
    run: async (a) => {
      const r = await vfs.edit(a);
      return { content: [text(r)], isError: r && typeof r === "object" && "ok" in r && r.ok === false };
    },
  },
  {
    name: "iron_write",
    description: MODE === "vfs-svelte"
      ? "Create a new virtual file (`models/<name>.ts`, `components/<Name>.iron.svelte`) or write `main.iron.svelte`. Writing `.iron.svelte` diffs against the live document and commits ONE atomic transaction."
      : "Create or replace a `models/<name>.ts` code-model file. Live models update immediately via `tx.setCodeModel`; new files stage for `vfs.read('models/...')` inside `iron_run`.",
    inputSchema: {
      type: "object",
      properties: {
        path: { type: "string" },
        content: { type: "string" },
        label: { type: "string" },
      },
      required: ["path", "content"],
    },
    run: async (a) => {
      const r = await vfs.write(a);
      return { content: [text(r)], isError: r && typeof r === "object" && "ok" in r && r.ok === false };
    },
  },
  {
    name: "iron_grep",
    description: "Regex search across virtual files (`models/*.ts`" + (MODE === "vfs-svelte" ? ", `*.iron.svelte`" : ", `components/*.d.ts`") + "). Returns `path:line: content`.",
    inputSchema: {
      type: "object",
      properties: {
        pattern: { type: "string" },
        path: { type: "string" },
        ignoreCase: { type: "boolean" },
      },
      required: ["pattern"],
    },
    run: async ({ pattern, path, ignoreCase }) => ({ content: [text(await vfs.grep(pattern, path, ignoreCase))] }),
  },
  {
    name: "iron_inspect",
    description: "Inspect live runtime state: with `id` (e.g. '#48'), returns full node JSON + subtree outline with evaluated bounding boxes; without `id`, returns the main composition outline with bounds and code model statuses.",
    inputSchema: {
      type: "object",
      properties: {
        id: { type: "string" },
        depth: { type: "number" },
        includeBounds: { type: "boolean" },
      },
    },
    run: async (a) => ({ content: [text(await vfs.inspect(a))] }),
  },
];

const SHARED_IRON_TOOLS: Tool[] = [
  {
    name: "iron_capture",
    description: "A PNG of a composition's content (by name or #id), as rendered by Iron, without editor chrome.",
    inputSchema: { type: "object", properties: { composition: { type: "string" } }, required: ["composition"] },
    run: async ({ composition }) => {
      try {
        const c = await evalPage(`return await window.__iron.code.capture(${JSON.stringify(composition)})`);
        const out: Content[] = [];
        if (c.image) out.push({ type: "image", data: c.image.data, mimeType: c.image.mediaType ?? "image/png" });
        if (c.is3d || c.shows3d) {
          const path = `/tmp/iron-vfs-view-${process.pid}.png`;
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
    description: "The document outline as JSON: compositions, params, sliders, placed parts, overrides records, code models, selection.",
    inputSchema: { type: "object", properties: {} },
    run: async () => ({ content: [text(await evalPage(`return await window.__iron.code.index()`))] }),
  },
  {
    name: "iron_library",
    description: "The component library: with no name, lists all placeable parts; with a name, returns its TypeScript interface, example, and template/kernel source.",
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

const PATCH_TOOL: Tool = {
  name: "iron_patch",
  description: "Apply ID-based surgical ops directly to Iron nodes in one atomic transaction (`set`, `reparent`, `delete`, `setParam`, `setOverrides`). Useful when you already have `#id`s from `iron_human_delta` or `iron_inspect`.",
  inputSchema: {
    type: "object",
    properties: {
      ops: {
        type: "array",
        items: {
          type: "object",
          properties: {
            op: { type: "string", enum: ["set", "reparent", "delete", "setParam", "setOverrides"] },
            id: { type: "string" },
            props: { type: "object" },
            parent: { type: "string" },
            value: {},
            entries: { type: "object" },
          },
          required: ["op", "id"],
        },
      },
      label: { type: "string" },
    },
    required: ["ops"],
  },
  run: async (a) => {
    const r = await vfs.patch(a);
    return { content: [text(r)], isError: r && typeof r === "object" && "ok" in r && r.ok === false };
  },
};

const RUN_TOOL: Tool = {
  name: "iron_run",
  description: "Run a TypeScript/JavaScript script against the `iron` SDK (`const tx = await iron.tx(); ...; await tx.commit(label)`). Also provides `vfs.read('models/foo.ts')` and `vfs.list()` to read virtual model files.",
  inputSchema: { type: "object", properties: { script: { type: "string" } }, required: ["script"] },
  run: async ({ script }) => {
    let js: string;
    try { js = toJs(script); } catch (e) { return { content: [text(`TypeScript did not parse: ${e instanceof Error ? e.message : e}`)], isError: true }; }
    const modelMap = await vfs.modelSourceMap();
    const preamble = [
      `const __vfsModels = ${JSON.stringify(modelMap)};`,
      `const vfs = {`,
      `  list: () => Object.keys(__vfsModels),`,
      `  read: (p) => { const k = String(p).replace(/^\\.?\\//, ""); if (!(k in __vfsModels)) throw new Error("VFS model not found: " + k + " (available: " + Object.keys(__vfsModels).join(", ") + ")"); return __vfsModels[k]; },`,
      `};`,
    ].join("\n");
    const r = await evalPage(`return await window.__iron.code.run(${JSON.stringify(preamble + "\n" + js)})`);
    return { content: [text(r)], isError: !r.ok };
  },
};

const TOOLS: Tool[] = MODE === "vfs-svelte"
  ? [...SHARED_VFS_TOOLS, PATCH_TOOL, ...SHARED_IRON_TOOLS]
  : [RUN_TOOL, ...SHARED_VFS_TOOLS, ...SHARED_IRON_TOOLS];

function log(entry: object) {
  if (LOG) appendFileSync(LOG, JSON.stringify({ t: Date.now(), ...entry }) + "\n");
}

async function handle(msg: any): Promise<any> {
  const { method, params } = msg;
  switch (method) {
    case "initialize":
      return { protocolVersion: params?.protocolVersion ?? "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: `iron-${MODE}`, version: "0.1.0" } };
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
      if (msg.id === undefined) return undefined;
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
