/**
 * Codex CLI through `codex app-server` (JSON-RPC 2.0 over stdio,
 * plans/specs/native-agents.md §2, NA-3).
 *
 * Traps handled from plans/notes/t3-provider-traps.md:
 * - TR-CX-1..10: chunked line framing with 128 MiB cap, stray non-JSON line
 *   tolerance (up to 100), stderr tail, exit-code race, write-error rejection,
 *   RPC timeouts + process retirement, POSIX process-group SIGTERM → 2s SIGKILL.
 * - TR-CX-11..13: `initialize` with `experimentalApi: true` and
 *   `optOutNotificationMethods: ['turn/diff/updated']`; open-enum tolerance.
 * - TR-CX-15..20: forked server-request handlers that always reply,
 *   `serverRequest/resolved` cleanup by native JSON-RPC id without stale reply,
 *   granular full-access policy so MCP elicitations reach Iron, per-thread
 *   session allowances, method-appropriate cancel shapes on drop.
 * - TR-CX-22..29: register turn before `turn/start`, correlate notifications
 *   with provider thread/turn id, lone-surrogate stripping, `willRetry`
 *   tolerance, settle all open tools/requests on turn end.
 * - TR-CX-33..36: `thread_unload_delay_secs=0`, `excludeTurns: true`,
 *   per-thread `mcp_servers.iron` overrides with 65 min timeout and 10 s
 *   startup grace, `additionalContext` instructions.
 */
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';
import { homedir } from 'node:os';
import { join } from 'node:path';
import type { Item, PermissionMode, Question, ThreadInfo, Turn } from '../src-ui/agent/protocol';
import type { ProviderSession, Sink } from './claude';

export interface CodexOptions {
  executable: string;
  env: Record<string, string | undefined>;
  instructions?: string;
  mcp?: { endpoint: string; authorizationHeader: string };
}

const OUTPUT_LIMIT = 8000;
const MAX_LINE_BYTES = 128 * 1024 * 1024;
const MAX_BAD_LINES = 100;
const INIT_TIMEOUT_MS = 30_000;
const RPC_TIMEOUT_MS = 120_000;
const MCP_TOOL_TIMEOUT_SEC = 65 * 60;
const RESOLVED_EXTERNALLY = Symbol('codex-resolved-externally');

