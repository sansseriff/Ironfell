/**
 * Claude Code through the Claude Agent SDK (plans/specs/native-agents.md §2):
 * the person's own `claude`, their own login and settings, one long-lived
 * query per thread fed in streaming-input mode. Permission prompts and
 * AskUserQuestion come back through `canUseTool` and become request items the
 * panel answers. Traps followed here (§6): Stop waits for the turn to start;
 * every way a turn ends settles its open tools and requests; block IDs track
 * per-kind counters (TR-CL-10); terminal failures are classified before the
 * success fallback (TR-CL-4/5).
 */
import { query, type CanUseTool, type PermissionMode as ClaudeMode, type PermissionResult, type Query, type SDKMessage, type SDKUserMessage } from '@anthropic-ai/claude-agent-sdk';
import type { Item, PermissionMode, Question, RequestResponse, ThreadInfo, Turn } from '../src-ui/agent/protocol';

export interface Sink {
  item(item: Item): void;
  delta(itemId: string, text: string): void;
  turn(turn: Turn): void;
  thread(patch: Partial<ThreadInfo>): void;
}

export interface ProviderSession {
  send(turn: Turn, text: string): void;
  interrupt(): void;
  respond(requestId: string, response: RequestResponse): boolean;
  setMode(mode: PermissionMode): Promise<void> | void;
  close(): Promise<void> | void;
}

export const CLAUDE_MODES: Record<PermissionMode, ClaudeMode> = {
  'full-access': 'bypassPermissions',
  'auto-edit': 'acceptEdits',
  supervised: 'default',
};

/** Read-only / UI Iron MCP tools safe to auto-allow in every permission mode.
 *  `iron_run` and `iron_undo` are intentionally omitted so supervised/auto-edit
 *  modes route them through `canUseTool` approval cards. */
const AUTO_ALLOWED_IRON_TOOLS = [
  'mcp__iron__iron_capture',
  'mcp__iron__iron_help',
  'mcp__iron__send_to_user',
  'mcp__iron__ask_user',
  'mcp__iron__show_html',
];

const OUTPUT_LIMIT = 8000;
const STOP_TIMEOUT_MS = 10_000;
/** 65 min tool timeout so blocking `ask_user` cards do not expire (TR-CL-37). */
const MCP_TOOL_TIMEOUT_MS = 65 * 60 * 1000;
const NORMAL_TERMINAL_REASONS = new Set(['', 'completed', 'end_turn', 'tool_use', 'stop_sequence']);

/** A queue the SDK reads as its prompt stream. */
class Inbox implements AsyncIterable<SDKUserMessage> {
  private queued: SDKUserMessage[] = [];
  private waiting: ((r: IteratorResult<SDKUserMessage>) => void) | null = null;
  private closed = false;
  push(message: SDKUserMessage) {
    if (this.waiting) { const w = this.waiting; this.waiting = null; w({ value: message, done: false }); }
    else this.queued.push(message);
  }
  close() {
    this.closed = true;
    this.waiting?.({ value: undefined, done: true });
    this.waiting = null;
  }
  [Symbol.asyncIterator](): AsyncIterator<SDKUserMessage> {
    return {
      next: () => {
        const next = this.queued.shift();
        if (next) return Promise.resolve({ value: next, done: false });
        if (this.closed) return Promise.resolve({ value: undefined, done: true });
        return new Promise(resolve => { this.waiting = resolve; });
      },
    };
  }
}

interface Pending { item: Extract<Item, { kind: 'request' }>; resolve(result: PermissionResult): void; input: Record<string, unknown>; suggestions?: unknown[] }

export interface ClaudeOptions {
  executable: string;
  env: Record<string, string | undefined>;
  /** Appended to Claude Code's own system prompt. */
  instructions?: string;
  /** Iron's per-session loopback MCP server (NA-2). */
  mcp?: { endpoint: string; authorizationHeader: string };
  /** Test seam: override SDK `query` factory. */
  queryFn?: typeof query;
}

