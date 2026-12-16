/**
 * Streamable HTTP MCP server for Iron's `iron` tools (plans/specs/native-agents.md
 * §2, §4, NA-2). Runs on the agent host's loopback HTTP server at `/mcp`.
 *
 * Security (after T3 Code's `McpHttpServer.ts`, MIT):
 * - Refuses requests carrying a browser `Origin` header (`403`).
 * - Requires `Authorization: Bearer <token>` resolved through `McpRegistry`.
 * - Reads the thread identity from the token's scope, never from tool arguments.
 */
import { randomUUID } from 'node:crypto';
import type { Question } from '../../src-ui/agent/protocol';
import type { McpRegistry, McpSessionScope } from './registry';
import {
  IRON_CAPTURE_DESCRIPTION,
  IRON_CAPTURE_SCHEMA,
  IRON_RUN_DESCRIPTION,
  IRON_RUN_SCHEMA,
  formatRunResult,
  textPart,
  transpileScript,
  type McpContent,
  type McpToolResult,
} from './iron-tools';

export { transpileScript, type McpContent, type McpToolResult };

export interface McpHostDeps {
  registry: McpRegistry;
  dataDir: string;
  /** Relay a document SDK tool call to Iron's webview. */
  relay(threadId: string, tool: string, args: Record<string, unknown>, signal: AbortSignal): Promise<unknown>;
  /** Emit a Markdown card on the thread. */
  sendCard(threadId: string, title: string | undefined, markdown: string): void;
  /** Show a blocking question card on the thread until answered, skipped or aborted. */
  askUser(threadId: string, questions: Question[], signal: AbortSignal): Promise<{ answers: Record<string, string> } | { cancelled: true; reason: string }>;
  /** Emit an HTML preview item on the thread. */
  showHtml(threadId: string, attachmentId: string, title: string | undefined, html: string, height?: number): void;
}

interface ToolDef {
  name: string;
  description: string;
  inputSchema: Record<string, unknown>;
  run(args: Record<string, unknown>, scope: McpSessionScope, signal: AbortSignal): Promise<McpToolResult>;
}

const MAX_HTML_BYTES = 512 * 1024;

function parseQuestions(raw: unknown): Question[] {
  const list = Array.isArray(raw) ? raw : [];
  return list.flatMap((entry): Question[] => {
    if (!entry || typeof entry !== 'object') return [];
    const q = entry as Record<string, unknown>;
    if (typeof q.question !== 'string' || !q.question.trim()) return [];
    const options = Array.isArray(q.options)
      ? q.options.flatMap(o => {
          if (typeof o === 'string' && o.trim()) return [{ label: o.trim() }];
          if (o && typeof o === 'object' && typeof (o as { label?: unknown }).label === 'string') {
            return [{
              label: (o as { label: string }).label,
              description: typeof (o as { description?: unknown }).description === 'string'
                ? (o as { description: string }).description
                : undefined,
            }];
          }
          return [];
        })
      : [];
    return [{
      question: q.question,
      header: typeof q.header === 'string' ? q.header : undefined,
      options,
      multiSelect: q.multiSelect === true,
    }];
  });
}

