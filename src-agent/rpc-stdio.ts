/**
 * Shared chunked-line NDJSON JSON-RPC stdio client for CLI agent subprocesses
 * (`codex app-server` and ACP agents like `agy acp`).
 *
 * Handles TR-CX-1..10 & TR-ACP-1..6:
 * - Chunked UTF-8 line framing (O(n), 128 MiB single-line cap).
 * - Blank line & stray non-JSON tolerance (up to 100 consecutive bad lines).
 * - Int32-safe positive request IDs; notifications omit `id`.
 * - Synchronous `onServerRequest` invocation up to its first `await`.
 * - Exit-code race window (250 ms) + informative stderr tail extraction.
 * - POSIX process-group cleanup (`detached: true`, SIGTERM → 2 s SIGKILL, 2.5 s cap).
 */
import { spawn, type ChildProcessWithoutNullStreams } from 'node:child_process';

const MAX_LINE_BYTES = 128 * 1024 * 1024;
const MAX_BAD_LINES = 100;
const DEFAULT_RPC_TIMEOUT_MS = 120_000;
const EXIT_RACE_WAIT_MS = 250;

export function pickStderrError(stderr: string): string {
  const lines = stderr.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
  for (let i = lines.length - 1; i >= 0; i--) {
    const line = lines[i]!;
    if (/^note: run with `RUST_BACKTRACE/i.test(line)) continue;
    if (/^stack backtrace:/i.test(line)) continue;
    if (/^Bun v\d/i.test(line)) continue;
    if (/^at\s+/.test(line)) continue;
    return line;
  }
  return '';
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

export interface StdioRpcOptions {
  label: string;
  /** Include `"jsonrpc": "2.0"` on outbound messages (required by ACP). */
  jsonRpcVersion?: boolean;
  /** Optional sentinel result that suppresses sending an RPC response (e.g. Codex `RESOLVED_EXTERNALLY`). */
  skipReplySentinel?: symbol;
  /** Optional hook for raw stdout lines before JSON parsing; return true to consume. */
  onRawLine?: (line: string) => boolean;
  /** Optional hook for stderr chunks. */
  onStderr?: (text: string) => void;
}

export class StdioJsonRpcClient {
  private readonly child: ChildProcessWithoutNullStreams;
  private readonly opts: StdioRpcOptions;
  private nextId = 0;
  private readonly pending = new Map<number, PendingRpc>();
  private stderrTail = '';
  private failure: Error | null = null;
  private closed = false;
  private exited = false;
  private exitSummary: string | null = null;
  private exitWaiters: (() => void)[] = [];

  onNotification: (method: string, params: any) => void = () => {};
  onServerRequest: (rpcId: string | number, method: string, params: any) => Promise<unknown> = async (_id, method) => {
    throw Object.assign(new Error(`Unsupported server request: ${method}`), { code: -32601 });
  };
  onFailure: (error: Error) => void = () => {};

  constructor(
    executable: string,
    args: string[],
    cwd: string,
    env: Record<string, string | undefined>,
    opts: StdioRpcOptions,
  ) {
    this.opts = opts;
    this.child = spawn(executable, args, {
      cwd,
      env: env as NodeJS.ProcessEnv,
      stdio: ['pipe', 'pipe', 'pipe'],
      detached: process.platform !== 'win32',
    });

    this.child.stderr.on('data', (chunk: Buffer) => {
      const text = chunk.toString('utf8').slice(0, 32_768);
      this.stderrTail = (this.stderrTail + text).slice(-4096);
      this.opts.onStderr?.(text);
    });
    this.child.stdin.on('error', (error: NodeJS.ErrnoException) => {
      void this.handleFailure(error.code === 'EPIPE' ? `${this.opts.label} closed its input stream.` : error.message);
    });
    this.child.on('error', (error) => {
      void this.handleFailure(`Could not start ${this.opts.label}: ${error.message}`);
    });
    this.child.on('exit', (code, signal) => {
      this.exited = true;
      const detail = pickStderrError(this.stderrTail);
      this.exitSummary = `${this.opts.label} exited (${signal ?? code ?? 'unknown'})${detail ? `: ${detail}` : ''}`;
      for (const wake of this.exitWaiters.splice(0)) wake();
      void this.handleFailure(this.exitSummary);
    });

    const decoder = new TextDecoder('utf-8');
    let chunks: string[] = [];
    let lineBytes = 0;
    let consecutiveBadLines = 0;

    const processLine = (rawLine: string, eof = false) => {
      const trimmed = rawLine.replace(/\r$/, '').trim();
      if (!trimmed) return;
      if (this.opts.onRawLine?.(trimmed)) return;
      let msg: any;
      try {
        msg = JSON.parse(trimmed);
      } catch {
        if (eof) return; // TR-ACP-4: tolerate truncated final line at EOF
        if (++consecutiveBadLines >= MAX_BAD_LINES) {
          void this.handleFailure(`${this.opts.label} emitted too many non-JSON lines on stdout.`);
        }
        return;
      }
      if (!msg || typeof msg !== 'object') return;
      consecutiveBadLines = 0;

      if (typeof msg.method === 'string' && msg.id !== undefined && msg.id !== null) {
        let reqPromise: Promise<unknown>;
        try {
          reqPromise = Promise.resolve(this.onServerRequest(msg.id, msg.method, msg.params ?? {}));
        } catch (error) {
          reqPromise = Promise.reject(error);
        }
        void reqPromise.then(
          (result) => {
            if (this.opts.skipReplySentinel && result === this.opts.skipReplySentinel) return;
            this.write({ id: msg.id, result: result ?? {} });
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

      if (msg.id !== undefined && msg.id !== null) {
        const entry = this.pending.get(Number(msg.id));
        if (!entry) return;
        this.pending.delete(Number(msg.id));
        clearTimeout(entry.timer);
        if (msg.error) {
          const err = Object.assign(new Error(msg.error.message || `${this.opts.label} RPC error`), {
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
              void this.handleFailure(`${this.opts.label} emitted an oversized JSON line.`);
              return;
            }
            chunks.push(tail);
          }
          break;
        }
        const piece = text.slice(start, nl);
        lineBytes += Buffer.byteLength(piece, 'utf8');
        if (lineBytes > MAX_LINE_BYTES) {
          void this.handleFailure(`${this.opts.label} emitted an oversized JSON line.`);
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
        processLine(chunks.join(''), true);
        chunks = [];
      }
      if (!this.closed) void this.handleFailure(`${this.opts.label} stdout closed unexpectedly.`);
    });
  }

  private async handleFailure(fallback: string) {
    if (this.closed || this.failure) return;
    if (!this.exited && !this.closed) {
      await new Promise<void>(resolve => {
        const timer = setTimeout(resolve, EXIT_RACE_WAIT_MS);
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

  private write(message: Record<string, unknown>) {
    if (this.closed || this.failure || this.child.stdin.destroyed) return;
    const wire = this.opts.jsonRpcVersion ? { jsonrpc: '2.0', ...message } : message;
    try {
      this.child.stdin.write(`${JSON.stringify(wire)}\n`);
    } catch (error) {
      void this.handleFailure(error instanceof Error ? error.message : String(error));
    }
  }

  /** Send a JSON-RPC notification (omits `id`, TR-ACP-2). */
  notify(method: string, params?: unknown) {
    this.write(params !== undefined ? { method, params } : { method });
  }

  request(method: string, params?: unknown, timeoutMs = DEFAULT_RPC_TIMEOUT_MS): Promise<any> {
    if (this.closed) return Promise.reject(new Error(`${this.opts.label} session closed.`));
    if (this.failure) return Promise.reject(this.failure);
    if (this.nextId >= 0x7fff_ff00) this.nextId = 0; // TR-ACP-1: int32-safe IDs
    const id = ++this.nextId;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(Object.assign(new Error(`${this.opts.label} request ${method} timed out after ${Math.round(timeoutMs / 1000)}s.`), { timedOut: true }));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      this.write(params !== undefined ? { id, method, params } : { id, method });
    });
  }

  close(): Promise<void> {
    if (this.closed) return Promise.resolve();
    this.closed = true;
    for (const entry of this.pending.values()) {
      clearTimeout(entry.timer);
      entry.reject(new Error(`${this.opts.label} session closed.`));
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
        if (!this.exited && this.child.exitCode === null) killProcessGroup(this.child, 'SIGKILL');
      }, 2000);
      const cap = setTimeout(done, 2500);
    });
  }
}
