/**
 * Offline tests for `iron_run` and `iron_capture` MCP content (mcp-content.ts):
 * pictures a script's `tx.preview` took come back as image content after a compact text result,
 * and `iron_capture` uses `code.capture` directly for 2D/3D compositions and 3D cameras,
 * putting its node, frame and pixels as text before the image, and takes a live viewer
 * screenshot only when `live: true` is explicitly requested.
 * Each stdio server is driven end to end against a fake page host. Run by explicit path:
 *   bun test ./.claude/skills/run-iron/code-bench/mcp-content.test.ts
 */
import { existsSync, writeFileSync } from "node:fs";
import { afterAll, expect, test } from "bun:test";
import { captureTool, runContent } from "./mcp-content";

const PNG = "iVBORw0KGgoAAAANSUhEUg==";
const LIVE_PNG_BYTES = Buffer.from("live-viewer-png");
const LIVE_PNG = LIVE_PNG_BYTES.toString("base64");
const JPEG = "/9j/4AAQSkZJRgABAQ==";
const withImages = {
  ok: true, logs: ["[preview: image 1, attached]"], returned: { a: "[preview: image 1, attached]", b: "[after: image 2, attached]" },
  images: [{ name: "preview", mediaType: "image/png", data: PNG }, { name: "after", mediaType: "image/jpeg", data: JPEG }],
};
const failedWithImage = { ok: false, logs: [], error: "Error: boom", images: [{ name: "preview", mediaType: "image/png", data: PNG }] };
const plain = { ok: true, logs: ["hi"], returned: 3 };
const capturedImage = { name: "#42 composition", mediaType: "image/png", data: PNG, node: "#42" };

test("images become image content after the compact text, in order", () => {
  const r = runContent(withImages);
  expect(r.isError).toBe(false);
  expect(r.content.map((c) => c.type)).toEqual(["text", "image", "image"]);
  const t = (r.content[0] as any).text as string;
  expect(t).not.toContain(PNG);
  expect(t).not.toContain(JPEG);
  expect(JSON.parse(t)).toEqual({ ok: true, logs: withImages.logs, returned: withImages.returned });
  expect(r.content.slice(1)).toEqual([{ type: "image", data: PNG, mimeType: "image/png" }, { type: "image", data: JPEG, mimeType: "image/jpeg" }]);
});

test("a failed run stays an error and keeps its pictures", () => {
  const r = runContent(failedWithImage);
  expect(r.isError).toBe(true);
  expect(JSON.parse((r.content[0] as any).text)).toEqual({ ok: false, logs: [], error: "Error: boom" });
  expect(r.content[1]).toEqual({ type: "image", data: PNG, mimeType: "image/png" });
});

test("a run without images is the same text as before", () => {
  expect(runContent(plain)).toEqual({ content: [{ type: "text", text: JSON.stringify(plain, null, 1) }], isError: false });
  expect(() => runContent(undefined)).toThrow(); // as `r.ok` did: the server reports "tool failed"
});

test("captureTool renders 2D/3D compositions and cameras directly without taking a live shot", async () => {
  const evalCalls: string[] = [];
  const shotCalls: string[] = [];
  const tool = captureTool(
    async (js) => { evalCalls.push(js); return capturedImage; },
    async (path) => { shotCalls.push(path); return { ok: true, path }; },
  );

  for (const target of ["main", "scene3d", "#cam1"]) {
    const r = await tool.run({ composition: target });
    expect(r).toEqual({ content: [{ type: "image", data: PNG, mimeType: "image/png" }] });
  }
  expect(evalCalls).toEqual([
    'return await window.__iron.code.capture("main")',
    'return await window.__iron.code.capture("scene3d")',
    'return await window.__iron.code.capture("#cam1")',
  ]);
  expect(shotCalls).toEqual([]);
});

test("captureTool puts a capture's frame and pixels, as text, before its image", async () => {
  const frame = { dims: "2d", composition: "#42", pixel: "corner", size: [132, 82], density: 1, origin: [24, 44], bounds: [24, 44, 156, 126], region: [24, 44, 156, 126], content: [40, 60, 140, 110] };
  const pixels = { uniform: false, corner: [255, 255, 255], transparent: 0.5, differs: 0.25, differsBounds: [16, 16, 116, 66] };
  const tool = captureTool(async () => ({ ...capturedImage, frame, pixels }), async () => ({ ok: true }));
  const r = await tool.run({ composition: "main" });
  expect(r.content.map((c) => c.type)).toEqual(["text", "image"]);
  expect(JSON.parse((r.content[0] as any).text)).toEqual({ node: "#42", frame, pixels });
  expect(r.content[1]).toEqual({ type: "image", data: PNG, mimeType: "image/png" });
  // The base64 PNG travels only as image content.
  expect((r.content[0] as any).text).not.toContain(PNG);
});

test("captureTool reports a blank 3D picture's pixels, as text, before its image", async () => {
  const frame = { dims: "3d", composition: "#8", pixel: "corner", size: [800, 600], camera: "#9" };
  const pixels = { uniform: true, corner: [255, 255, 255], transparent: 1, differs: 0, differsBounds: null };
  const tool = captureTool(async () => ({ ...capturedImage, node: "#8", frame, pixels }), async () => ({ ok: true }));
  const r = await tool.run({ composition: "#9" });
  expect(r.content.map((c) => c.type)).toEqual(["text", "image"]);
  expect(JSON.parse((r.content[0] as any).text)).toEqual({ node: "#8", frame, pixels });
});