export function claudeSession(thread: ThreadInfo, sink: Sink, options: ClaudeOptions): ProviderSession {
  let mode = thread.mode;
  let sessionId = thread.sessionId;
  let closed = false;
  let active: { query: Query; inbox: Inbox; abort: AbortController } | null = null;
  let turn: Turn | null = null;
  /** Whether the provider has shown foreground progress on the current turn (Stop is safe). */
  let started = false;
  let stopAsked = false;
  let stopFallback: ReturnType<typeof setTimeout> | null = null;
  const items = new Map<string, Item>();
  const pending = new Map<string, Pending>();
  /** The streamed message id each parent (root or subagent tool) is writing. */
  const streaming = new Map<string, string>();
  /** Streamed `${messageId}:${event.index}` -> stable kind-indexed item id (TR-CL-10). */
  const streamBlockIds = new Map<string, string>();
  /** Per-(messageId, kind) counters for streamed blocks and final assistant snapshots (TR-CL-10). */
  const streamKindCounts = new Map<string, number>();
  const snapshotKindCounts = new Map<string, number>();

  const nextBlockId = (counts: Map<string, number>, messageId: string, kind: 'text' | 'thinking'): string => {
    const key = `${messageId}:${kind}`;
    const idx = counts.get(key) ?? 0;
    counts.set(key, idx + 1);
    return `${messageId}:${kind}:${idx}`;
  };

  const emit = (item: Item) => {
    if (closed) return;
    items.set(item.id, item);
    // Clone so host snapshot mutations (deltas) never mutate the driver's copy (preventing double-append).
    sink.item({ ...item });
  };

  const emitThread = (patch: Partial<ThreadInfo>) => {
    if (!closed) sink.thread(patch);
  };

  const canUseTool: CanUseTool = async (tool, input, { signal, suggestions, decisionReason, toolUseID }) => {
    if (closed || !turn) return { behavior: 'deny', message: 'No turn is running.' };
    markStarted();
    const id = `request:${toolUseID ?? crypto.randomUUID()}`;
    const questions = tool === 'AskUserQuestion' ? readQuestions(input) : null;
    const item: Extract<Item, { kind: 'request' }> = {
      kind: 'request', id, turnId: turn.id, status: 'pending',
      body: questions ? { type: 'question', questions } : { type: 'approval', tool, input, reason: decisionReason, canRemember: !!suggestions?.length },
    };
    emit(item);
    return new Promise<PermissionResult>(resolve => {
      pending.set(id, { item, resolve, input, suggestions });
      signal.addEventListener('abort', () => settleRequest(id, 'cancelled', { behavior: 'deny', message: 'Cancelled.' }), { once: true });
    });
  };

  function settleRequest(id: string, status: 'resolved' | 'cancelled', result: PermissionResult, answer?: string) {
    const entry = pending.get(id);
    if (!entry) return false;
    pending.delete(id);
    emit({ ...entry.item, status, answer });
    entry.resolve(result);
    return true;
  }

  function armStopFallback() {
    if (stopFallback) return;
    stopFallback = setTimeout(() => {
      stopFallback = null;
      if (closed || !turn) return;
      const stale = active;
      active = null;
      stale?.inbox.close();
      stale?.abort.abort();
      try { stale?.query.close(); } catch { /* ignore */ }
      finishTurn('interrupted');
      emitThread({ status: 'idle', phase: undefined });
    }, STOP_TIMEOUT_MS);
  }

  function start() {
    const inbox = new Inbox();
    const abort = new AbortController();
    // On resume, wait for MCP servers before sending the first prompt (TR-CL-36).
    const spawnEnv = sessionId && options.mcp && options.env.MCP_CONNECTION_NONBLOCKING === undefined
      ? { ...options.env, MCP_CONNECTION_NONBLOCKING: '0' }
      : options.env;
    const mcpOptions = options.mcp
      ? {
          mcpServers: {
            iron: {
              type: 'http' as const,
              url: options.mcp.endpoint,
              headers: { Authorization: options.mcp.authorizationHeader },
              timeout: MCP_TOOL_TIMEOUT_MS,
              alwaysLoad: true,
            },
          },
          mcpServersDelivery: 'initialize' as const,
          allowedTools: AUTO_ALLOWED_IRON_TOOLS,
        }
      : {};
    const q = (options.queryFn ?? query)({
      prompt: inbox,
      options: {
        abortController: abort,
        cwd: thread.cwd,
        pathToClaudeCodeExecutable: options.executable,
        env: spawnEnv,
        model: thread.model,
        permissionMode: CLAUDE_MODES[mode],
        // Lets a thread switch into full access later without a new process.
        allowDangerouslySkipPermissions: true,
        canUseTool,
        includePartialMessages: true,
        systemPrompt: options.instructions ? { type: 'preset', preset: 'claude_code', append: options.instructions } : { type: 'preset', preset: 'claude_code' },
        ...mcpOptions,
        ...(sessionId ? { resume: sessionId } : {}),
      },
    });
    const current = { query: q, inbox, abort };
    active = current;
    emitThread({ status: 'starting', phase: sessionId ? 'resume' : 'launch' });
    void (async () => {
      let failure: string | undefined;
      try {
        for await (const message of q) {
          if (closed || active !== current) break;
          handle(message);
        }
      } catch (error) {
        failure = error instanceof Error ? error.message : String(error);
      }
      if (closed || active !== current) return;
      active = null;
      if (turn) finishTurn(stopAsked ? 'interrupted' : 'failed', failure ?? 'Claude Code exited before the turn finished.');
      emitThread(failure && !stopAsked ? { status: 'error', error: failure, phase: undefined } : { status: 'idle', phase: undefined });
    })();
  }

  function markStarted() {
    if (closed || started || !turn) return;
    started = true;
    emitThread({ status: 'running', phase: undefined, error: undefined });
    if (stopAsked) {
      armStopFallback();
      void active?.query.interrupt().catch(() => {});
    }
  }

  function matchesPromptUuid(message: { user_message_uuid?: string; user_message_uuids?: string[] }): boolean {
    if (!turn) return false;
    const uuids = Array.isArray(message.user_message_uuids) ? message.user_message_uuids : [];
    const single = typeof message.user_message_uuid === 'string' ? message.user_message_uuid : undefined;
    if (uuids.length === 0 && !single) return true;
    return uuids.includes(turn.id) || single === turn.id;
  }

  function handle(message: SDKMessage) {
    if (closed) return;
    const parent = 'parent_tool_use_id' in message && message.parent_tool_use_id ? message.parent_tool_use_id : undefined;
    switch (message.type) {
      case 'system':
        // `system/init` and `system/status` are session lifecycle events, not turn startup (TR-CL-1).
        if (message.subtype === 'init') {
          sessionId = message.session_id;
          emitThread({ sessionId, model: message.model });
        }
        return;
      case 'stream_event': {
        if (!turn) return;
        const meta = message as { user_message_uuid?: string; user_message_uuids?: string[] };
        if (!parent && !matchesPromptUuid(meta)) return;
        if (!parent) markStarted();
        const event = message.event as { type: string; index?: number; message?: { id: string }; content_block?: { type: string }; delta?: { type: string; text?: string; thinking?: string } };
        const key = parent ?? '';
        if (event.type === 'message_start' && event.message) streaming.set(key, event.message.id);
        const messageId = streaming.get(key);
        if (!messageId || event.index === undefined) return;
        const blockKey = `${messageId}:${event.index}`;
        if (event.type === 'content_block_start' && event.content_block) {
          if (event.content_block.type === 'text') {
            const id = nextBlockId(streamKindCounts, messageId, 'text');
            streamBlockIds.set(blockKey, id);
            emit({ kind: 'assistant', id, turnId: turn.id, text: '', parentId: parent });
          } else if (event.content_block.type === 'thinking') {
            const id = nextBlockId(streamKindCounts, messageId, 'thinking');
            streamBlockIds.set(blockKey, id);
            emit({ kind: 'reasoning', id, turnId: turn.id, text: '', parentId: parent });
          }
        }
        if (event.type === 'content_block_delta' && event.delta) {
          const id = streamBlockIds.get(blockKey);
          const text = event.delta.type === 'text_delta' ? event.delta.text : event.delta.type === 'thinking_delta' ? event.delta.thinking : undefined;
          const item = id ? items.get(id) : undefined;
          if (id && text && item && (item.kind === 'assistant' || item.kind === 'reasoning')) {
            item.text += text;
            sink.delta(id, text);
          }
        }
        return;
      }
      case 'assistant': {
        if (!turn) return;
        const meta = message as { user_message_uuid?: string; user_message_uuids?: string[] };
        if (!parent && !matchesPromptUuid(meta)) return;
        if (!parent) markStarted();
        const messageId = message.message.id;
        for (const block of message.message.content) {
          if (block.type === 'text') {
            const id = nextBlockId(snapshotKindCounts, messageId, 'text');
            emit({ kind: 'assistant', id, turnId: turn.id, text: block.text, parentId: parent });
          } else if (block.type === 'thinking' && block.thinking) {
            const id = nextBlockId(snapshotKindCounts, messageId, 'thinking');
            emit({ kind: 'reasoning', id, turnId: turn.id, text: block.thinking, parentId: parent });
          } else if (block.type === 'tool_use' || block.type === 'server_tool_use' || block.type === 'mcp_tool_use') {
            const prior = items.get(block.id);
            emit({ kind: 'tool', id: block.id, turnId: turn.id, name: block.name, input: block.input, status: prior?.kind === 'tool' ? prior.status : 'running', output: prior?.kind === 'tool' ? prior.output : undefined, parentId: parent });
          }
        }
        if (message.error) emit({ kind: 'notice', id: `${message.uuid}:error`, turnId: turn.id, level: 'error', text: String(message.error) });
        return;
      }
      case 'user': {
        if (!turn) return;
        const msgUuid = (message as { uuid?: string }).uuid;
        if (!parent && msgUuid && msgUuid === turn.id) markStarted();
        const content = message.message.content;
        if (!Array.isArray(content)) return;
        for (const block of content) {
          if (block.type !== 'tool_result') continue;
          const tool = items.get(block.tool_use_id);
          if (tool?.kind !== 'tool') continue;
          emit({ ...tool, status: block.is_error ? 'failed' : 'completed', output: resultText(block.content) });
        }
        return;
      }
      case 'result': {
        if (!turn) return;
        // Ignore subagent / background task-notification results and results stamped for
        // a different user_message_uuid so they never terminate the foreground turn (TR-CL-26).
        const result = message as {
          subtype: string;
          is_error?: boolean;
          result?: string;
          errors?: string[];
          total_cost_usd?: number;
          terminal_reason?: string;
          api_error_status?: number;
          parent_tool_use_id?: string | null;
          is_synthetic_task_notification?: boolean;
          origin?: { kind?: string };
          user_message_uuid?: string;
          user_message_uuids?: string[];
        };
        if (
          result.parent_tool_use_id
          || result.subtype === 'task_notification'
          || result.is_synthetic_task_notification
          || result.origin?.kind === 'task-notification'
          || !matchesPromptUuid(result)
        ) return;
        // Status comes from is_error, terminal_reason, and api_error_status, never subtype alone (TR-CL-4, TR-CL-5).
        const terminalReason = result.terminal_reason ?? '';
        const text = result.errors?.join('\n') || (result.is_error ? result.result : undefined);
        const isFailureReason = !!terminalReason && !NORMAL_TERMINAL_REASONS.has(terminalReason) && !/^aborted/.test(terminalReason);
        const isApiFailure = typeof result.api_error_status === 'number' && result.api_error_status >= 400;
        const isUsageLimit = terminalReason === 'blocking_limit' || terminalReason === 'rapid_refill_breaker' || result.api_error_status === 429;
        if (stopAsked || /^aborted/.test(terminalReason)) finishTurn('interrupted');
        else if (result.subtype !== 'success' || result.is_error || isFailureReason || isApiFailure) {
          const detail = text || terminalReason || (isApiFailure ? `API error ${result.api_error_status}` : result.subtype);
          finishTurn('failed', detail, result.total_cost_usd, isUsageLimit ? 'usage_limit' : undefined);
        } else {
          finishTurn('completed', undefined, result.total_cost_usd);
        }
        emitThread({ status: 'idle' });
        return;
      }
      default:
        return;
    }
  }

  function finishTurn(status: Turn['status'], error?: string, costUsd?: number, forcedReason?: Turn['reason']) {
    if (!turn) return;
    const ended = turn;
    turn = null;
    if (stopFallback) { clearTimeout(stopFallback); stopFallback = null; }
    for (const id of [...pending.keys()]) settleRequest(id, 'cancelled', { behavior: 'deny', message: 'The turn ended.' });
    for (const item of items.values()) {
      if (item.kind === 'tool' && item.turnId === ended.id && item.status === 'running') emit({ ...item, status: 'failed', output: item.output ?? (status === 'interrupted' ? 'Stopped.' : 'Did not finish.') });
    }
    streaming.clear();
    streamBlockIds.clear();
    streamKindCounts.clear();
    snapshotKindCounts.clear();
    const reason = forcedReason ?? (error && /usage limit|rate limit|quota|blocking_limit/i.test(error) ? 'usage_limit' : undefined);
    if (!closed) sink.turn({ ...ended, status, endedAt: Date.now(), error, costUsd, reason });
  }

  return {
    send(next, text) {
      if (closed) throw new Error('The session is closed.');
      if (turn) throw new Error('A turn is already running.');
      turn = next;
      started = false;
      stopAsked = false;
      sink.turn(next);
      try {
        if (!active) start();
        active!.inbox.push({
          type: 'user',
          uuid: next.id,
          session_id: sessionId ?? '',
          message: { role: 'user', content: text },
          parent_tool_use_id: null,
        } as SDKUserMessage);
      } catch (error) {
        const msg = error instanceof Error ? error.message : String(error);
        finishTurn('failed', msg);
        emitThread({ status: 'error', error: msg, phase: undefined });
      }
    },
    interrupt() {
      if (closed || !turn || stopAsked) return;
      stopAsked = true;
      for (const id of [...pending.keys()]) settleRequest(id, 'cancelled', { behavior: 'deny', message: 'The user stopped the turn.', interrupt: true });
      armStopFallback();
      // An interrupt before the provider registered the prompt can be lost
      // (§6): markStarted sends it once the turn shows signs of life.
      if (started) void active?.query.interrupt().catch(() => {});
    },
    respond(requestId, response) {
      const entry = pending.get(requestId);
      if (!entry) return false;
      if ('answers' in response) {
        return settleRequest(requestId, 'resolved', { behavior: 'allow', updatedInput: { ...entry.input, answers: response.answers } }, Object.values(response.answers).join('; '));
      }
      if (response.decision === 'deny') return settleRequest(requestId, 'resolved', { behavior: 'deny', message: 'The user declined this.' }, 'Declined');
      return settleRequest(requestId, 'resolved', {
        behavior: 'allow',
        ...(response.decision === 'allow-session' && entry.suggestions ? { updatedPermissions: entry.suggestions as never } : {}),
      }, response.decision === 'allow-session' ? 'Allowed for this session' : 'Allowed');
    },
    async setMode(next) {
      if (turn) throw new Error('Wait for the turn to finish before changing permission mode.');
      if (active) await active.query.setPermissionMode(CLAUDE_MODES[next]);
      mode = next;
    },
    close() {
      if (closed) return;
      closed = true;
      if (stopFallback) { clearTimeout(stopFallback); stopFallback = null; }
      if (turn) { stopAsked = true; finishTurn('interrupted'); }
      const stale = active;
      active = null;
      stale?.inbox.close();
      stale?.abort.abort();
      try { stale?.query.close(); } catch { /* ignore */ }
    },
  };
}

function readQuestions(input: Record<string, unknown>): Question[] {
  const list = Array.isArray(input.questions) ? input.questions : [];
  return list.flatMap((entry): Question[] => {
    if (!entry || typeof entry !== 'object') return [];
    const q = entry as Record<string, unknown>;
    if (typeof q.question !== 'string') return [];
    const options = Array.isArray(q.options) ? q.options.flatMap(o => o && typeof o === 'object' && typeof (o as { label?: unknown }).label === 'string'
      ? [{ label: (o as { label: string }).label, description: typeof (o as { description?: unknown }).description === 'string' ? (o as { description: string }).description : undefined }] : []) : [];
    return [{ question: q.question, header: typeof q.header === 'string' ? q.header : undefined, options, multiSelect: q.multiSelect === true }];
  });
}

function resultText(content: unknown): string {
  const text = typeof content === 'string' ? content
    : Array.isArray(content) ? content.map(part => part && typeof part === 'object' && 'text' in part ? String(part.text) : part?.type === 'image' ? '[image]' : '').join('\n')
    : '';
  return text.length > OUTPUT_LIMIT ? `${text.slice(0, OUTPUT_LIMIT)}\n… (${text.length - OUTPUT_LIMIT} more characters)` : text;
}
