/**
 * MCP tool-result content and shared tools for the benchmark's stdio servers
 * (mcp-server.ts, vfs/mcp-vfs.ts, e3/mcp-e3.ts).
 */
import { readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export type Content = { type: "text"; text: string } | { type: "image"; data: string; mimeType: string };
export const text = (v: unknown): Content => ({ type: "text", text: typeof v === "string" ? v : JSON.stringify(v, null, 1) });

/** A `window.__iron.code.run` result as tool content: the result as text without
 *  its `images`, then each picture a `tx.preview` took, in order, as image content
 *  (the text names them "image N, attached"). Fails when the script did (`!r.ok`). */
export function runContent(r: any): { content: Content[]; isError: boolean } {
  const { images, ...rest } = r;
  const pictures: Content[] = (images ?? []).map((i: { data: string; mediaType?: string }) => ({ type: "image", data: i.data, mimeType: i.mediaType ?? "image/png" }));
  return { content: [text(images === undefined ? r : rest), ...pictures], isError: !r.ok };
}

let liveSeq = 0;

/** The shared `iron_capture` MCP tool: renders a 2D/3D composition or 3D camera
 *  through `window.__iron.code.capture`, its node, frame and pixels as text before
 *  the image, or takes a live viewer screenshot when `live: true` is explicitly
 *  requested. */
export function captureTool(
  evalPage: (js: string) => Promise<any>,
  shot: (path: string) => Promise<any>,
) {
  return {
    name: "iron_capture",
    description:
      "A PNG of a 2D or 3D composition (by name or #id, with any 3D embeds drawn) or of a 3D composition through a camera node (#id), without editor chrome, after a text part with its frame (how its pixels map to the composition: iron.fromPixel / iron.toPixel; see iron.describe('CaptureFrame')) and pixels (what the PNG holds: uniform, the top-left colour, the transparent share — 1 with uniform means nothing was drawn — and the share and pixel box of what differs from that colour). Pass `live: true` to screenshot the person's live viewer instead.",
    inputSchema: {
      type: "object",
      properties: {
        composition: {
          type: "string",
          description: "2D or 3D composition name or #id, or a 3D camera #id.",
        },
        live: {
          type: "boolean",
          description: "Screenshot the person's live viewer instead of rendering a composition or camera.",
        },
      },
    },
    run: async ({ composition, live }: { composition?: string; live?: boolean }) => {
      try {
        if (live) {
          const path = join(tmpdir(), `iron-live-${process.pid}-${++liveSeq}.png`);
          try {
            const r = await shot(path);
            if (r && r.ok === false) throw new Error(r.error ?? "live screenshot failed");
            return { content: [{ type: "image" as const, data: readFileSync(path).toString("base64"), mimeType: "image/png" }] };
          } finally {
            rmSync(path, { force: true });
          }
        }
        if (!composition?.trim()) {
          return { content: [text("capture failed: pass composition (name or #id, or a 3D camera #id) or live: true")], isError: true };
        }
        const image = await evalPage(`return await window.__iron.code.capture(${JSON.stringify(composition)})`);
        if (!image?.data) throw new Error("picture returned no image");
        const picture: Content = { type: "image", data: image.data, mimeType: image.mediaType ?? "image/png" };
        const { node, frame, pixels } = image;
        return { content: frame || pixels ? [text({ node, frame, pixels }), picture] : [picture] };
      } catch (e) {
        return { content: [text(`capture failed: ${e instanceof Error ? e.message : e}`)], isError: true };
      }
    },
  };
}