function buildTools(deps: McpHostDeps): ToolDef[] {
  return [
    {
      name: 'iron_run',
      description: IRON_RUN_DESCRIPTION,
      inputSchema: IRON_RUN_SCHEMA,
      async run(args, scope, signal) {
        const script = typeof args.script === 'string' ? args.script : '';
        if (!script.trim()) return { content: [textPart('iron_run requires a non-empty `script`.')], isError: true };
        let js: string;
        try {
          js = transpileScript(script);
        } catch (error) {
          return { content: [textPart(`TypeScript did not parse: ${error instanceof Error ? error.message : String(error)}`)], isError: true };
        }
        const document = typeof args.document === 'string' && args.document.trim() ? args.document.trim() : undefined;
        const result = await deps.relay(scope.threadId, 'iron_run', { document, script: js }, signal);
        return formatRunResult(result);
      },
    },
    {
      name: 'iron_capture',
      description: IRON_CAPTURE_DESCRIPTION,
      inputSchema: IRON_CAPTURE_SCHEMA,
      async run(args, scope, signal) {
        const image = await deps.relay(scope.threadId, 'iron_capture', args, signal) as {
          data?: string; mediaType?: string; node?: string; frame?: unknown; pixels?: unknown;
        } | null;
        if (!image?.data) return { content: [textPart('iron_capture returned no image.')], isError: true };
        const picture: McpContent = { type: 'image', data: image.data, mimeType: image.mediaType ?? 'image/png' };
        const { node, frame, pixels } = image;
        return { content: frame || pixels || node ? [textPart({ node, frame, pixels }), picture] : [picture] };
      },
    },
    {
      name: 'iron_help',
      description:
        'Inspect the `iron` document SDK: call with no arguments for the overview and list of symbols, `name` for a symbol signature, `query` to search symbols, or `examples` for runnable idioms.',
      inputSchema: {
        type: 'object',
        properties: {
          name: { type: 'string', description: 'Exact SDK symbol name to describe (e.g. `tx`, `Tx`, `CaptureFrame`).' },
          query: { type: 'string', description: 'Search terms to find matching SDK symbols.' },
          examples: { type: 'string', description: 'Optional topic filter for runnable SDK idioms (empty string for all).' },
        },
      },
      async run(args, scope, signal) {
        const result = await deps.relay(scope.threadId, 'iron_help', args, signal);
        return { content: [textPart(result)] };
      },
    },
    {
      name: 'iron_undo',
      description: 'Undo the newest transaction in the open Iron document (`agent_undo`).',
      inputSchema: { type: 'object', properties: {} },
      async run(_args, scope, signal) {
        const result = await deps.relay(scope.threadId, 'iron_undo', {}, signal) as { ok?: boolean; error?: string };
        return { content: [textPart(result)], isError: result?.ok === false };
      },
    },
    {
      name: 'send_to_user',
      description: 'Show a formatted Markdown card directly in Iron\'s agent chat panel (for concise summaries, tables, or callouts).',
      inputSchema: {
        type: 'object',
        properties: {
          markdown: { type: 'string', description: 'Markdown content to display.' },
          title: { type: 'string', description: 'Optional short heading for the card.' },
        },
        required: ['markdown'],
      },
      async run(args, scope) {
        const markdown = typeof args.markdown === 'string' ? args.markdown.trim() : '';
        if (!markdown) return { content: [textPart('send_to_user requires non-empty `markdown`.')], isError: true };
        const title = typeof args.title === 'string' && args.title.trim() ? args.title.trim() : undefined;
        deps.sendCard(scope.threadId, title, markdown);
        return { content: [textPart('Displayed card in chat.')] };
      },
    },
    {
      name: 'ask_user',
      description: 'Ask the person one or more questions in an interactive card in Iron\'s chat panel and wait for their answers.',
      inputSchema: {
        type: 'object',
        properties: {
          questions: {
            type: 'array',
            description: 'One or more questions to present.',
            items: {
              type: 'object',
              properties: {
                question: { type: 'string' },
                header: { type: 'string' },
                multiSelect: { type: 'boolean' },
                options: {
                  type: 'array',
                  items: {
                    type: 'object',
                    properties: {
                      label: { type: 'string' },
                      description: { type: 'string' },
                    },
                    required: ['label'],
                  },
                },
              },
              required: ['question'],
            },
          },
        },
        required: ['questions'],
      },
      async run(args, scope, signal) {
        const questions = parseQuestions(args.questions);
        if (!questions.length) return { content: [textPart('ask_user requires at least one question.')], isError: true };
        const response = await deps.askUser(scope.threadId, questions, signal);
        if ('cancelled' in response) {
          return { content: [textPart(response.reason)], structuredContent: { cancelled: true, reason: response.reason } };
        }
        return { content: [textPart(response)], structuredContent: response };
      },
    },
    {
      name: 'show_html',
      description: 'Render self-contained interactive HTML/SVG/CSS in a sandboxed frame inside Iron\'s chat panel (for charts, diagnostics, or visual explanations).',
      inputSchema: {
        type: 'object',
        properties: {
          html: { type: 'string', description: 'Complete HTML document or fragment to render inside a sandboxed iframe.' },
          title: { type: 'string', description: 'Optional caption shown above the frame.' },
          height: { type: 'number', description: 'Optional initial frame height in CSS px (120–720, default 280).' },
        },
        required: ['html'],
      },
      async run(args, scope) {
        const html = typeof args.html === 'string' ? args.html : '';
        if (!html.trim()) return { content: [textPart('show_html requires non-empty `html`.')], isError: true };
        if (Buffer.byteLength(html, 'utf8') > MAX_HTML_BYTES) {
          return { content: [textPart(`show_html payload exceeds ${MAX_HTML_BYTES} bytes.`)], isError: true };
        }
        const attachmentId = randomUUID();
        const title = typeof args.title === 'string' && args.title.trim() ? args.title.trim() : undefined;
        const rawHeight = typeof args.height === 'number' && Number.isFinite(args.height) ? Math.round(args.height) : undefined;
        const height = rawHeight !== undefined ? Math.min(720, Math.max(120, rawHeight)) : undefined;
        deps.showHtml(scope.threadId, attachmentId, title, html, height);
        return {
          content: [textPart({ attachmentId, title })],
          structuredContent: { attachmentId },
        };
      },
    },
  ];
}