/** Strip lone UTF-16 surrogates so Codex never hangs on `turn/start` (TR-CX-28). */
export function sanitizeCodexText(text: string): string {
  return text.replace(/[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g, '\uFFFD');
}

/** Map Iron permission modes to Codex approval + sandbox policies (TR-CX-18). */
export function codexTurnPolicy(mode: PermissionMode): { approvalPolicy: unknown; sandboxPolicy: unknown } {
  switch (mode) {
    case 'supervised':
      return { approvalPolicy: 'untrusted', sandboxPolicy: { type: 'readOnly' } };
    case 'auto-edit':
      return { approvalPolicy: 'on-request', sandboxPolicy: { type: 'workspaceWrite' } };
    case 'full-access':
      return {
        approvalPolicy: {
          granular: {
            mcp_elicitations: true,
            request_permissions: false,
            rules: false,
            sandbox_approval: false,
            skill_approval: false,
          },
        },
        sandboxPolicy: { type: 'dangerFullAccess' },
      };
  }
}

/** Pick the most informative line from Codex stderr, skipping Rust backtrace boilerplate (TR-CX-10). */
function pickStderrError(stderr: string): string {
  const lines = stderr.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
  for (let i = lines.length - 1; i >= 0; i--) {
    const line = lines[i]!;
    if (/^note: run with `RUST_BACKTRACE/i.test(line)) continue;
    if (/^stack backtrace:/i.test(line)) continue;
    return line;
  }
  return '';
}

function expandHome(value: string | undefined): string | undefined {
  if (!value) return value;
  if (value === '~') return homedir();
  if (value.startsWith('~/')) return join(homedir(), value.slice(2));
  return value;
}

function killProcessGroup(child: ChildProcessWithoutNullStreams, signal: NodeJS.Signals) {
  if (process.platform !== 'win32' && child.pid) {
    try { process.kill(-child.pid, signal); return; } catch { /* fall back to direct child */ }
  }
  try { child.kill(signal); } catch { /* ignore */ }
}

interface PendingRpc {
  resolve(value: any): void;
  reject(error: Error): void;
  timer: ReturnType<typeof setTimeout>;
}

/** Line-framed JSON-RPC 2.0 client over `codex app-server` stdio. */
export class CodexAppServerClient {
  private readonly child: ChildProcessWithoutNullStreams;
  private nextId = 0;
  private readonly pending = new Map<number, PendingRpc>();
  private stderrTail = '';
  private failure: Error | null = null;
  private closed = false;
  private exited = false;
  private exitSummary: string | null = null;
  private exitWaiters: (() => void)[] = [];
  onNotification: (method: string, params: any) => void = () => {};
  onServerRequest: (rpcId: string | number, method: string, params: any) => Promise<unknown> = async (_rpcId, method) => {
    throw Object.assign(new Error(`Unsupported server request: ${method}`), { code: -32601 });
  };
  onFailure: (error: Error) => void = () => {};

  constructor(executable: string, args: string[], cwd: string, env: Record<string, string | undefined>) {
    const cleanEnv: NodeJS.ProcessEnv = { ...env };
    if (cleanEnv.CODEX_HOME) cleanEnv.CODEX_HOME = expandHome(cleanEnv.CODEX_HOME);
    this.child = spawn(executable, args, {
      cwd,
      env: cleanEnv,
      stdio: ['pipe', 'pipe', 'pipe'],
      detached: process.platform !== 'win32',
    });

    this.child.stderr.on('data', (chunk: Buffer) => {
      this.stderrTail = (this.stderrTail + chunk.toString('utf8')).slice(-4096);
    });
    this.child.stdin.on('error', (error: NodeJS.ErrnoException) => {
      void this.handleFailure(error.code === 'EPIPE' ? 'Codex closed its input stream.' : error.message);
    });
    this.child.on('error', (error) => {
      void this.handleFailure(`Could not start Codex: ${error.message}`);
    });
    this.child.on('exit', (code, signal) => {
      this.exited = true;
      const detail = pickStderrError(this.stderrTail);
      this.exitSummary = `Codex exited (${signal ?? code ?? 'unknown'})${detail ? `: ${detail}` : ''}`;
      for (const wake of this.exitWaiters.splice(0)) wake();
      void this.handleFailure(this.exitSummary);
    });

    // Chunked UTF-8 line framer: avoids O(n^2) concatenation and caps single line at 128 MiB (TR-CX-2, TR-CX-3).
    const decoder = new TextDecoder('utf-8');
    let chunks: string[] = [];
    let lineBytes = 0;
    let consecutiveBadLines = 0;
    const processLine = (line: string) => {
      const trimmed = line.trim();
      if (!trimmed) return;
      let msg: any;
      try {
        msg = JSON.parse(trimmed);
      } catch {
        if (++consecutiveBadLines >= MAX_BAD_LINES) {
          void this.handleFailure('Codex emitted too many non-JSON lines on stdout.');
        }
        return;
      }
      consecutiveBadLines = 0;
      if (typeof msg.method === 'string' && msg.id !== undefined) {
        // Invoke handler synchronously up to its first await so pending requests register
        // before a subsequent notification (e.g. serverRequest/resolved) in the same stdout chunk.
        let reqPromise: Promise<unknown>;
        try {
          reqPromise = Promise.resolve(this.onServerRequest(msg.id, msg.method, msg.params ?? {}));
        } catch (error) {
          reqPromise = Promise.reject(error);
        }
        void reqPromise.then(
          (result) => {
            if (result !== RESOLVED_EXTERNALLY) this.write({ id: msg.id, result });
          },
          (error) => this.write({
            id: msg.id,
            error: {
              code: typeof (error as any)?.code === 'number' ? (error as any).code : -32603,
              message: error instanceof Error ? error.message : String(error),
            },
          }),
        );
        return;
      }
      if (msg.id !== undefined) {
        const entry = this.pending.get(Number(msg.id));
        if (!entry) return;
        this.pending.delete(Number(msg.id));
        clearTimeout(entry.timer);
        if (msg.error) {
          const err = Object.assign(new Error(msg.error.message || 'Codex RPC error'), {
            code: msg.error.code,
            data: msg.error.data,
          });
          entry.reject(err);
        } else {
          entry.resolve(msg.result);
        }
        return;
      }
      if (typeof msg.method === 'string') {
        try { this.onNotification(msg.method, msg.params ?? {}); } catch { /* isolate notification errors */ }
      }
    };

    this.child.stdout.on('data', (raw: Buffer) => {
      const text = decoder.decode(raw, { stream: true });
      let start = 0;
      while (true) {
        const nl = text.indexOf('\n', start);
        if (nl < 0) {
          const tail = text.slice(start);
          if (tail) {
            lineBytes += Buffer.byteLength(tail, 'utf8');
            if (lineBytes > MAX_LINE_BYTES) {
              void this.handleFailure('Codex emitted an oversized JSON line.');
              return;
            }
            chunks.push(tail);
          }
          break;
        }
        const piece = text.slice(start, nl);
        lineBytes += Buffer.byteLength(piece, 'utf8');
        if (lineBytes > MAX_LINE_BYTES) {
          void this.handleFailure('Codex emitted an oversized JSON line.');
          return;
        }
        chunks.push(piece);
        const full = chunks.length === 1 ? chunks[0]! : chunks.join('');
        chunks = [];
        lineBytes = 0;
        processLine(full);
        start = nl + 1;
      }
    });
    this.child.stdout.on('end', () => {
      const rest = decoder.decode();
      if (rest || chunks.length) {
        chunks.push(rest);
        processLine(chunks.join(''));
        chunks = [];
      }
      if (!this.closed) void this.handleFailure('Codex stdout closed unexpectedly.');
    });
  }

  private async handleFailure(fallback: string) {
    if (this.closed || this.failure) return;
    // Give exit event a brief window so crashes carry exit status & stderr (TR-CX-4).
    if (!this.exited && !this.closed) {
      await new Promise<void>(resolve => {
        const timer = setTimeout(resolve, 150);
        this.exitWaiters.push(() => { clearTimeout(timer); resolve(); });
      });
    }
    if (this.closed || this.failure) return;
    const error = new Error(this.exitSummary || fallback);
    this.failure = error;
    for (const entry of this.pending.values()) {
      clearTimeout(entry.timer);
      entry.reject(error);
    }
    this.pending.clear();
    this.onFailure(error);
  }

  private write(message: object) {
    if (this.closed || this.failure || this.child.stdin.destroyed) return;
    try {
      this.child.stdin.write(`${JSON.stringify(message)}\n`);
    } catch (error) {
      void this.handleFailure(error instanceof Error ? error.message : String(error));
    }
  }

  notify(method: string, params?: object) {
    this.write(params !== undefined ? { method, params } : { method });
  }

  request(method: string, params: object = {}, timeoutMs = RPC_TIMEOUT_MS): Promise<any> {
    if (this.closed) return Promise.reject(new Error('Codex session closed.'));
    if (this.failure) return Promise.reject(this.failure);
    const id = ++this.nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(Object.assign(new Error(`Codex request ${method} timed out after ${Math.round(timeoutMs / 1000)}s.`), { timedOut: true }));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      this.write({ id, method, params });
    });
  }

  close(): Promise<void> {
    if (this.closed) return Promise.resolve();
    this.closed = true;
    for (const entry of this.pending.values()) {
      clearTimeout(entry.timer);
      entry.reject(new Error('Codex session closed.'));
    }
    this.pending.clear();
    try { this.child.stdin.end(); } catch { /* ignore */ }
    if (this.exited || this.child.exitCode !== null || this.child.signalCode !== null) {
      return Promise.resolve();
    }
    return new Promise<void>(resolve => {
      const done = () => { clearTimeout(force); clearTimeout(cap); resolve(); };
      this.child.once('exit', done);
      killProcessGroup(this.child, 'SIGTERM');
      const force = setTimeout(() => {
        if (!this.exited && this.child.exitCode === null) {
          killProcessGroup(this.child, 'SIGKILL');
        }
      }, 2000);
      const cap = setTimeout(done, 2500);
    });
  }
}

interface PendingBase {
  rpcId: string | number;
  providerTurnId?: string;
  externalIds: string[];
  item: Extract<Item, { kind: 'request' }>;
  resolve(value: unknown): void;
}

interface PendingApproval extends PendingBase {
  kind: 'command' | 'file-change' | 'elicitation';
}

interface PendingQuestion extends PendingBase {
  kind: 'question';
  questionIds: Map<string, string>; // question text -> Codex question id
}

type PendingRequest = PendingApproval | PendingQuestion;

function truncate(text: string): string {
  return text.length > OUTPUT_LIMIT ? `${text.slice(0, OUTPUT_LIMIT)}\n… (${text.length - OUTPUT_LIMIT} more characters)` : text;
}

function summarizeMcpResult(item: any): string {
  if (item?.error) {
    const msg = typeof item.error === 'string' ? item.error : item.error?.message ?? JSON.stringify(item.error);
    return truncate(msg);
  }
  const content = item?.result?.content;
  if (Array.isArray(content)) {
    const parts = content.map((part: any) => (part?.type === 'text' ? String(part.text ?? '') : part?.type === 'image' ? '[image]' : ''));
    return truncate(parts.filter(Boolean).join('\n'));
  }
  if (typeof item?.result === 'string') return truncate(item.result);
  if (item?.result !== undefined) return truncate(JSON.stringify(item.result));
  return '';
}

function describeCodexErrorInfo(info: unknown): string | undefined {
  if (typeof info === 'string' && info) return info;
  if (info && typeof info === 'object') {
    const obj = info as Record<string, unknown>;
    if (typeof obj.type === 'string') return obj.type;
    if (typeof obj.code === 'string') return obj.code;
    try { return JSON.stringify(info); } catch { return undefined; }
  }
  return undefined;
}

function cancelShapeForMethod(method: string): unknown {
  if (method === 'item/tool/requestUserInput') return { answers: {} };
  if (method === 'mcpServer/elicitation/request') return { action: 'cancel' };
  return { decision: 'cancel' };
}

export function codexSession(thread: ThreadInfo, sink: Sink, options: CodexOptions): ProviderSession {
  let mode = thread.mode;
  let sessionId = thread.sessionId;
  let closed = false;
  let client: CodexAppServerClient | null = null;
  let readyPromise: Promise<CodexAppServerClient> | null = null;
  let turn: Turn | null = null;
  let codexTurnId: string | null = null;
  let stopAsked = false;
  let stopFallback: ReturnType<typeof setTimeout> | null = null;
  const retiredTurnIds = new Set<string>();
  let unboundEvents: { method: string; params: any }[] = [];
  let unboundRequests: { rpcId: string | number; method: string; params: any; providerTurnId: string; resolve(value: unknown): void; reject(err: unknown): void }[] = [];
  const items = new Map<string, Item>();
  const rawOutputs = new Map<string, string>();
  const pending = new Map<string, PendingRequest>();
  const sessionAllowances = new Set<'command' | 'file-change'>();

  const emit = (item: Item) => {
    if (closed) return;
    items.set(item.id, item);
    // Clone so host snapshot mutations (deltas) never mutate the driver's copy (preventing double-append).
    sink.item({ ...item });
  };
  const emitThread = (patch: Partial<ThreadInfo>) => {
    if (!closed) sink.thread(patch);
  };

  function settleRequest(id: string, status: 'resolved' | 'cancelled', reply: unknown, answer?: string): boolean {
    const entry = pending.get(id);
    if (!entry) return false;
    pending.delete(id);
    emit({ ...entry.item, status, answer });
    entry.resolve(reply);
    return true;
  }

  function cancelReply(entry: PendingRequest): unknown {
    if (entry.kind === 'question') return { answers: {} };
    if (entry.kind === 'elicitation') return { action: 'cancel' };
    return { decision: 'cancel' };
  }

  function retireClient(target: CodexAppServerClient | null): Promise<void> {
    if (!target) return Promise.resolve();
    if (client === target) {
      client = null;
      readyPromise = null;
    }
    // Detach callbacks so a dying or failed process can never deliver late events to a newer turn.
    target.onNotification = () => {};
    target.onServerRequest = async (_rpcId, method) => cancelShapeForMethod(method);
    target.onFailure = () => {};
    return target.close();
  }

  function finishTurn(status: Turn['status'], error?: string) {
    if (!turn) return;
    const ended = turn;
    turn = null;
    if (codexTurnId) retiredTurnIds.add(codexTurnId);
    codexTurnId = null;
    unboundEvents = [];
    for (const req of unboundRequests.splice(0)) req.resolve(cancelShapeForMethod(req.method));
    if (stopFallback) { clearTimeout(stopFallback); stopFallback = null; }
    for (const [id, entry] of [...pending]) settleRequest(id, 'cancelled', cancelReply(entry));
    for (const item of items.values()) {
      if (item.kind === 'tool' && item.turnId === ended.id && item.status === 'running') {
        emit({ ...item, status: 'failed', output: item.output ?? (status === 'interrupted' ? 'Stopped.' : 'Did not finish.') });
      }
    }
    rawOutputs.clear();
    const reason = error && /usage limit|rate limit|quota|usageLimitExceeded/i.test(error) ? 'usage_limit' : undefined;
    if (!closed) {
      sink.turn({ ...ended, status, endedAt: Date.now(), error, reason });
      emitThread({ status: 'idle', phase: undefined });
    }
  }

  function extractIds(params: any): { threadId?: string; turnId?: string } {
    const threadId = typeof params?.threadId === 'string'
      ? params.threadId
      : typeof params?.turn?.threadId === 'string' ? params.turn.threadId : undefined;
    const turnId = typeof params?.turnId === 'string'
      ? params.turnId
      : typeof params?.turn?.id === 'string' ? params.turn.id : undefined;
    return { threadId, turnId };
  }

  function bindCodexTurn(id: string) {
    if (!turn || codexTurnId === id || retiredTurnIds.has(id)) return;
    codexTurnId = id;
    // Cancel any pre-bind pending server request that belonged to a different provider turn.
    for (const [reqId, entry] of [...pending]) {
      if (entry.providerTurnId && entry.providerTurnId !== id) {
        settleRequest(reqId, 'cancelled', cancelReply(entry));
      }
    }
    const buffered = unboundEvents;
    unboundEvents = [];
    for (const ev of buffered) {
      if (!turn) break;
      handleNotification(ev.method, ev.params);
    }
    const bufferedReqs = unboundRequests;
    unboundRequests = [];
    for (const req of bufferedReqs) {
      if (req.providerTurnId !== id || !turn || closed || stopAsked) {
        req.resolve(cancelShapeForMethod(req.method));
      } else {
        void handleServerRequest(req.rpcId, req.method, req.params).then(req.resolve, req.reject);
      }
    }
  }

  /** Returns 'match', 'buffer' (wait until codexTurnId is bound), or 'drop'. */
  function classifyNotification(params: any): 'match' | 'buffer' | 'drop' {
    const { threadId: notifThread, turnId: notifTurn } = extractIds(params);
    if (sessionId && notifThread && notifThread !== sessionId) return 'drop';
    if (notifTurn && retiredTurnIds.has(notifTurn)) return 'drop';
    if (codexTurnId) {
      if (notifTurn && notifTurn !== codexTurnId) return 'drop';
      return 'match';
    }
    if (!turn) return 'drop';
    // Before turn/start returns (or turn/started binds codexTurnId), buffer turn-tagged
    // notifications so a replayed old turnId can never complete the newly started turn.
    if (notifTurn) return 'buffer';
    return 'match';
  }

  function handleNotification(method: string, params: any) {
    if (closed) return;
    if (method === 'serverRequest/resolved') {
      const notifThread = typeof params?.threadId === 'string' ? params.threadId : undefined;
      if (sessionId && notifThread && notifThread !== sessionId) return;
      const reqId = params?.requestId !== undefined ? String(params.requestId) : undefined;
      const itemId = params?.itemId !== undefined ? String(params.itemId) : undefined;
      for (const [id, entry] of [...pending]) {
        const rpcMatch = reqId !== undefined && String(entry.rpcId) === reqId;
        const extMatch = (reqId !== undefined && entry.externalIds.includes(reqId))
          || (itemId !== undefined && entry.externalIds.includes(itemId));
        if (rpcMatch || extMatch) {
          settleRequest(id, 'cancelled', RESOLVED_EXTERNALLY);
        }
      }
      if (reqId !== undefined && unboundRequests.length) {
        unboundRequests = unboundRequests.filter(req => {
          if (String(req.rpcId) === reqId) {
            req.resolve(RESOLVED_EXTERNALLY);
            return false;
          }
          return true;
        });
      }
      return;
    }

    if (method === 'turn/started') {
      if (!turn) return;
      const { threadId: notifThread, turnId: startedId } = extractIds(params);
      if (sessionId && notifThread && notifThread !== sessionId) return;
      if (startedId && retiredTurnIds.has(startedId)) return;
      if (codexTurnId && startedId && startedId !== codexTurnId) return;
      if (startedId) bindCodexTurn(startedId);
      if (!turn) return;
      emitThread({ status: 'running', phase: undefined, error: undefined });
      if (stopAsked && codexTurnId && sessionId) {
        void client?.request('turn/interrupt', { threadId: sessionId, turnId: codexTurnId }, 10_000).catch(() => {});
      }
      return;
    }

    const disposition = classifyNotification(params);
    if (disposition === 'drop') return;
    if (disposition === 'buffer') {
      if (unboundEvents.length < 500) unboundEvents.push({ method, params });
      return;
    }

    switch (method) {
      case 'item/started':
      case 'item/completed': {
        if (!turn || !params?.item || typeof params.item !== 'object') return;
        const raw = params.item;
        const id = String(raw.id ?? crypto.randomUUID());
        const done = method === 'item/completed';
        const status: 'running' | 'completed' | 'failed' = !done
          ? 'running'
          : raw.status === 'failed' || raw.status === 'declined' || raw.error
            ? 'failed'
            : 'completed';
        switch (raw.type) {
          case 'agentMessage': {
            const text = typeof raw.text === 'string' ? raw.text : '';
            const existing = items.get(id);
            emit({ kind: 'assistant', id, turnId: turn.id, text: text || (existing?.kind === 'assistant' ? existing.text : '') });
            return;
          }
          case 'reasoning': {
            const summary = Array.isArray(raw.summary) ? raw.summary.join('\n') : '';
            const content = Array.isArray(raw.content) ? raw.content.join('\n') : '';
            const existing = items.get(id);
            const text = summary || content || (existing?.kind === 'reasoning' ? existing.text : '');
            if (text) emit({ kind: 'reasoning', id, turnId: turn.id, text });
            return;
          }
          case 'commandExecution': {
            const existing = items.get(id);
            const rawAgg = typeof raw.aggregatedOutput === 'string' && raw.aggregatedOutput ? raw.aggregatedOutput : undefined;
            if (rawAgg !== undefined) rawOutputs.set(id, rawAgg);
            const out = rawAgg !== undefined
              ? truncate(rawAgg)
              : existing?.kind === 'tool' ? existing.output : undefined;
            emit({
              kind: 'tool', id, turnId: turn.id, name: 'Bash',
              input: { command: raw.command, cwd: raw.cwd },
              status, output: out,
            });
            return;
          }
          case 'fileChange': {
            const paths = Array.isArray(raw.changes) ? raw.changes.map((c: any) => c?.path).filter(Boolean) : [];
            emit({
              kind: 'tool', id, turnId: turn.id, name: 'Edit',
              input: { path: paths.join(', '), changes: raw.changes },
              status, output: done ? (raw.status ?? 'done') : undefined,
            });
            return;
          }
          case 'mcpToolCall': {
            const name = raw.server ? `mcp__${raw.server}__${raw.tool}` : String(raw.tool ?? 'mcp_tool');
            emit({
              kind: 'tool', id, turnId: turn.id, name,
              input: raw.arguments ?? {},
              status, output: done ? summarizeMcpResult(raw) : undefined,
            });
            return;
          }
          case 'webSearch':
            emit({ kind: 'tool', id, turnId: turn.id, name: 'WebSearch', input: { query: raw.query ?? raw.action?.query }, status });
            return;
          default:
            return;
        }
      }
      case 'item/agentMessage/delta': {
        if (!turn || typeof params?.delta !== 'string' || !params.delta) return;
        const id = String(params.itemId ?? 'codex-msg');
        let item = items.get(id);
        if (!item) {
          item = { kind: 'assistant', id, turnId: turn.id, text: '' };
          emit(item);
        }
        if (item.kind === 'assistant') {
          item.text += params.delta;
          sink.delta(id, params.delta);
        }
        return;
      }
      case 'item/reasoning/summaryTextDelta':
      case 'item/reasoning/textDelta': {
        if (!turn || typeof params?.delta !== 'string' || !params.delta) return;
        const id = String(params.itemId ?? 'codex-reasoning');
        let item = items.get(id);
        if (!item) {
          item = { kind: 'reasoning', id, turnId: turn.id, text: '' };
          emit(item);
        }
        if (item.kind === 'reasoning') {
          item.text += params.delta;
          sink.delta(id, params.delta);
        }
        return;
      }
      case 'item/commandExecution/outputDelta': {
        if (!turn || typeof params?.delta !== 'string' || !params.delta) return;
        const id = String(params.itemId ?? '');
        const item = items.get(id);
        if (item?.kind === 'tool') {
          const nextRaw = (rawOutputs.get(id) ?? '') + params.delta;
          rawOutputs.set(id, nextRaw);
          emit({ ...item, output: truncate(nextRaw) });
        }
        return;
      }
      case 'error': {
        if (!turn) return;
        const msg = params?.error?.message || params?.message || 'Codex error';
        if (params?.willRetry) {
          emit({ kind: 'notice', id: `retry:${crypto.randomUUID()}`, turnId: turn.id, level: 'info', text: `Retrying: ${msg}` });
          return;
        }
        emit({ kind: 'notice', id: `err:${crypto.randomUUID()}`, turnId: turn.id, level: 'error', text: String(msg) });
        return;
      }
      case 'turn/completed': {
        if (!turn) return;
        const rawStatus = params?.turn?.status;
        const err = params?.turn?.error;
        const errText = err ? [err.message, err.additionalDetails, describeCodexErrorInfo(err.codexErrorInfo)].filter(Boolean).join(' — ') : undefined;
        if (stopAsked || rawStatus === 'interrupted') finishTurn('interrupted');
        else if (rawStatus === 'failed' || errText) finishTurn('failed', errText || 'Codex turn failed.');
        else finishTurn('completed');
        return;
      }
      default:
        return;
    }
  }

  async function handleServerRequest(rpcId: string | number, method: string, params: any): Promise<unknown> {
    if (closed || !turn || stopAsked) return cancelShapeForMethod(method);
    const { threadId: notifThread, turnId: notifTurn } = extractIds(params);
    if (sessionId && notifThread && notifThread !== sessionId) return cancelShapeForMethod(method);
    if (notifTurn && (retiredTurnIds.has(notifTurn) || (codexTurnId && notifTurn !== codexTurnId))) {
      return cancelShapeForMethod(method);
    }
    // Before codexTurnId is bound, hold turn-tagged requests so stale-turn approvals can never
    // auto-accept (in full-access) or be answered early (in supervised) before turn binding.
    if (!codexTurnId && notifTurn) {
      return new Promise((resolve, reject) => {
        unboundRequests.push({ rpcId, method, params, providerTurnId: notifTurn, resolve, reject });
      });
    }
    switch (method) {
      case 'item/commandExecution/requestApproval': {
        // Under granular full-access, auto-accept non-network command approvals (TR-CX-18).
        const hasNetworkAsk = params?.networkApprovalContext != null || (Array.isArray(params?.proposedNetworkPolicyAmendments) && params.proposedNetworkPolicyAmendments.length > 0);
        if (mode === 'full-access' && !hasNetworkAsk) return { decision: 'accept' };
        if (sessionAllowances.has('command')) return { decision: 'acceptForSession' };
        const externalIds = [params?.approvalId, params?.itemId].filter((v): v is string => typeof v === 'string' && v.length > 0);
        const id = `request:codex:${turn.id}:${rpcId}`;
        const item: Extract<Item, { kind: 'request' }> = {
          kind: 'request', id, turnId: turn.id, status: 'pending',
          body: {
            type: 'approval', tool: 'Bash',
            input: { command: params?.command ?? params?.parsedCmd, cwd: params?.cwd },
            reason: typeof params?.reason === 'string' ? params.reason : undefined,
            canRemember: true,
          },
        };
        emit(item);
        return new Promise(resolve => { pending.set(id, { kind: 'command', rpcId, providerTurnId: notifTurn, externalIds, item, resolve }); });
      }
      case 'item/fileChange/requestApproval': {
        if (mode === 'full-access') return { decision: 'accept' };
        if (sessionAllowances.has('file-change')) return { decision: 'acceptForSession' };
        const externalIds = [params?.approvalId, params?.itemId].filter((v): v is string => typeof v === 'string' && v.length > 0);
        const id = `request:codex:${turn.id}:${rpcId}`;
        const item: Extract<Item, { kind: 'request' }> = {
          kind: 'request', id, turnId: turn.id, status: 'pending',
          body: {
            type: 'approval', tool: 'Edit',
            input: { grantRoot: params?.grantRoot, reason: params?.reason },
            reason: typeof params?.reason === 'string' ? params.reason : undefined,
            canRemember: true,
          },
        };
        emit(item);
        return new Promise(resolve => { pending.set(id, { kind: 'file-change', rpcId, providerTurnId: notifTurn, externalIds, item, resolve }); });
      }
      case 'item/tool/requestUserInput': {
        const rawQs = Array.isArray(params?.questions) ? params.questions : [];
        const questionIds = new Map<string, string>();
        const questions: Question[] = rawQs.map((q: any, index: number) => {
          const text = String(q?.question ?? `Question ${index + 1}`);
          const qid = String(q?.id ?? `q-${index + 1}`);
          questionIds.set(qid, qid);
          if (!questionIds.has(text)) questionIds.set(text, qid);
          const opts = Array.isArray(q?.options) ? q.options.map((o: any) => ({
            label: String(o?.label ?? ''),
            description: typeof o?.description === 'string' ? o.description : undefined,
          })).filter((o: { label: string }) => o.label) : [];
          return { id: qid, question: text, header: typeof q?.header === 'string' ? q.header : undefined, options: opts };
        });
        const externalIds = [params?.itemId].filter((v): v is string => typeof v === 'string' && v.length > 0);
        const id = `request:codex:${turn.id}:${rpcId}`;
        const item: Extract<Item, { kind: 'request' }> = {
          kind: 'request', id, turnId: turn.id, status: 'pending',
          body: { type: 'question', questions },
        };
        emit(item);
        return new Promise(resolve => { pending.set(id, { kind: 'question', rpcId, providerTurnId: notifTurn, externalIds, item, questionIds, resolve }); });
      }
      case 'mcpServer/elicitation/request': {
        const externalIds = [params?.id].filter((v): v is string => typeof v === 'string' && v.length > 0);
        const id = `request:codex:${turn.id}:${rpcId}`;
        const item: Extract<Item, { kind: 'request' }> = {
          kind: 'request', id, turnId: turn.id, status: 'pending',
          body: {
            type: 'approval',
            tool: `mcp:${params?.serverName ?? 'server'}`,
            input: params?.message ?? params,
            reason: typeof params?.message === 'string' ? params.message : undefined,
            canRemember: false,
          },
        };
        emit(item);
        return new Promise(resolve => { pending.set(id, { kind: 'elicitation', rpcId, providerTurnId: notifTurn, externalIds, item, resolve }); });
      }
      default:
        throw Object.assign(new Error(`Unsupported server request: ${method}`), { code: -32601 });
    }
  }

  function threadConfig(): Record<string, unknown> {
    return {
      mcp_optional_startup_grace_ms: 10_000,
      ...(options.mcp ? {
        'mcp_servers.iron': {
          url: options.mcp.endpoint,
          http_headers: { Authorization: options.mcp.authorizationHeader },
          tool_timeout_sec: MCP_TOOL_TIMEOUT_SEC,
        },
      } : {}),
    };
  }

  async function ensureReady(): Promise<CodexAppServerClient> {
    if (client && readyPromise) return readyPromise;
    const rpc = new CodexAppServerClient(
      options.executable,
      ['app-server', '--listen', 'stdio://', '-c', 'thread_unload_delay_secs=0'],
      thread.cwd,
      options.env,
    );
    client = rpc;
    rpc.onNotification = handleNotification;
    rpc.onServerRequest = handleServerRequest;
    rpc.onFailure = (error) => {
      if (closed || client !== rpc) return;
      void retireClient(rpc);
      if (turn) finishTurn(stopAsked ? 'interrupted' : 'failed', error.message);
      else if (!stopAsked) emitThread({ status: 'error', error: error.message, phase: undefined });
    };

    readyPromise = (async () => {
      emitThread({ status: 'starting', phase: sessionId ? 'resume' : 'launch' });
      try {
        await rpc.request('initialize', {
          clientInfo: { name: 'iron', title: 'Iron', version: '0.1.0' },
          capabilities: { experimentalApi: true, optOutNotificationMethods: ['turn/diff/updated'] },
        }, INIT_TIMEOUT_MS);
      } catch (error: any) {
        if (!(error?.code === -32600 && /already initialized/i.test(String(error?.message)))) throw error;
      }
      rpc.notify('initialized');

      const config = threadConfig();
      if (sessionId) {
        try {
          const resumed = await rpc.request('thread/resume', {
            threadId: sessionId,
            cwd: thread.cwd,
            ...(thread.model ? { model: thread.model } : {}),
            excludeTurns: true,
            config,
          });
          sessionId = resumed?.thread?.id ?? sessionId;
          emitThread({ sessionId, model: resumed?.model ?? thread.model });
          return rpc;
        } catch (error: any) {
          const msg = String(error?.message ?? '');
          // Active writer lock must surface, never silently fork (TR-CX-33).
          if (/active writer/i.test(msg)) throw error;
          if (/archived/i.test(msg)) {
            await rpc.request('thread/unarchive', { threadId: sessionId });
            const resumed = await rpc.request('thread/resume', {
              threadId: sessionId, cwd: thread.cwd, ...(thread.model ? { model: thread.model } : {}), excludeTurns: true, config,
            });
            sessionId = resumed?.thread?.id ?? sessionId;
            emitThread({ sessionId, model: resumed?.model ?? thread.model });
            return rpc;
          }
          // Missing rollout recovers by starting a fresh Codex thread (TR-CX-33).
          if (!/no rollout found|not found/i.test(msg)) throw error;
          sessionId = undefined;
        }
      }

      const started = await rpc.request('thread/start', {
        cwd: thread.cwd,
        ...(thread.model ? { model: thread.model } : {}),
        config,
      });
      sessionId = started?.thread?.id;
      if (!sessionId) throw new Error('Codex did not return a thread id.');
      emitThread({ sessionId, model: started?.model ?? thread.model });
      return rpc;
    })().catch((error) => {
      retireClient(rpc);
      throw error;
    });
    return readyPromise;
  }

  return {
    send(next, text) {
      if (closed) throw new Error('The session is closed.');
      if (turn) throw new Error('A turn is already running.');
      // Register pending turn before sending turn/start (TR-CX-22).
      const thisTurn = next;
      turn = thisTurn;
      codexTurnId = null;
      stopAsked = false;
      sink.turn(thisTurn);

      void (async () => {
        let rpc: CodexAppServerClient | null = null;
        try {
          rpc = await ensureReady();
          if (closed || turn !== thisTurn) return;
          if (stopAsked) { finishTurn('interrupted'); return; }
          const { approvalPolicy, sandboxPolicy } = codexTurnPolicy(mode);
          const clean = sanitizeCodexText(text);
          const started = await rpc.request('turn/start', {
            threadId: sessionId,
            input: [{ type: 'text', text: clean }],
            cwd: thread.cwd,
            ...(thread.model ? { model: thread.model } : {}),
            summary: 'auto',
            approvalPolicy,
            sandboxPolicy,
            ...(options.instructions ? { additionalContext: { iron: { kind: 'application', value: options.instructions } } } : {}),
          });
          if (closed || turn !== thisTurn) return;
          if (typeof started?.turn?.id === 'string') bindCodexTurn(started.turn.id);
          if (stopAsked && codexTurnId && sessionId) {
            void rpc.request('turn/interrupt', { threadId: sessionId, turnId: codexTurnId }, 10_000).catch(() => {});
          }
        } catch (error: any) {
          if (error?.timedOut) retireClient(rpc);
          if (closed || turn !== thisTurn) return;
          finishTurn(stopAsked ? 'interrupted' : 'failed', error instanceof Error ? error.message : String(error));
        }
      })();
    },
    interrupt() {
      if (closed || !turn || stopAsked) return;
      stopAsked = true;
      for (const req of unboundRequests.splice(0)) req.resolve(cancelShapeForMethod(req.method));
      for (const [id, entry] of [...pending]) settleRequest(id, 'cancelled', cancelReply(entry));
      if (client && sessionId && codexTurnId) {
        const rpc = client;
        const tid = sessionId;
        void rpc.request('turn/interrupt', { threadId: tid, turnId: codexTurnId }, 10_000).catch(() => {});
        // Terminate lingering background terminals (TR-CX-25).
        void rpc.request('thread/backgroundTerminals/list', { threadId: tid }, 5_000)
          .then((res: any) => {
            const list = Array.isArray(res?.terminals) ? res.terminals : [];
            for (const term of list) {
              const pid = term?.processId ?? term?.id;
              if (pid !== undefined) void rpc.request('thread/backgroundTerminals/terminate', { threadId: tid, processId: pid }, 5_000).catch(() => {});
            }
          })
          .catch(() => {});
      }
      // Offer automatic force-settle if Codex never emits turn/completed within 10 s (TR-CX-24).
      stopFallback = setTimeout(() => {
        stopFallback = null;
        if (closed || !turn) return;
        retireClient(client);
        finishTurn('interrupted');
      }, 10_000);
    },
    respond(requestId, response) {
      const entry = pending.get(requestId);
      if (!entry) return false;
      if (entry.kind === 'question') {
        if ('answers' in response) {
          const mapped: Record<string, { answers: string[] }> = {};
          for (const [qText, val] of Object.entries(response.answers)) {
            const qid = entry.questionIds.get(qText) ?? qText;
            mapped[qid] = { answers: [val] };
          }
          return settleRequest(requestId, 'resolved', { answers: mapped }, Object.values(response.answers).join('; '));
        }
        return settleRequest(requestId, 'resolved', { answers: {} }, 'Skipped');
      }
      if ('answers' in response) return false;
      if (entry.kind === 'elicitation') {
        const action = response.decision === 'deny' ? 'decline' : 'accept';
        return settleRequest(requestId, 'resolved', { action }, action === 'accept' ? 'Allowed' : 'Declined');
      }
      if (response.decision === 'deny') {
        return settleRequest(requestId, 'resolved', { decision: 'decline' }, 'Declined');
      }
      if (response.decision === 'allow-session') {
        sessionAllowances.add(entry.kind);
        return settleRequest(requestId, 'resolved', { decision: 'acceptForSession' }, 'Allowed for this chat');
      }
      return settleRequest(requestId, 'resolved', { decision: 'accept' }, 'Allowed');
    },
    setMode(next) {
      if (turn) throw new Error('Wait for the turn to finish before changing permission mode.');
      if (next !== mode) sessionAllowances.clear();
      mode = next;
    },
    close() {
      if (closed) return Promise.resolve();
      closed = true;
      if (stopFallback) { clearTimeout(stopFallback); stopFallback = null; }
      if (turn) { stopAsked = true; finishTurn('interrupted'); }
      return retireClient(client);
    },
  };
}
