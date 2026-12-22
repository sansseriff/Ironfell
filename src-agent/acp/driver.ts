/**
 * ACP (Agent Client Protocol) stdio JSON-RPC 2.0 driver for Iron
 * (plans/specs/native-agents.md §3, NA-6). Drives Antigravity (`agy acp`) and
 * any standard ACP CLI agent.
 *
 * Incorporates provider traps from plans/notes/t3-provider-traps.md:
 * - TR-ACP-1..6: int32 request IDs, notifications without `id`, chunked UTF-8 line
 *   framing (128 MiB cap), blank/stray stdout tolerance (including TR-AG-4 auth URL
 *   lines), schema-invalid `session/update` tolerance, 250 ms exit-code wait.
 * - TR-ACP-7..12/14..18/22: 90 s init timeout, v1/v2 initialize shape, gated
 *   `session/cancel`, tool status & update merging, exact `optionId` replies,
 *   HTTP-vs-stdio MCP selection (`--mcp-stdio-bridge` fallback).
 * - TR-AG-1..6/10..14/17: `AGY_CLI_DISABLE_AUTO_UPDATE=true`, eager `authenticate`,
 *   `_meta.antigravity` (`systemPrompt.append`, `eagerMcpServers`), `acceptsUnadvertisedHttpMcp`,
 *   `fs.writeTextFile: false`, `interaction_` question decoding, `exit_code` failure check,
 *   and `QUOTA_EXHAUSTED` classification.
 */
import { randomUUID } from 'node:crypto';
import type { Item, PermissionMode, Question, RequestResponse, ThreadInfo, Turn } from '../../src-ui/agent/protocol';
import type { ProviderSession, Sink } from '../claude';
import type { McpSessionConfig } from '../mcp/registry';
import { buildStdioBridgeServerConfig } from '../mcp/stdio-bridge';
import { StdioJsonRpcClient } from '../rpc-stdio';
import { acpPermissionDisposition, unknownRecord } from './policy';

const INIT_TIMEOUT_MS = 90_000;
const RPC_TIMEOUT_MS = 120_000;
const MAX_TOOL_OUTPUT_CHARS = 32_768;

const AUTH_URL_LINE = /Open the following link to authenticate the ACP server:\s*(https?:\/\/\S+)/i;

export function parseAcpVersion(raw: string | null | undefined): [number, number, number] | undefined {
  const m = /^(?:v|agy_acp_server_)?(\d+)\.(\d+)\.(\d+)/.exec(raw?.trim() ?? '');
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : undefined;
}

function versionGte(v: [number, number, number] | undefined, target: [number, number, number]): boolean {
  if (!v) return false;
  for (let i = 0; i < 3; i++) {
    if (v[i]! !== target[i]!) return v[i]! > target[i]!;
  }
  return true;
}

/** Low-level NDJSON JSON-RPC 2.0 client over an ACP stdio child process. */
export class AcpStdioClient extends StdioJsonRpcClient {
  onAuthUrl: (url: string) => void = () => {};

  constructor(
    executable: string,
    args: string[],
    cwd: string,
    env: Record<string, string | undefined>,
  ) {
    super(executable, args, cwd, env, {
      label: 'ACP agent',
      jsonRpcVersion: true,
      onRawLine: (line) => {
        const m = AUTH_URL_LINE.exec(line);
        if (m?.[1]) { this.onAuthUrl(m[1]); return true; }
        return false;
      },
      onStderr: (text) => {
        for (const line of text.split(/\r?\n/)) {
          const m = AUTH_URL_LINE.exec(line);
          if (m?.[1]) this.onAuthUrl(m[1]);
        }
      },
    });
  }
}

export interface AcpSessionConfig {
  executable: string;
  args: string[];
  env: Record<string, string | undefined>;
  instructions: string;
  mcp?: McpSessionConfig;
  flavor?: 'antigravity' | 'generic';
  authMethodId?: string;
  acceptsUnadvertisedHttpMcp?: boolean;
}

interface PendingPermission {
  item: Extract<Item, { kind: 'request' }>;
  policyKind: string;
  options: { optionId: string; kind?: string; name?: string }[];
  isQuestion: boolean;
  questionKeys?: { key: string; otherKey: string; question: Question }[];
  resolve(result: unknown): void;
}

