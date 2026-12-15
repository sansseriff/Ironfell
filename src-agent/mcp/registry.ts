/**
 * Per-thread MCP session credentials (plans/specs/native-agents.md §2, NA-2).
 * Ported from T3 Code's `McpSessionRegistry.ts` (MIT License, Copyright (c) 2026
 * T3 Tools Inc.; see third-party-licenses/t3code.txt).
 *
 * Each provider session receives a random bearer token whose SHA-256 hash maps
 * to `{ threadId, sessionId, provider }`. Handlers identify the calling thread
 * solely from this token, never from tool arguments. Idle tokens expire using
 * the larger of wall-clock and monotonic elapsed time; only a trusted turn
 * (`touch`) refreshes an expired token.
 */
import { createHash, randomBytes, randomUUID } from 'node:crypto';
import type { ProviderId } from '../../src-ui/agent/protocol';

export interface McpSessionScope {
  readonly threadId: string;
  readonly sessionId: string;
  readonly provider: ProviderId;
  readonly issuedAt: number;
}

export interface McpSessionConfig {
  readonly threadId: string;
  readonly sessionId: string;
  readonly provider: ProviderId;
  readonly endpoint: string;
  readonly authorizationHeader: string;
}

interface AliveMark {
  readonly wallMs: number;
  readonly monotonicMs: number;
}

interface CredentialRecord {
  readonly tokenHash: string;
  readonly scope: McpSessionScope;
  lastAlive: AliveMark;
  /** Set once a request finds the token idle; only `touch` clears it. */
  expired: boolean;
}

export interface McpRegistryOptions {
  /** Idle expiry window in ms (default 24 hours). */
  livenessWindowMs?: number;
  /** Injectable clock for deterministic tests. */
  now?: () => number;
}

const DEFAULT_LIVENESS_WINDOW_MS = 24 * 60 * 60 * 1_000;

function sha256Hex(token: string): string {
  return createHash('sha256').update(token, 'utf8').digest('hex');
}

function idleMs(since: AliveMark, now: AliveMark): number {
  return Math.max(now.wallMs - since.wallMs, now.monotonicMs - since.monotonicMs);
}

export class McpRegistry {
  private readonly records = new Map<string, CredentialRecord>();
  private readonly livenessWindowMs: number;
  private readonly markNow: () => AliveMark;

  constructor(private readonly endpoint: () => string, options: McpRegistryOptions = {}) {
    this.livenessWindowMs = options.livenessWindowMs ?? DEFAULT_LIVENESS_WINDOW_MS;
    this.markNow = options.now
      ? () => { const t = options.now!(); return { wallMs: t, monotonicMs: t }; }
      : () => ({ wallMs: Date.now(), monotonicMs: performance.now() });
  }

  issue(request: { threadId: string; provider: ProviderId }): McpSessionConfig {
    const alive = this.markNow();
    const sessionId = randomUUID();
    const rawToken = randomBytes(32).toString('base64url');
    const tokenHash = sha256Hex(rawToken);
    const scope: McpSessionScope = {
      threadId: request.threadId,
      sessionId,
      provider: request.provider,
      issuedAt: alive.wallMs,
    };
    this.records.set(tokenHash, { tokenHash, scope, lastAlive: alive, expired: false });
    return {
      threadId: request.threadId,
      sessionId,
      provider: request.provider,
      endpoint: this.endpoint(),
      authorizationHeader: `Bearer ${rawToken}`,
    };
  }

  resolve(rawToken: string): McpSessionScope | undefined {
    if (!rawToken) return undefined;
    const record = this.records.get(sha256Hex(rawToken));
    if (!record || record.expired) return undefined;
    const alive = this.markNow();
    if (idleMs(record.lastAlive, alive) > this.livenessWindowMs) {
      record.expired = true;
      return undefined;
    }
    record.lastAlive = alive;
    return record.scope;
  }

  /** Refresh all tokens belonging to `threadId` when the person sends a turn. */
  touch(threadId: string): void {
    const alive = this.markNow();
    for (const record of this.records.values()) {
      if (record.scope.threadId === threadId) {
        record.lastAlive = alive;
        record.expired = false;
      }
    }
  }

  revokeSession(sessionId: string): void {
    for (const [hash, record] of this.records) {
      if (record.scope.sessionId === sessionId) this.records.delete(hash);
    }
  }

  revokeThread(threadId: string): void {
    for (const [hash, record] of this.records) {
      if (record.scope.threadId === threadId) this.records.delete(hash);
    }
  }

  revokeAll(): void {
    this.records.clear();
  }
}
