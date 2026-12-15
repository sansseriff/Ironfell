/**
 * Shared `iron` MCP tool definitions and helpers used by both the native agent
 * host (`src-agent/mcp/server.ts`) and the benchmark MCP servers
 * (`.claude/skills/run-iron/code-bench/`).
 */

export type McpContent =
  | { type: 'text'; text: string }
  | { type: 'image'; data: string; mimeType: string };

export interface McpToolResult {
  content: McpContent[];
  structuredContent?: Record<string, unknown>;
  isError?: boolean;
}

const transpiler = new Bun.Transpiler({ loader: 'ts', target: 'browser' });

/** Transpile TypeScript to browser JavaScript while preserving top-level await and return. */
export function transpileScript(ts: string): string {
  const wrapped = `async function __script__() {\n${ts}\n}`;
  const js = transpiler.transformSync(wrapped);
  const start = js.indexOf('{') + 1;
  return js.slice(start, js.lastIndexOf('}'));
}

export const textPart = (value: unknown): McpContent => ({
  type: 'text',
  text: typeof value === 'string' ? value : JSON.stringify(value, null, 1),
});

/** Format a `window.__iron.code.run` result as MCP tool content: compact JSON text
 *  without embedded base64 images, followed by each `tx.preview` picture in order. */
export function formatRunResult(result: any): McpToolResult {
  if (!result || typeof result !== 'object') {
    return { content: [textPart(result)], isError: false };
  }
  const { images, ...rest } = result;
  const pictures: McpContent[] = Array.isArray(images)
    ? images.map((img: { data: string; mediaType?: string }) => ({
        type: 'image',
        data: img.data,
        mimeType: img.mediaType ?? 'image/png',
      }))
    : [];
  return {
    content: [textPart(images === undefined ? result : rest), ...pictures],
    isError: result.ok === false,
  };
}

export const IRON_RUN_DESCRIPTION =
  'Run a TypeScript/JavaScript script against an Iron document via the `iron` SDK. Top-level `await` and `return` are allowed; `console.log` and the returned value come back. Writes happen only through `const tx = await iron.tx(); ...; await tx.commit(label)` (one undo step each). Omit `document` to target the open document, or pass a stored scope id to run against a background document.';

export const IRON_RUN_SCHEMA = {
  type: 'object',
  properties: {
    script: { type: 'string', description: 'TypeScript/JavaScript body with `iron` and `console` in scope.' },
    document: { type: 'string', description: 'Optional stored document (scope) id. Defaults to the currently open document.' },
  },
  required: ['script'],
} as const;

export const IRON_CAPTURE_DESCRIPTION =
  'Render a PNG of a 2D or 3D composition (by name or `#id`, with 3D embeds drawn) or a 3D camera (`#id`), without editor chrome. Returns its `node`, `frame` (pixel↔composition mapping) and `pixels` summary alongside the PNG image. Omit `composition` to capture the first composition in the document, or pass `region` / `density` / `panel` to crop a 2D capture.';

export const IRON_CAPTURE_SCHEMA = {
  type: 'object',
  properties: {
    composition: { type: 'string', description: '2D or 3D composition name or `#id`, or 3D camera `#id`. Defaults to the first composition.' },
    region: {
      type: 'array',
      items: { type: 'number' },
      minItems: 4,
      maxItems: 4,
      description: 'Optional 2D crop rectangle `[x0, y0, x1, y1]` in composition px.',
    },
    density: { type: 'number', description: 'Optional PNG pixels per composition pixel (2D only).' },
    panel: { type: 'string', description: 'Optional 2D panel id to match its current viewport.' },
  },
} as const;