function classifyQuota(text: string): boolean {
  return /quota_exhausted|usage.?limit|rate.?limit|429|out of (?:usage|credits)/i.test(text);
}

function normalizeToolStatus(raw: unknown): 'running' | 'completed' | 'failed' {
  const s = typeof raw === 'string' ? raw.toLowerCase() : '';
  if (s === 'completed' || s === 'succeeded' || s === 'success') return 'completed';
  if (s === 'failed' || s === 'error' || s === 'cancelled' || s === 'canceled') return 'failed';
  return 'running';
}

function extractTextFromContent(content: unknown): string {
  if (typeof content === 'string') return content;
  if (!content || typeof content !== 'object') return '';
  if (Array.isArray(content)) {
    return content.map(extractTextFromContent).filter(Boolean).join('\n');
  }
  const rec = content as Record<string, unknown>;
  if (typeof rec.text === 'string') return rec.text;
  if (rec.content) return extractTextFromContent(rec.content);
  return '';
}

function parseAntigravityQuestions(toolCall: Record<string, unknown>): {
  questions: Question[];
  keys: { key: string; otherKey: string; question: Question }[];
} | null {
  const rawInput = unknownRecord(toolCall.rawInput);
  const rawQuestions = rawInput && Array.isArray(rawInput.questions) ? rawInput.questions : null;
  if (!rawQuestions?.length) return null;
  const entries = rawQuestions
    .map((q, index) => {
      const rec = unknownRecord(q);
      if (!rec || typeof rec.question !== 'string') return null;
      const options = Array.isArray(rec.options)
        ? rec.options.flatMap(o => {
            if (typeof o === 'string') return [{ label: o }];
            const oRec = unknownRecord(o);
            if (oRec && typeof oRec.label === 'string') {
              return [{ label: oRec.label, description: typeof oRec.description === 'string' ? oRec.description : undefined }];
            }
            return [];
          })
        : [];
      const key = typeof rec.id === 'string' && rec.id ? rec.id : `q${index + 1}`;
      return {
        order: Number(/^q(\d+)$/i.exec(key)?.[1] ?? index + 1),
        key,
        otherKey: `${key}_other`,
        question: {
          id: key,
          question: rec.question,
          header: typeof rec.header === 'string' ? rec.header : undefined,
          options,
          multiSelect: rec.multiSelect === true || rec.is_multi_select === true,
        } satisfies Question,
      };
    })
    .filter((e): e is NonNullable<typeof e> => e !== null)
    .sort((a, b) => a.order - b.order); // TR-AG-12: numerical sort for q1..q10
  if (!entries.length) return null;
  return {
    questions: entries.map(e => e.question),
    keys: entries.map(({ key, otherKey, question }) => ({ key, otherKey, question })),
  };
}

function pickOptionId(
  options: { optionId: string; kind?: string }[],
  preferredKinds: string[],
): string | undefined {
  for (const kind of preferredKinds) {
    const found = options.find(o => o.kind === kind);
    if (found) return found.optionId;
  }
  return undefined;
}