test("captureTool shows pixels even without a frame", async () => {
  const pixels = { uniform: true, corner: [10, 20, 30], transparent: 0, differs: 0, differsBounds: null };
  const tool = captureTool(async () => ({ ...capturedImage, pixels }), async () => ({ ok: true }));
  const r = await tool.run({ composition: "main" });
  expect(JSON.parse((r.content[0] as any).text)).toEqual({ node: "#42", pixels });
});

test("captureTool takes a live viewer screenshot only when live: true is requested and cleans up its temp file", async () => {
  const evalCalls: string[] = [];
  const shotPaths: string[] = [];
  const tool = captureTool(
    async (js) => { evalCalls.push(js); return capturedImage; },
    async (path) => { shotPaths.push(path); writeFileSync(path, LIVE_PNG_BYTES); return { ok: true, path }; },
  );

  const r = await tool.run({ live: true });
  expect(r).toEqual({ content: [{ type: "image", data: LIVE_PNG, mimeType: "image/png" }] });
  expect(evalCalls).toEqual([]);
  expect(shotPaths).toHaveLength(1);
  expect(existsSync(shotPaths[0])).toBe(false);
});

test("captureTool reports missing source and backend/shot failures cleanly", async () => {
  const tool = captureTool(
    async () => { throw new Error("no composition named nope"); },
    async () => ({ ok: false, error: "viewer missing" }),
  );

  const missing = await tool.run({});
  expect(missing.isError).toBe(true);
  expect((missing.content[0] as any).text).toContain("capture failed:");

  const evalErr = await tool.run({ composition: "nope" });
  expect(evalErr.isError).toBe(true);
  expect((evalErr.content[0] as any).text).toBe("capture failed: no composition named nope");

  const shotErr = await tool.run({ live: true });
  expect(shotErr.isError).toBe(true);
  expect((shotErr.content[0] as any).text).toBe("capture failed: viewer missing");
});

// A fake page host: `/eval` answers saves, captures, or runs; `/shot` writes a live PNG.
const evals: string[] = [];
const shots: string[] = [];
let nextRun: unknown = withImages;
let nextCapture: unknown = capturedImage;
const host = Bun.serve({
  port: 0,
  async fetch(req) {
    const url = new URL(req.url);
    const body = (await req.json()) as any;
    if (url.pathname === "/shot") {
      shots.push(body.path);
      writeFileSync(body.path, LIVE_PNG_BYTES);
      return Response.json({ ok: true, path: body.path });
    }
    const { js } = body as { js: string };
    evals.push(js);
    const value = js.includes("__iron.save()")
      ? JSON.stringify({ nodes: {}, facets: {}, relations: [] })
      : js.includes("__iron.code.capture(")
        ? nextCapture
        : nextRun;
    return Response.json({ ok: true, value });
  },
});
afterAll(() => host.stop(true));

async function call(server: string[], tool: string, args: object) {
  const p = Bun.spawn(["bun", ...server, "--host", `http://localhost:${host.port}`], { cwd: import.meta.dir, stdin: "pipe", stdout: "pipe", stderr: "inherit" });
  p.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: 1, method: "initialize", params: {} }) + "\n");
  p.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: 2, method: "tools/call", params: { name: tool, arguments: args } }) + "\n");
  p.stdin.flush();
  let out = "";
  for await (const chunk of p.stdout) {
    out += new TextDecoder().decode(chunk);
    const reply = out.split("\n").filter(Boolean).map((l) => JSON.parse(l)).find((m) => m.id === 2);
    if (reply) { p.kill(); return reply.result; }
  }
  throw new Error(`no reply from ${server.join(" ")}: ${out}`);
}

const SERVERS: [string, string[], string, object][] = [
  ["iron", ["mcp-server.ts", "--mode", "iron"], "iron_run", { script: "return 1" }],
  ["vfs-tx", ["vfs/mcp-vfs.ts", "--mode", "vfs-tx"], "iron_run", { script: "return vfs.list()" }],
  ["e3 tx", ["e3/mcp-e3.ts", "--mode", "tx"], "iron_run", { script: "return 1" }],
];
for (const [name, server, tool, args] of SERVERS) {
  test(`${name}: ${tool} over stdio sends images as image content`, async () => {
    nextRun = withImages;
    expect(await call(server, tool, args)).toEqual(runContent(withImages));
    expect(evals.at(-1)).toContain("__iron.code.run(");
    nextRun = failedWithImage;
    expect(await call(server, tool, args)).toEqual(runContent(failedWithImage));
    nextRun = plain;
    expect(await call(server, tool, args)).toEqual({ content: [{ type: "text", text: JSON.stringify(plain, null, 1) }], isError: false });
  });

  test(`${name}: iron_capture over stdio renders compositions/cameras directly and honors live: true`, async () => {
    nextCapture = capturedImage;
    const shotBefore = shots.length;
    expect(await call(server, "iron_capture", { composition: "#cam1" })).toEqual({
      content: [{ type: "image", data: PNG, mimeType: "image/png" }],
    });
    expect(evals.at(-1)).toBe('return await window.__iron.code.capture("#cam1")');
    expect(shots.length).toBe(shotBefore);

    const evalBefore = evals.length;
    expect(await call(server, "iron_capture", { live: true })).toEqual({
      content: [{ type: "image", data: LIVE_PNG, mimeType: "image/png" }],
    });
    expect(evals.length).toBe(evalBefore);
    expect(shots.length).toBe(shotBefore + 1);
    expect(existsSync(shots.at(-1)!)).toBe(false);

    const missing = await call(server, "iron_capture", {});
    expect(missing.isError).toBe(true);
  });
}
