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
import {
  DraftStore,
  applyEdits,
  committedOf,
  compile,
  report,
  show,
  takeLedger,
  withLedger,
  MAX_DRAFT_BYTES,
  type Draft,
} from './drafts';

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
  /** The stored document id the thread is bound to, if any (pins failed-run drafts). */
  boundDocument?(threadId: string): string | undefined;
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
  const drafts = new DraftStore();

  /** Record a failed attempt on `existing`, or on a new draft pinned to the document it targeted. */
  function failed(
    scope: McpSessionScope, source: string, document: string | undefined, existing: Draft | undefined,
    outcome: Pick<Draft, 'failure' | 'error' | 'at'> & Partial<Pick<Draft, 'committed' | 'commits' | 'seen' | 'instance'>>,
  ): Draft {
    const draft = existing ?? drafts.create(scope, { source, document: document ?? deps.boundDocument?.(scope.threadId) ?? null });
    draft.attempts += 1;
    draft.failure = outcome.failure;
    draft.error = outcome.error;
    draft.at = outcome.at;
    // Only an attempt that reached Iron replaces what the last one left; a parse failure ran nothing.
    if (outcome.committed) {
      draft.committed = outcome.committed;
      draft.commits = (outcome.commits ?? []).slice(0, 20);
      draft.seen = outcome.seen ?? draft.seen;
      draft.instance = outcome.instance ?? draft.instance;
    }
    return draft;
  }

  /** Transpile and run `source` with the commit ledger; a failure keeps (or updates) a draft. */
  /** `expect`: a retry runs nothing unless the document is still at that version (`withLedger`). */
  async function runSource(scope: McpSessionScope, signal: AbortSignal, source: string, document: string | undefined, existing?: Draft, expect: number | null = null): Promise<McpToolResult> {
    const compiled = compile(source);
    if (!('js' in compiled)) {
      const draft = failed(scope, source, document, existing, { failure: 'parse', error: compiled.error, at: compiled.at });
      return { content: [textPart(report(draft))], structuredContent: report(draft), isError: true };
    }
    if (existing) existing.running = true;
    let result: any;
    try {
      result = await deps.relay(scope.threadId, 'iron_run', { document, script: withLedger(compiled.js, expect, existing?.instance ?? null, !!existing) }, signal);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      const draft = failed(scope, source, document, existing, { failure: 'relay', error: message, at: undefined, committed: 'unknown', commits: [] });
      return { content: [textPart(report(draft))], structuredContent: report(draft), isError: true };
    } finally {
      if (existing) existing.running = false;
    }
    const mark = takeLedger(result);
    if (existing && mark?.stale) {
      // Nothing ran: the draft, its attempts and its replay guard are as they were.
      const replaced = existing.instance !== null && existing.instance !== mark.instance;
      const refusal = {
        ...report(existing), stale: true, documentVersion: existing.seen, now: mark.start,
        error: replaced ? "Not run: the original document was reloaded or replaced." : `Not run: the document changed since the last attempt of ${existing.id} (version ${existing.seen} → ${mark.start}).`,
        next: replaced ? 'Inspect the newly installed document and start a fresh iron_run.' : 'Reread what the draft depends on (iron.humanDelta(), iron.source.read), patch it if needed, then retry with acceptChanges: true.',
      };
      return { content: [textPart(refusal)], structuredContent: refusal, isError: true };
    }
    const ledger = mark?.entries;
    const threw = !result || typeof result !== 'object' || result.ok === false;
    // A disposable preview can fail without ever reaching commit.
    const rejected = !threw && (ledger?.some(e => e.state === 'rejected') ||
      (result.returned?.ok === false && Array.isArray(result.returned.errors)));
    const formatted = formatRunResult(result);
    if (!threw && !rejected) {
      if (existing) drafts.delete(existing.id);
      if (!existing) return formatted;
      return { ...formatted, content: [...formatted.content, textPart({ draft: existing.id, succeeded: true, revision: existing.revision })] };
    }
    const error = threw
      ? String(result?.error ?? 'iron_run failed')
      : 'A transaction or preview was rejected. See the returned errors.';
    const draft = failed(scope, source, document, existing, {
      failure: threw ? 'runtime' : 'rejected', error, at: undefined, committed: committedOf(ledger), commits: ledger ?? [], seen: mark?.end ?? null, instance: mark?.instance ?? null,
    });
    return { ...formatted, content: [...formatted.content, textPart(report(draft))], structuredContent: report(draft), isError: true };
  }

  return [
    {
      name: 'iron_run',
      description: `${IRON_RUN_DESCRIPTION} A failed run keeps the script as a draft (up to 512 KiB) and returns its handle, revision, parse location when available and whether anything already committed: fix it with \`iron_draft\` instead of resending.`,
      inputSchema: IRON_RUN_SCHEMA,
      async run(args, scope, signal) {
        const script = typeof args.script === 'string' ? args.script : '';
        if (!script.trim()) return { content: [textPart('iron_run requires a non-empty `script`.')], isError: true };
        const document = typeof args.document === 'string' && args.document.trim() ? args.document.trim() : undefined;
        if (Buffer.byteLength(script, 'utf8') > MAX_DRAFT_BYTES) {
          // The retention limit must not cap ordinary authoring.
          const compiled = compile(script);
          if (!('js' in compiled)) return { content: [textPart(compiled.error)], isError: true };
          return formatRunResult(await deps.relay(scope.threadId, 'iron_run', { document, script: compiled.js }, signal));
        }
        return runSource(scope, signal, script, document);
      },
    },
    {
      name: 'iron_draft',
      description:
        'Repair and retry a failed `iron_run` script (its draft) without resending it. `show` returns numbered lines (`lines: [from, to]`, at most 80). `patch` applies exact-substring `edits` ([{ old, new }], each matching exactly once; all or none) at the given `revision`, and `retry: true` runs the patched draft right away. `retry` runs the draft at `revision` against the document it first targeted. A draft whose last attempt committed or may have committed is only retried with `confirmReplay: true`, after patching out the work already done. A retry runs nothing if the document changed since the last attempt (a person or another script edited it): reread, patch if needed, then pass `acceptChanges: true`. `discard` drops it. Drafts belong to this chat session.',
      inputSchema: {
        type: 'object',
        properties: {
          draft: { type: 'string', description: 'Draft handle returned by a failed iron_run.' },
          action: { type: 'string', enum: ['show', 'patch', 'retry', 'discard'] },
          revision: { type: 'number', description: 'The draft revision you are editing or running (required for patch and retry).' },
          edits: {
            type: 'array',
            description: 'For patch: exact replacements applied in order.',
            items: { type: 'object', properties: { old: { type: 'string' }, new: { type: 'string' } }, required: ['old', 'new'] },
          },
          retry: { type: 'boolean', description: 'For patch: run the draft after patching.' },
          confirmReplay: { type: 'boolean', description: 'Run even though the last attempt committed or may have committed.' },
          acceptChanges: { type: 'boolean', description: 'Run even though the document changed since the last attempt, after rereading what the draft depends on.' },
          lines: { type: 'array', items: { type: 'number' }, minItems: 2, maxItems: 2, description: 'For show: [from, to], 1-based inclusive.' },
        },
        required: ['draft', 'action'],
      },
      async run(args, scope, signal) {
        const id = typeof args.draft === 'string' ? args.draft.trim() : '';
        const draft = drafts.get(scope, id);
        const fail = (text: string, extra?: Record<string, unknown>) =>
          ({ content: [textPart(extra ? { error: text, ...extra } : text)], isError: true });
        if (!draft) return fail(`No draft ${JSON.stringify(id)} in this session. Drafts belong to one chat session, at most 8 are kept, and a successful retry or discard removes one.`);
        if (draft.running) return fail(`Draft ${draft.id} is running; wait for that attempt to finish.`);
        draft.touched = Date.now();
        const action = args.action;
        if (action === 'show') return { content: [textPart(show(draft, args.lines)), textPart(report(draft))] };
        if (action === 'discard') {
          drafts.delete(draft.id);
          return { content: [textPart({ draft: draft.id, discarded: true })] };
        }
        if (action !== 'patch' && action !== 'retry') return fail('`action` must be show, patch, retry or discard.');
        if (args.revision !== draft.revision) {
          return fail(`Stale revision: draft ${draft.id} is at revision ${draft.revision}. Nothing was changed or run.`, { draft: draft.id, revision: draft.revision });
        }
        let diff: string | undefined;
        if (action === 'patch') {
          const patched = applyEdits(draft.source, args.edits);
          if ('error' in patched) return fail(patched.error, { draft: draft.id, revision: draft.revision });
          draft.source = patched.source;
          draft.revision += 1;
          diff = patched.diff;
          if (args.retry !== true) {
            const parsed = compile(draft.source);
            const check = 'js' in parsed ? { parses: true } : { parses: false, parseError: parsed.error, ...(parsed.at ? { at: `line ${parsed.at.line}, column ${parsed.at.column}` } : {}) };
            return { content: [textPart(diff), textPart({ draft: draft.id, revision: draft.revision, ...check, committed: draft.committed })] };
          }
        }
        if (!draft.document) return fail(report(draft).next as string, report(draft));
        if (draft.committed !== 'none' && args.confirmReplay !== true) {
          const why = draft.committed === 'some' ? 'already committed changes' : 'may already have committed changes';
          const content = [textPart({ error: `Not run: the last attempt of ${draft.id} ${why}. Make sure the draft no longer repeats them, then retry with confirmReplay: true.`, ...report(draft) })];
          return { content: diff ? [textPart(diff), ...content] : content, isError: true };
        }
        const result = await runSource(scope, signal, draft.source, draft.document, draft, args.acceptChanges === true ? null : draft.seen);
        return diff ? { ...result, content: [textPart(diff), ...result.content] } : result;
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