export function acpSession(
  thread: ThreadInfo,
  sink: Sink,
  config: AcpSessionConfig,
): ProviderSession {
  let client: AcpStdioClient | null = null;
  let acpSessionId: string | null = thread.sessionId ?? null;
  let agentCapabilities: Record<string, unknown> = {};
  let agentVersion: [number, number, number] | undefined;
  let readyPromise: Promise<void> | null = null;
  let closed = false;

  let turn: Turn | null = null;
  let stopAsked = false;
  let promptOnWire = false;
  let cancelPending = false;
  let forceStopTimer: ReturnType<typeof setTimeout> | null = null;
  let assistantItemId: string | null = null;
  let reasoningItemId: string | null = null;
  let lastTurnText = '';
  let instructionsSent = !!thread.sessionId;

  const openTools = new Map<string, Extract<Item, { kind: 'tool' }>>();
  const toolKinds = new Map<string, string>();
  const pendingPerms = new Map<string, PendingPermission>();
  const sessionAllowances = new Set<string>();
  let currentMode: PermissionMode = thread.mode;

  const emitItem = (item: Item) => { if (!closed) sink.item({ ...item }); };
  const emitDelta = (itemId: string, text: string) => { if (!closed) sink.delta(itemId, text); };
  const emitTurn = (t: Turn) => { if (!closed) sink.turn({ ...t }); };
  const emitThread = (change: Partial<ThreadInfo>) => { if (!closed) sink.thread(change); };

  const retireClient = (target: AcpStdioClient | null): Promise<void> => {
    if (!target) return Promise.resolve();
    if (client === target) {
      client = null;
      readyPromise = null;
    }
    target.onNotification = () => {};
    target.onServerRequest = async () => ({ outcome: { outcome: 'cancelled' } });
    target.onFailure = () => {};
    return target.close();
  };

  const settleOpenTools = (status: 'completed' | 'failed') => {
    for (const [, tool] of openTools) {
      if (tool.status === 'running') {
        tool.status = status;
        emitItem(tool);
      }
    }
    openTools.clear();
  };

  const cancelPendingPerms = () => {
    for (const [, entry] of pendingPerms) {
      entry.item.status = 'cancelled';
      emitItem(entry.item);
      entry.resolve({ outcome: { outcome: 'cancelled' } });
    }
    pendingPerms.clear();
  };

  const finishTurn = (status: Turn['status'], error?: string, reason?: Turn['reason']) => {
    if (forceStopTimer) { clearTimeout(forceStopTimer); forceStopTimer = null; }
    cancelPendingPerms();
    settleOpenTools(status === 'completed' ? 'completed' : 'failed');
    assistantItemId = null;
    reasoningItemId = null;
    promptOnWire = false;
    cancelPending = false;
    stopAsked = false;
    if (turn) {
      const finished: Turn = {
        ...turn,
        status,
        endedAt: Date.now(),
        ...(error ? { error } : {}),
        ...(reason ? { reason } : {}),
      };
      turn = null;
      emitTurn(finished);
    }
    emitThread({
      status: status === 'failed' ? 'error' : 'idle',
      phase: undefined,
      error: status === 'failed' ? error : undefined,
    });
  };

  const handleSessionUpdate = (params: unknown) => {
    const rec = unknownRecord(params);
    if (!rec) return;
    if (acpSessionId && typeof rec.sessionId === 'string' && rec.sessionId !== acpSessionId) return;
    const update = unknownRecord(rec.update) ?? rec;
    const kind = typeof update.sessionUpdate === 'string'
      ? update.sessionUpdate
      : typeof update.type === 'string'
        ? update.type
        : '';
    if (!turn) return; // TR-ACP-20/21: ignore replayed or post-turn updates when idle

    switch (kind) {
      case 'user_message':
      case 'user_message_chunk':
        // TR-ACP-15: swallow echoed user prompt so no duplicate bubble appears.
        return;

      case 'agent_message_chunk': {
        const text = extractTextFromContent(update.content ?? update.text);
        if (!text) return;
        lastTurnText += text;
        const msgId = typeof update.messageId === 'string' && update.messageId
          ? `acp:msg:${turn.id}:${update.messageId}`
          : null;
        if (!assistantItemId) {
          assistantItemId = msgId ?? `acp:msg:${turn.id}:${randomUUID()}`;
          emitItem({ kind: 'assistant', id: assistantItemId, turnId: turn.id, text });
        } else {
          emitDelta(assistantItemId, text);
        }
        return;
      }

      case 'agent_thought_chunk': {
        const text = extractTextFromContent(update.content ?? update.text);
        if (!text) return;
        if (!reasoningItemId) {
          reasoningItemId = `acp:thought:${turn.id}:${randomUUID()}`;
          emitItem({ kind: 'reasoning', id: reasoningItemId, turnId: turn.id, text });
        } else {
          emitDelta(reasoningItemId, text);
        }
        return;
      }

      case 'tool_call':
      case 'tool_call_update': {
        const callId = typeof update.toolCallId === 'string' ? update.toolCallId : '';
        if (!callId) return;
        const itemId = `acp:tool:${turn.id}:${callId}`;
        const existing = openTools.get(itemId);
        if (typeof update.kind === 'string' && update.kind) toolKinds.set(callId, update.kind);
        const rawInput = update.rawInput;
        const hasNonEmptyInput = rawInput !== undefined && rawInput !== null
          && !(typeof rawInput === 'object' && !Array.isArray(rawInput) && Object.keys(rawInput as object).length === 0);
        // TR-ACP-17: keep previous input if update sends empty `{}`
        const input = hasNonEmptyInput ? rawInput : (existing?.input ?? {});
        const title = typeof update.title === 'string' && update.title.trim()
          ? update.title.trim()
          : (existing?.name ?? (typeof update.kind === 'string' ? update.kind : 'Tool'));
        let status = update.status !== undefined ? normalizeToolStatus(update.status) : (existing?.status ?? 'running');
        // TR-AG-14: run_command can report completed with non-zero exit_code.
        const rawOut = unknownRecord(update.rawOutput);
        if (status === 'completed' && typeof rawOut?.exit_code === 'number' && rawOut.exit_code !== 0) {
          status = 'failed';
        }
        const chunkText = extractTextFromContent(update.content ?? update.rawOutput);
        let output = existing?.output;
        if (chunkText) {
          output = chunkText.slice(0, MAX_TOOL_OUTPUT_CHARS);
        }
        const item: Extract<Item, { kind: 'tool' }> = {
          kind: 'tool',
          id: itemId,
          turnId: turn.id,
          name: title,
          input,
          status,
          ...(output !== undefined ? { output } : {}),
        };
        if (status === 'running') openTools.set(itemId, item);
        else openTools.delete(itemId);
        emitItem(item);
        return;
      }

      case 'state_update': {
        // TR-ACP-13: v2 may report error via idle state_update.
        if (update.state === 'idle' && update.error) {
          const errMsg = typeof update.error === 'string' ? update.error : JSON.stringify(update.error);
          finishTurn('failed', errMsg, classifyQuota(errMsg) ? 'usage_limit' : undefined);
        }
        return;
      }
    }
  };

  const handlePermissionRequest = async (rpcId: string | number, params: unknown): Promise<unknown> => {
    if (!turn || stopAsked || closed) return { outcome: { outcome: 'cancelled' } };
    const rec = unknownRecord(params) ?? {};
    const toolCall = unknownRecord(rec.toolCall) ?? {};
    const rawOptions = Array.isArray(rec.options) ? rec.options : [];
    const options = rawOptions
      .map(o => unknownRecord(o))
      .filter((o): o is Record<string, unknown> => !!o && typeof o.optionId === 'string')
      .map(o => ({
        optionId: o.optionId as string,
        kind: typeof o.kind === 'string' ? o.kind : undefined,
        name: typeof o.name === 'string' ? o.name : undefined,
      }));

    const callId = typeof toolCall.toolCallId === 'string' ? toolCall.toolCallId : String(rpcId);
    const trackedKind = toolKinds.get(callId);
    const effectiveToolCall = {
      ...toolCall,
      kind: typeof toolCall.kind === 'string' ? toolCall.kind : trackedKind,
    };

    // TR-AG-12: Antigravity ask_question arrives as session/request_permission with interaction_* toolCallId.
    if (callId.startsWith('interaction_')) {
      const parsed = parseAntigravityQuestions(toolCall);
      if (parsed) {
        const cardId = `request:acp:${turn.id}:${rpcId}`;
        const item: Extract<Item, { kind: 'request' }> = {
          kind: 'request',
          id: cardId,
          turnId: turn.id,
          status: 'pending',
          body: { type: 'question', questions: parsed.questions },
        };
        emitItem(item);
        return new Promise(resolve => {
          pendingPerms.set(cardId, {
            item,
            policyKind: 'question',
            options,
            isQuestion: true,
            questionKeys: parsed.keys,
            resolve,
          });
        });
      }
    }

    const policyKind = typeof effectiveToolCall.kind === 'string' ? effectiveToolCall.kind : 'other';
    const disposition = sessionAllowances.has(policyKind)
      ? 'allow'
      : acpPermissionDisposition(currentMode, thread.cwd, effectiveToolCall);

    if (disposition === 'allow') {
      const optionId = pickOptionId(options, ['allow_once', 'allow_always']);
      if (optionId) return { outcome: { outcome: 'selected', optionId } };
      return { outcome: { outcome: 'cancelled' } };
    }
    if (disposition === 'deny') {
      const optionId = pickOptionId(options, ['reject_once', 'reject_always']);
      if (optionId) return { outcome: { outcome: 'selected', optionId } };
      return { outcome: { outcome: 'cancelled' } };
    }

    const cardId = `request:acp:${turn.id}:${rpcId}`;
    const toolTitle = typeof toolCall.title === 'string' && toolCall.title.trim()
      ? toolCall.title.trim()
      : policyKind;
    const item: Extract<Item, { kind: 'request' }> = {
      kind: 'request',
      id: cardId,
      turnId: turn.id,
      status: 'pending',
      body: {
        type: 'approval',
        tool: toolTitle,
        input: toolCall.rawInput ?? toolCall.locations ?? {},
        canRemember: true,
      },
    };
    emitItem(item);
    return new Promise(resolve => {
      pendingPerms.set(cardId, { item, policyKind, options, isQuestion: false, resolve });
    });
  };

  const buildMcpServers = (): unknown[] => {
    if (!config.mcp) return [];
    const caps = unknownRecord(agentCapabilities.mcpCapabilities);
    const supportsHttp = caps?.http === true || config.acceptsUnadvertisedHttpMcp === true;
    if (supportsHttp) {
      return [{
        type: 'http',
        name: 'iron',
        url: config.mcp.endpoint,
        headers: [{ name: 'Authorization', value: config.mcp.authorizationHeader }],
      }];
    }
    // TR-ACP-22: agents without HTTP MCP support receive the stdio bridge.
    return [buildStdioBridgeServerConfig(config.mcp)];
  };

  const ensureReady = async (): Promise<AcpStdioClient> => {
    if (client && acpSessionId && readyPromise) {
      await readyPromise;
      if (client) return client;
    }
    if (readyPromise) {
      await readyPromise;
      if (client) return client;
    }

    const task = (async () => {
      emitThread({ status: 'starting', phase: acpSessionId ? 'resume' : 'boot', error: undefined });
      const env: Record<string, string | undefined> = { ...config.env };
      if (config.flavor === 'antigravity') {
        // TR-AG-5: `"true"` disables self-update in place (`"1"` does not).
        env.AGY_CLI_DISABLE_AUTO_UPDATE = 'true';
      }
      const rpc = new AcpStdioClient(config.executable, config.args, thread.cwd, env);
      client = rpc;

      rpc.onNotification = (method, params) => {
        if (client !== rpc || closed) return;
        if (method === 'session/update') handleSessionUpdate(params);
      };
      rpc.onServerRequest = (id, method, params) => {
        if (client !== rpc || closed) return Promise.resolve({ outcome: { outcome: 'cancelled' } });
        if (method === 'session/request_permission') return handlePermissionRequest(id, params);
        return Promise.reject(Object.assign(new Error(`Unsupported ACP client request: ${method}`), { code: -32601 }));
      };
      rpc.onAuthUrl = (url) => {
        if (client !== rpc || closed || !turn) return;
        emitItem({
          kind: 'notice',
          id: `acp:auth:${randomUUID()}`,
          turnId: turn.id,
          level: 'info',
          text: `Sign in required: ${url}`,
        });
      };
      rpc.onFailure = (error) => {
        const wasCurrent = client === rpc;
        void retireClient(rpc);
        if (!wasCurrent || closed) return;
        if (turn) {
          finishTurn(stopAsked ? 'interrupted' : 'failed', stopAsked ? undefined : error.message);
        } else {
          emitThread({ status: 'error', phase: undefined, error: error.message });
        }
      };

      const initRes = unknownRecord(await rpc.request('initialize', {
        protocolVersion: 1,
        clientInfo: { name: 'iron', title: 'Iron', version: '0.1.0' },
        clientCapabilities: {
          // TR-AG-10: leave writeTextFile and terminal false so agents use native diff edits.
          fs: { readTextFile: false, writeTextFile: false },
          terminal: false,
        },
      }, INIT_TIMEOUT_MS)) ?? {};

      // TR-ACP-8: decode v1/v2 shapes leniently.
      const agentInfo = unknownRecord(initRes.agentInfo);
      agentVersion = parseAcpVersion(typeof agentInfo?.version === 'string' ? agentInfo.version : undefined);
      agentCapabilities = unknownRecord(initRes.agentCapabilities) ?? {};

      // TR-AG-3: eager authenticate for Antigravity (default oauth-personal).
      if (config.flavor === 'antigravity' || config.authMethodId) {
        const methodId = config.authMethodId ?? 'oauth-personal';
        await rpc.request('authenticate', { methodId }, INIT_TIMEOUT_MS);
      }

      const mcpServers = buildMcpServers();
      const meta: Record<string, unknown> = {};
      if (config.flavor === 'antigravity') {
        const agyMeta: Record<string, unknown> = {};
        const agyExt = unknownRecord(unknownRecord(agentCapabilities._meta)?.antigravity);
        const sysPrompt = unknownRecord(agyExt?.systemPrompt);
        if (config.instructions && sysPrompt?.append === true) {
          agyMeta.systemPrompt = { append: config.instructions };
        }
        if (config.mcp && versionGte(agentVersion, [1, 5, 26])) {
          agyMeta.eagerMcpServers = ['iron'];
        }
        if (Object.keys(agyMeta).length) meta.antigravity = agyMeta;
      }

      let openedSessionId: string | null = null;
      if (acpSessionId) {
        // TR-AG-23: prefer session/resume over session/load when resuming.
        const resumeMethod = config.flavor === 'antigravity' ? 'session/resume' : 'session/load';
        try {
          const resumed = unknownRecord(await rpc.request(resumeMethod, {
            sessionId: acpSessionId,
            cwd: thread.cwd,
            mcpServers,
            ...(Object.keys(meta).length ? { _meta: meta } : {}),
          }, RPC_TIMEOUT_MS));
          openedSessionId = typeof resumed?.sessionId === 'string' ? resumed.sessionId : acpSessionId;
        } catch {
          // Session not found on disk: start fresh cleanly.
          openedSessionId = null;
        }
      }

      if (!openedSessionId) {
        const created = unknownRecord(await rpc.request('session/new', {
          cwd: thread.cwd,
          mcpServers,
          ...(Object.keys(meta).length ? { _meta: meta } : {}),
        }, RPC_TIMEOUT_MS));
        openedSessionId = typeof created?.sessionId === 'string' ? created.sessionId : null;
        if (!openedSessionId) throw new Error('ACP agent did not return a sessionId from session/new.');
      }
      acpSessionId = openedSessionId;
      emitThread({ sessionId: openedSessionId });

      // Apply requested model via session/set_config_option or unstable session/set_model.
      if (thread.model?.trim()) {
        await rpc.request('session/set_config_option', {
          sessionId: openedSessionId,
          configId: 'model',
          value: thread.model.trim(),
        }, 15_000).catch(async () => {
          await rpc.request('session/set_model', {
            sessionId: openedSessionId,
            modelId: thread.model!.trim(),
          }, 15_000).catch(() => {});
        });
      }
    })();

    readyPromise = task;
    try {
      await task;
    } catch (err) {
      readyPromise = null;
      await retireClient(client);
      throw err;
    }
    if (!client) throw new Error('ACP session closed during startup.');
    return client;
  };

  return {
    send(nextTurn: Turn, text: string) {
      if (turn) throw new Error('A turn is already running on this thread.');
      if (closed) throw new Error('Session is closed.');
      turn = nextTurn;
      stopAsked = false;
      promptOnWire = false;
      cancelPending = false;
      assistantItemId = null;
      reasoningItemId = null;
      lastTurnText = '';
      // The turn is in the chat from its start: its messages and requests are shown under it.
      emitTurn(nextTurn);

      void (async () => {
        try {
          const rpc = await ensureReady();
          if (closed || !turn || turn.id !== nextTurn.id) return;
          if (stopAsked) {
            finishTurn('interrupted');
            return;
          }
          emitThread({ status: 'running', phase: undefined, error: undefined });

          // If instructions were not injected via _meta.antigravity.systemPrompt, prefix on first turn.
          const agyExt = unknownRecord(unknownRecord(agentCapabilities._meta)?.antigravity);
          const hasSysAppend = config.flavor === 'antigravity' && unknownRecord(agyExt?.systemPrompt)?.append === true;
          const shouldPrefix = !hasSysAppend && !!config.instructions && !instructionsSent;
          const promptText = shouldPrefix ? `${config.instructions}\n\n${text}` : text;
          if (shouldPrefix) instructionsSent = true;

          promptOnWire = true;
          const promptPromise = rpc.request('session/prompt', {
            sessionId: acpSessionId,
            prompt: [{ type: 'text', text: promptText }],
          }, 15 * 60_000);

          // TR-ACP-9: flush any Stop requested before session/prompt went on the wire.
          if (cancelPending && acpSessionId) {
            cancelPending = false;
            rpc.notify('session/cancel', { sessionId: acpSessionId });
          }

          const rawResult = unknownRecord(await promptPromise) ?? {};
          if (!turn || turn.id !== nextTurn.id) return;
          const stopReason = typeof rawResult.stopReason === 'string' ? rawResult.stopReason : 'end_turn';
          if (stopReason === 'cancelled' || stopAsked) {
            finishTurn('interrupted');
          } else if (stopReason === 'refusal') {
            const msg = lastTurnText.trim() || 'The agent refused the request.';
            finishTurn('failed', msg, classifyQuota(msg) ? 'usage_limit' : undefined);
          } else if (stopReason === 'max_tokens') {
            finishTurn('failed', 'Response reached the maximum token limit.');
          } else {
            finishTurn('completed');
          }
        } catch (err: any) {
          if (!turn || turn.id !== nextTurn.id) return;
          // TR-ACP-14: -32800 means prompt cancelled before insertion.
          if (stopAsked || err?.code === -32800) {
            finishTurn('interrupted');
            return;
          }
          const msg = err instanceof Error ? err.message : String(err);
          finishTurn('failed', msg, classifyQuota(msg) ? 'usage_limit' : undefined);
        }
      })();
    },

    interrupt() {
      if (!turn) return;
      stopAsked = true;
      cancelPendingPerms();
      if (client && acpSessionId && promptOnWire) {
        client.notify('session/cancel', { sessionId: acpSessionId });
      } else {
        cancelPending = true;
      }
      if (!forceStopTimer) {
        forceStopTimer = setTimeout(() => {
          forceStopTimer = null;
          if (!turn) return;
          void retireClient(client);
          finishTurn('interrupted');
        }, 10_000);
      }
    },

    respond(requestId: string, response: RequestResponse): boolean {
      const entry = pendingPerms.get(requestId);
      if (!entry) return false;
      pendingPerms.delete(requestId);
      entry.item.status = 'resolved';

      if (entry.isQuestion) {
        if ('answers' in response) {
          entry.item.answer = Object.values(response.answers).join('; ');
          emitItem(entry.item);
          // Reply with the selected optionId if one matches, else first allow_once with answers metadata.
          const firstAnswer = Object.values(response.answers)[0] ?? '';
          const matchedOption = entry.options.find(o => o.name === firstAnswer || o.optionId === firstAnswer);
          const optionId = matchedOption?.optionId ?? pickOptionId(entry.options, ['allow_once', 'allow_always']);
          entry.resolve(optionId
            ? { outcome: { outcome: 'selected', optionId }, answers: response.answers }
            : { outcome: { outcome: 'cancelled' } });
        } else {
          entry.item.answer = 'Skipped';
          emitItem(entry.item);
          entry.resolve({ outcome: { outcome: 'cancelled' } });
        }
        return true;
      }

      if ('answers' in response) {
        entry.item.status = 'cancelled';
        emitItem(entry.item);
        entry.resolve({ outcome: { outcome: 'cancelled' } });
        return true;
      }

      if (response.decision === 'deny') {
        entry.item.answer = 'Declined';
        emitItem(entry.item);
        const optionId = pickOptionId(entry.options, ['reject_once', 'reject_always']);
        entry.resolve(optionId
          ? { outcome: { outcome: 'selected', optionId } }
          : { outcome: { outcome: 'cancelled' } });
        return true;
      }

      if (response.decision === 'allow-session') {
        sessionAllowances.add(entry.policyKind);
        entry.item.answer = 'Allowed for this chat';
        emitItem(entry.item);
        // TR-ACP-18: fall back to allow_once if allow_always isn't offered.
        const optionId = pickOptionId(entry.options, ['allow_always', 'allow_once']);
        entry.resolve(optionId
          ? { outcome: { outcome: 'selected', optionId } }
          : { outcome: { outcome: 'cancelled' } });
        return true;
      }

      entry.item.answer = 'Allowed';
      emitItem(entry.item);
      const optionId = pickOptionId(entry.options, ['allow_once', 'allow_always']);
      entry.resolve(optionId
        ? { outcome: { outcome: 'selected', optionId } }
        : { outcome: { outcome: 'cancelled' } });
      return true;
    },

    setMode(mode: PermissionMode) {
      currentMode = mode;
      sessionAllowances.clear();
    },

    close(): Promise<void> {
      closed = true;
      if (forceStopTimer) { clearTimeout(forceStopTimer); forceStopTimer = null; }
      cancelPendingPerms();
      if (turn) finishTurn('interrupted');
      return retireClient(client);
    },
  };
}
