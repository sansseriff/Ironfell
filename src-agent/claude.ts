/**
 * Claude Code through the Claude Agent SDK (plans/specs/native-agents.md §2):
 * the person's own `claude`, their own login and settings, one long-lived
 * query per thread fed in streaming-input mode. Permission prompts and
 * AskUserQuestion come back through `canUseTool` and become request items the
 * panel answers. Traps followed here (§6): Stop waits for the turn to start;
 * every way a turn ends settles its open tools and requests.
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
  setMode(mode: PermissionMode): void;
  close(): void;
}

export const CLAUDE_MODES: Record<PermissionMode, ClaudeMode> = {
  'full-access': 'bypassPermissions',
  'auto-edit': 'acceptEdits',
  supervised: 'default',
};

const OUTPUT_LIMIT = 8000;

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
}

/** 65 min tool timeout so blocking `ask_user` cards do not expire (TR-CL-37). */
const MCP_TOOL_TIMEOUT_MS = 65 * 60 * 1000;

export function claudeSession(thread: ThreadInfo, sink: Sink, options: ClaudeOptions): ProviderSession {
  let mode = thread.mode;
  let sessionId = thread.sessionId;
  let active: { query: Query; inbox: Inbox; abort: AbortController } | null = null;
  let turn: Turn | null = null;
  /** Whether the provider has shown it is working on the current turn (Stop is safe). */
  let started = false;
  let stopAsked = false;
  const items = new Map<string, Item>();
  const pending = new Map<string, Pending>();
  /** The streamed message each parent (root or subagent tool) is writing. */
  const streaming = new Map<string, string>();

  const emit = (item: Item) => { items.set(item.id, item); sink.item(item); };

  const canUseTool: CanUseTool = async (tool, input, { signal, suggestions, decisionReason, toolUseID }) => {
    if (!turn) return { behavior: 'deny', message: 'No turn is running.' };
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
          allowedTools: ['mcp__iron__*'],
        }
      : {};
    const q = query({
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
    sink.thread({ status: 'starting', phase: sessionId ? 'resume' : 'launch' });
    void (async () => {
      let failure: string | undefined;
      try {
        for await (const message of q) handle(message);
      } catch (error) {
        failure = error instanceof Error ? error.message : String(error);
      }
      if (active === current) active = null;
      if (turn) finishTurn(stopAsked ? 'interrupted' : 'failed', failure ?? 'Claude Code exited before the turn finished.');
      sink.thread(failure && !stopAsked ? { status: 'error', error: failure, phase: undefined } : { status: 'idle', phase: undefined });
    })();
  }

  function markStarted() {
    if (started || !turn) return;
    started = true;
    sink.thread({ status: 'running', phase: undefined, error: undefined });
    if (stopAsked) void active?.query.interrupt().catch(() => {});
  }

  function handle(message: SDKMessage) {
    markStarted();
    const parent = 'parent_tool_use_id' in message && message.parent_tool_use_id ? message.parent_tool_use_id : undefined;
    switch (message.type) {
      case 'system':
        if (message.subtype === 'init') {
          sessionId = message.session_id;
          sink.thread({ sessionId, model: message.model });
        }
        return;
      case 'stream_event': {
        if (!turn) return;
        const event = message.event as { type: string; index?: number; message?: { id: string }; content_block?: { type: string }; delta?: { type: string; text?: string; thinking?: string } };
        const key = parent ?? '';
        if (event.type === 'message_start' && event.message) streaming.set(key, event.message.id);
        const messageId = streaming.get(key);
        if (!messageId || event.index === undefined) return;
        const id = `${messageId}:${event.index}`;
        if (event.type === 'content_block_start' && event.content_block) {
          if (event.content_block.type === 'text') emit({ kind: 'assistant', id, turnId: turn.id, text: '', parentId: parent });
          if (event.content_block.type === 'thinking') emit({ kind: 'reasoning', id, turnId: turn.id, text: '', parentId: parent });
        }
        if (event.type === 'content_block_delta' && event.delta) {
          const text = event.delta.type === 'text_delta' ? event.delta.text : event.delta.type === 'thinking_delta' ? event.delta.thinking : undefined;
          const item = items.get(id);
          if (text && item && (item.kind === 'assistant' || item.kind === 'reasoning')) {
            item.text += text;
            sink.delta(id, text);
          }
        }
        return;
      }
      case 'assistant': {
        if (!turn) return;
        message.message.content.forEach((block, index) => {
          const id = `${message.message.id}:${index}`;
          if (block.type === 'text') emit({ kind: 'assistant', id, turnId: turn!.id, text: block.text, parentId: parent });
          else if (block.type === 'thinking' && block.thinking) emit({ kind: 'reasoning', id, turnId: turn!.id, text: block.thinking, parentId: parent });
          else if (block.type === 'tool_use' || block.type === 'server_tool_use' || block.type === 'mcp_tool_use') {
            const prior = items.get(block.id);
            emit({ kind: 'tool', id: block.id, turnId: turn!.id, name: block.name, input: block.input, status: prior?.kind === 'tool' ? prior.status : 'running', output: prior?.kind === 'tool' ? prior.output : undefined, parentId: parent });
          }
        });
        if (message.error) emit({ kind: 'notice', id: `${message.uuid}:error`, turnId: turn.id, level: 'error', text: String(message.error) });
        return;
      }
      case 'user': {
        const content = message.message.content;
        if (!turn || !Array.isArray(content)) return;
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
        // Status comes from is_error and terminal_reason, never subtype alone:
        // API failures arrive as `success` with is_error, and an interrupt can
        // look like success (TR-CL-4, TR-CL-5).
        const result = message as { subtype: string; is_error?: boolean; result?: string; errors?: string[]; total_cost_usd?: number; terminal_reason?: string };
        const text = result.errors?.join('\n') || (result.is_error ? result.result : undefined);
        if (stopAsked || /^aborted/.test(result.terminal_reason ?? '')) finishTurn('interrupted');
        else if (result.subtype !== 'success' || result.is_error) finishTurn('failed', text || result.terminal_reason || result.subtype, result.total_cost_usd);
        else finishTurn('completed', undefined, result.total_cost_usd);
        sink.thread({ status: 'idle' });
        return;
      }
      default:
        return;
    }
  }

  function finishTurn(status: Turn['status'], error?: string, costUsd?: number) {
    if (!turn) return;
    const ended = turn;
    turn = null;
    for (const id of [...pending.keys()]) settleRequest(id, 'cancelled', { behavior: 'deny', message: 'The turn ended.' });
    for (const item of items.values()) {
      if (item.kind === 'tool' && item.turnId === ended.id && item.status === 'running') emit({ ...item, status: 'failed', output: item.output ?? (status === 'interrupted' ? 'Stopped.' : 'Did not finish.') });
    }
    streaming.clear();
    sink.turn({ ...ended, status, endedAt: Date.now(), error, costUsd, reason: error && /usage limit|rate limit|quota/i.test(error) ? 'usage_limit' : undefined });
  }

  return {
    send(next, text) {
      if (turn) throw new Error('A turn is already running.');
      turn = next;
      started = false;
      stopAsked = false;
      sink.turn(next);
      if (!active) start();
      active!.inbox.push({ type: 'user', message: { role: 'user', content: text }, parent_tool_use_id: null });
    },
    interrupt() {
      if (!turn || stopAsked) return;
      stopAsked = true;
      for (const id of [...pending.keys()]) settleRequest(id, 'cancelled', { behavior: 'deny', message: 'The user stopped the turn.', interrupt: true });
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
    setMode(next) {
      mode = next;
      void active?.query.setPermissionMode(CLAUDE_MODES[next]).catch(() => {});
    },
    close() {
      if (turn) { stopAsked = true; finishTurn('interrupted'); }
      active?.inbox.close();
      active?.abort.abort();
      active = null;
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