function bearerToken(request: Request): string {
  const header = request.headers.get('authorization');
  if (!header) return '';
  const space = header.indexOf(' ');
  if (space <= 0 || header.slice(0, space).toLowerCase() !== 'bearer') return '';
  return header.slice(space + 1).trim();
}

interface JsonRpcRequest {
  jsonrpc?: string;
  id?: string | number | null;
  method?: string;
  params?: Record<string, unknown>;
}

export function createMcpHandler(deps: McpHostDeps) {
  const tools = buildTools(deps);
  const byName = new Map(tools.map(t => [t.name, t]));

  async function dispatch(raw: unknown, scope: McpSessionScope, signal: AbortSignal): Promise<Record<string, unknown> | null> {
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
      return { jsonrpc: '2.0', id: null, error: { code: -32600, message: 'Invalid Request' } };
    }
    const { id, method, params } = raw as JsonRpcRequest;
    const isNotification = id === undefined;
    if (typeof method !== 'string') {
      return isNotification ? null : { jsonrpc: '2.0', id: id ?? null, error: { code: -32600, message: 'Invalid Request' } };
    }
    if (method.startsWith('notifications/')) return null;

    try {
      let result: unknown;
      switch (method) {
        case 'initialize':
          result = {
            protocolVersion: typeof params?.protocolVersion === 'string' ? params.protocolVersion : '2025-06-18',
            capabilities: { tools: {} },
            serverInfo: { name: 'iron', version: '0.1.0' },
          };
          break;
        case 'ping':
          result = {};
          break;
        case 'tools/list':
          result = {
            tools: tools.map(({ name, description, inputSchema }) => ({ name, description, inputSchema })),
          };
          break;
        case 'tools/call': {
          const name = typeof params?.name === 'string' ? params.name : '';
          const tool = byName.get(name);
          if (!tool) {
            return isNotification ? null : { jsonrpc: '2.0', id, error: { code: -32602, message: `Unknown tool: ${name}` } };
          }
          const rawArgs = params?.arguments;
          const args = rawArgs && typeof rawArgs === 'object' && !Array.isArray(rawArgs) ? rawArgs as Record<string, unknown> : {};
          try {
            result = await tool.run(args, scope, signal);
          } catch (error) {
            result = { content: [textPart(`Tool ${name} failed: ${error instanceof Error ? error.message : String(error)}`)], isError: true };
          }
          break;
        }
        default:
          if (isNotification) return null;
          return { jsonrpc: '2.0', id, error: { code: -32601, message: `Method not found: ${method}` } };
      }
      return isNotification ? null : { jsonrpc: '2.0', id, result };
    } catch (error) {
      if (isNotification) return null;
      return { jsonrpc: '2.0', id, error: { code: -32603, message: error instanceof Error ? error.message : String(error) } };
    }
  }

  return async function handleMcp(request: Request): Promise<Response> {
    // MCP HTTP endpoints must never accept cross-origin browser requests.
    if (request.headers.get('origin') !== null) return new Response('Forbidden', { status: 403 });
    const host = request.headers.get('host') ?? '';
    if (!/^(127\.0\.0\.1|localhost|\[::1\]):\d+$/.test(host)) return new Response('Forbidden', { status: 403 });

    const scope = deps.registry.resolve(bearerToken(request));
    if (!scope) return new Response('Unauthorized', { status: 401 });

    if (request.method === 'DELETE') return new Response(null, { status: 204 });
    if (request.method === 'GET') return new Response('Method Not Allowed', { status: 405, headers: { Allow: 'POST, DELETE' } });
    if (request.method !== 'POST') return new Response('Method Not Allowed', { status: 405, headers: { Allow: 'POST, DELETE' } });

    let payload: unknown;
    try {
      payload = await request.json();
    } catch {
      return Response.json({ jsonrpc: '2.0', id: null, error: { code: -32700, message: 'Parse error' } }, { status: 400 });
    }

    const headers = { 'Mcp-Session-Id': scope.sessionId };
    if (Array.isArray(payload)) {
      const replies = (await Promise.all(payload.map(item => dispatch(item, scope, request.signal)))).filter(Boolean);
      if (!replies.length) return new Response(null, { status: 202, headers });
      return Response.json(replies, { headers });
    }
    const reply = await dispatch(payload, scope, request.signal);
    if (!reply) return new Response(null, { status: 202, headers });
    return Response.json(reply, { headers });
  };
}
