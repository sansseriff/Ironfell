/**
 * The agent host: owns threads, their turns and items, persists them, serves
 * Iron's panels over one loopback WebSocket (src-ui/agent/protocol.ts), and
 * serves Iron's per-thread `iron` MCP tools over streamable HTTP at `/mcp`.
 * A thread's provider session lives here, not in a window, so work goes on
 * while the person looks at something else or reloads the page.
 */
import { realpathSync, renameSync, writeFileSync } from 'node:fs';
import { mkdir, readdir, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { randomUUID, timingSafeEqual } from 'node:crypto';
import type { ServerWebSocket } from 'bun';
import { AGENT_PROTOCOL, type ClientMessage, type HostMessage, type Item, type ProviderId, type ProviderStatus, type Question, type RequestResponse, type SetupState, type ThreadInfo, type ThreadSnapshot, type Turn } from '../src-ui/agent/protocol';
import { acpSession } from './acp/driver';
import { claudeSession, type ProviderSession } from './claude';
import { codexSession } from './codex';
import { instructions } from './instructions';
import { McpRegistry } from './mcp/registry';
import { createMcpHandler } from './mcp/server';
import { AuthManager } from './setup/auth';
import { InstallManager } from './setup/install';
import { PROVIDER_DEFINITIONS, PROVIDER_ORDER, vendorInstallCommand } from './setup/manifest';
import { probeAllProviders, probeProvider, providerEnv } from './setup/probe';
import { SetupStore } from './setup/store';

interface Thread extends ThreadSnapshot {
  session?: ProviderSession;
  mcpSessionId?: string;
  saving?: ReturnType<typeof setTimeout>;
  dirty?: boolean;
  saveGen?: number;
  inFlightWrites?: number;
  writeChain?: Promise<void>;
  /** For non-Claude providers outside full-access, whether `iron_run`/`iron_undo` was allowed for this chat. */
  ironToolAllowed?: boolean;
}

interface PendingRelay {
  socket: ServerWebSocket<unknown>;
  resolve(value: unknown): void;
  reject(error: Error): void;
  cleanup(): void;
}

interface PendingMcpQuestion {
  threadId: string;
  item: Extract<Item, { kind: 'request' }>;
  resolve(result: { answers: Record<string, string> } | { cancelled: true; reason: string }): void;
  cleanup(): void;
}

interface PendingMcpApproval {
  threadId: string;
  item: Extract<Item, { kind: 'request' }>;
  resolve(decision: 'allow' | 'allow-session' | 'deny' | 'cancelled'): void;
  cleanup(): void;
}

export interface HostOptions {
  token: string;
  /** Origins allowed to connect (the native app's, and dev pages when pairing). */
  origins: string[];
  dataDir: string;
  claude: { executable: string | null; version?: string; env: Record<string, string | undefined> };
  codex?: { executable: string | null; version?: string; env: Record<string, string | undefined> };
  antigravity?: { executable: string | null; version?: string; env: Record<string, string | undefined> };
  /** Base environment used for probing, auth, and installs (defaults to claude.env). */
  baseEnv?: Record<string, string | undefined>;
  /** Run passive CLI/auth probes automatically after startup (true in main.ts). */
  autoProbe?: boolean;
  /** Optional installer script overrides for automated testing. */
  installCommands?: Partial<Record<ProviderId, string>>;
  port?: number;
  /** Dev only: `POST /pair` hands the token to a loopback dev page. */
  allowPairing?: boolean;
  /** Disable `iron` MCP server attachment (default: enabled). */
  disableMcp?: boolean;
}

const MAX_ITEMS = 2000;
const TITLE_CHARS = 60;
const RELAY_TIMEOUT_MS = 120_000;
const SAFE_THREAD_ID = /^[A-Za-z0-9_-]{1,128}$/;

function canonicalCwd(raw: string): string {
  try { return realpathSync(raw); } catch { return raw; }
}

export async function startHost(options: HostOptions) {
  const threads = new Map<string, Thread>();
  const sockets = new Set<ServerWebSocket<unknown>>();
  const socketDocs = new Map<ServerWebSocket<unknown>, string | undefined>();
  const relays = new Map<string, PendingRelay>();
  const mcpQuestions = new Map<string, PendingMcpQuestion>();
  const mcpApprovals = new Map<string, PendingMcpApproval>();
  const pendingDeletes = new Set<Promise<void>>();
  const pendingCleanups = new Set<Promise<void>>();
  let stopped = false;

  const trackCleanup = (p: Promise<void>): Promise<void> => {
    pendingCleanups.add(p);
    void p.finally(() => pendingCleanups.delete(p));
    return p;
  };
  const threadDir = join(options.dataDir, 'threads');
  await mkdir(threadDir, { recursive: true });
  for (const name of await readdir(threadDir)) {
    if (!name.endsWith('.json')) continue;
    try {
      const saved = JSON.parse(await readFile(join(threadDir, name), 'utf8')) as ThreadSnapshot;
      if (!saved?.thread?.id || !SAFE_THREAD_ID.test(saved.thread.id)) continue;
      // A turn that was running when the host stopped did not finish.
      for (const turn of saved.turns) if (turn.status === 'running') Object.assign(turn, { status: 'interrupted', endedAt: turn.endedAt ?? Date.now() });
      for (const item of saved.items) {
        if (item.kind === 'tool' && item.status === 'running') item.status = 'failed';
        if (item.kind === 'request' && item.status === 'pending') item.status = 'cancelled';
      }
      saved.thread.status = 'idle';
      saved.thread.phase = undefined;
      threads.set(saved.thread.id, saved);
    } catch (error) {
      console.error(`Skipped unreadable thread ${name}: ${error}`);
    }
  }

  let boundPort = options.port ?? 0;
  const mcpRegistry = new McpRegistry(() => `http://127.0.0.1:${boundPort}/mcp`);
  const baseEnv = options.baseEnv ?? options.claude.env;
  const setupStore = new SetupStore(options.dataDir);
  await setupStore.load();

  const initialProvider = (id: ProviderId): ProviderStatus => {
    const def = PROVIDER_DEFINITIONS[id];
    const seed = id === 'claude' ? options.claude : id === 'codex' ? options.codex : options.antigravity;
    const cfg = setupStore.providerConfig(id);
    const exe = cfg.binaryPath || seed?.executable || null;
    return {
      id,
      label: cfg.label || def.label,
      installed: !!exe,
      runtimeSupported: def.runtimeSupported,
      version: seed?.version,
      path: exe ?? undefined,
      auth: { status: exe ? 'unknown' : 'signed-out', methods: def.authMethods },
      models: def.models,
      installCommand: vendorInstallCommand(id),
      config: cfg,
      error: exe ? undefined : `${def.label} (${def.binary}) was not found on this computer.`,
    };
  };
  let providerList: ProviderStatus[] = PROVIDER_ORDER.map(initialProvider);
  const probeSeq: Record<ProviderId, number> = { claude: 0, codex: 0, antigravity: 0 };

  const broadcast = (message: HostMessage) => {
    const text = JSON.stringify(message);
    for (const socket of sockets) socket.send(text);
  };
  const sendError = (socket: ServerWebSocket<unknown> | null, error: unknown, requestId?: string) => {
    const msg: HostMessage = { type: 'error', error: error instanceof Error ? error.message : String(error), ...(requestId ? { requestId } : {}) };
    if (socket && sockets.has(socket)) socket.send(JSON.stringify(msg));
    else broadcast(msg);
  };
  const setupState = (): SetupState => ({
    welcomeDone: setupStore.current.welcomeDone,
    authFlow: authManager.current,
    installJob: installManager.current,
  });
  const broadcastSetup = () => broadcast({ type: 'setup', setup: setupState() });

  async function refreshProviders(target?: ProviderId, requestId?: string): Promise<ProviderStatus[]> {
    if (target) {
      const seq = ++probeSeq[target];
      const updated = await probeProvider(target, baseEnv, setupStore.providerConfig(target));
      if (probeSeq[target] === seq) {
        providerList = providerList.map(p => (p.id === target ? updated : p));
      }
    } else {
      const seqs = Object.fromEntries(PROVIDER_ORDER.map(id => [id, ++probeSeq[id]])) as Record<ProviderId, number>;
      const results = await probeAllProviders(baseEnv, setupStore.current.providers);
      providerList = providerList.map((prev, idx) => {
        const next = results[idx]!;
        return probeSeq[next.id] === seqs[next.id] ? next : prev;
      });
    }
    broadcast({ type: 'providers', providers: providerList, ...(requestId ? { requestId } : {}) });
    return providerList;
  }

  const authManager = new AuthManager(
    () => broadcastSetup(),
    async (provider) => { await refreshProviders(provider); },
  );
  const installManager = new InstallManager(
    () => broadcastSetup(),
    async (provider) => {
      const updated = await refreshProviders(provider);
      return !!updated.find(p => p.id === provider)?.installed;
    },
    options.installCommands,
  );
  const providers = (): ProviderStatus[] => providerList;

  function resolveExecAndEnv(id: ProviderId): { executable: string | null; env: Record<string, string | undefined> } {
    const status = providerList.find(p => p.id === id);
    const cfg = setupStore.providerConfig(id);
    const seed = id === 'claude' ? options.claude : id === 'codex' ? options.codex : options.antigravity;
    const env = providerEnv(id, seed?.env ?? baseEnv, cfg);
    const executable = status?.path ?? seed?.executable ?? null;
    return { executable, env };
  }

  function snapshotJson(thread: Thread): string {
    const { thread: info, turns, items } = thread;
    return JSON.stringify({ thread: info, turns, items });
  }

  function persistAsync(thread: Thread) {
    if (stopped) return;
    const id = thread.thread.id;
    const payload = snapshotJson(thread);
    const gen = (thread.saveGen ?? 0) + 1;
    thread.saveGen = gen;
    thread.dirty = false;
    thread.inFlightWrites = (thread.inFlightWrites ?? 0) + 1;
    const prev = thread.writeChain ?? Promise.resolve();
    thread.writeChain = prev.then(async () => {
      try {
        if (stopped || threads.get(id) !== thread || thread.saveGen !== gen) return;
        const target = join(threadDir, `${id}.json`);
        const tmp = join(threadDir, `${id}.${randomUUID()}.tmp`);
        try {
          await writeFile(tmp, payload, 'utf8');
          if (stopped || threads.get(id) !== thread || thread.saveGen !== gen) {
            await rm(tmp, { force: true });
            return;
          }
          await rename(tmp, target);
        } catch (error) {
          await rm(tmp, { force: true }).catch(() => {});
          console.error(`Could not save thread ${id}: ${error}`);
        }
      } finally {
        thread.inFlightWrites = Math.max(0, (thread.inFlightWrites ?? 1) - 1);
      }
    });
  }

  function flushSync(thread: Thread, force = false): boolean {
    clearTimeout(thread.saving);
    thread.saving = undefined;
    const needsFlush = force || !!thread.dirty || (thread.inFlightWrites ?? 0) > 0;
    // Invalidate any in-flight async write so it cannot overwrite the newer sync snapshot.
    thread.saveGen = (thread.saveGen ?? 0) + 1;
    if (!needsFlush) return false;
    thread.dirty = false;
    const id = thread.thread.id;
    if (threads.get(id) !== thread) return false;
    const target = join(threadDir, `${id}.json`);
    const tmp = join(threadDir, `${id}.${randomUUID()}.tmp`);
    try {
      writeFileSync(tmp, snapshotJson(thread), 'utf8');
      renameSync(tmp, target);
      return true;
    } catch (error) {
      try { void rm(tmp, { force: true }); } catch { /* ignore */ }
      console.error(`Could not flush thread ${id}: ${error}`);
      return false;
    }
  }

  const save = (thread: Thread) => {
    if (threads.get(thread.thread.id) !== thread) return;
    thread.dirty = true;
    clearTimeout(thread.saving);
    thread.saving = setTimeout(() => {
      thread.saving = undefined;
      if (threads.get(thread.thread.id) !== thread) return;
      persistAsync(thread);
    }, 500);
  };
  const patch = (thread: Thread, change: Partial<ThreadInfo>) => {
    if (threads.get(thread.thread.id) !== thread) return;
    Object.assign(thread.thread, change, { updatedAt: Date.now() });
    broadcast({ type: 'thread', thread: thread.thread });
    save(thread);
  };
  const upsertItem = (thread: Thread, item: Item) => {
    if (threads.get(thread.thread.id) !== thread) return;
    const copy = { ...item };
    const index = thread.items.findIndex(existing => existing.id === copy.id);
    if (index >= 0) thread.items[index] = copy;
    else {
      thread.items.push(copy);
      if (thread.items.length > MAX_ITEMS) thread.items.splice(0, thread.items.length - MAX_ITEMS);
    }
    broadcast({ type: 'item', threadId: thread.thread.id, item: copy });
    save(thread);
  };
  const activeTurnId = (thread: Thread) =>
    thread.turns.findLast(turn => turn.status === 'running')?.id ?? thread.turns.at(-1)?.id ?? 'mcp';

  function settleMcpQuestion(
    requestId: string,
    status: 'resolved' | 'cancelled',
    result: { answers: Record<string, string> } | { cancelled: true; reason: string },
    answer?: string,
  ): boolean {
    const entry = mcpQuestions.get(requestId);
    if (!entry) return false;
    mcpQuestions.delete(requestId);
    entry.cleanup();
    const thread = threads.get(entry.threadId);
    if (thread) upsertItem(thread, { ...entry.item, status, answer });
    entry.resolve(result);
    return true;
  }

  function settleMcpApproval(
    requestId: string,
    status: 'resolved' | 'cancelled',
    decision: 'allow' | 'allow-session' | 'deny' | 'cancelled',
    answer?: string,
  ): boolean {
    const entry = mcpApprovals.get(requestId);
    if (!entry) return false;
    mcpApprovals.delete(requestId);
    entry.cleanup();
    const thread = threads.get(entry.threadId);
    if (thread) {
      if (decision === 'allow-session') thread.ironToolAllowed = true;
      upsertItem(thread, { ...entry.item, status, answer });
    }
    entry.resolve(decision);
    return true;
  }

  function cancelThreadMcpRequests(threadId: string, reason: string) {
    for (const [requestId, entry] of [...mcpQuestions]) {
      if (entry.threadId === threadId) settleMcpQuestion(requestId, 'cancelled', { cancelled: true, reason });
    }
    for (const [requestId, entry] of [...mcpApprovals]) {
      if (entry.threadId === threadId) settleMcpApproval(requestId, 'cancelled', 'cancelled');
    }
  }

  async function confirmIronTool(thread: Thread, tool: string, args: Record<string, unknown>, signal: AbortSignal): Promise<void> {
    if (signal.aborted) throw new Error('Tool call aborted.');
    const requestId = `request:mcp:${randomUUID()}`;
    const item: Extract<Item, { kind: 'request' }> = {
      kind: 'request',
      id: requestId,
      turnId: activeTurnId(thread),
      status: 'pending',
      body: {
        type: 'approval',
        tool: `iron:${tool}`,
        input: args,
        reason: 'This tool executes code or modifies the open Iron document.',
        canRemember: true,
      },
    };
    upsertItem(thread, item);
    const decision = await new Promise<'allow' | 'allow-session' | 'deny' | 'cancelled'>(resolve => {
      const onAbort = () => settleMcpApproval(requestId, 'cancelled', 'cancelled');
      signal.addEventListener('abort', onAbort, { once: true });
      mcpApprovals.set(requestId, {
        threadId: thread.thread.id,
        item,
        resolve,
        cleanup: () => signal.removeEventListener('abort', onAbort),
      });
    });
    if (decision === 'deny') throw new Error('The user declined this Iron tool call.');
    if (decision === 'cancelled') throw new Error('The Iron tool approval was cancelled.');
  }

  function selectSocketForThread(boundDoc: string | undefined, needsBoundDoc: boolean): ServerWebSocket<unknown> | undefined {
    const list = [...sockets];
    if (!list.length) return undefined;
    if (needsBoundDoc && boundDoc) {
      const matching = list.findLast(s => socketDocs.get(s) === boundDoc);
      if (matching) return matching;
      // If connected windows report their active document and none has boundDoc open, reject rather than mutating the wrong doc.
      const anyReported = list.some(s => socketDocs.get(s) !== undefined);
      if (anyReported) return undefined;
    }
    return list.at(-1);
  }

  async function relayTool(threadId: string, tool: string, args: Record<string, unknown>, signal: AbortSignal): Promise<unknown> {
    const thread = threads.get(threadId);
    if (!thread) throw new Error('No such thread.');
    // Outside full-access, gate document-mutating / script-executing MCP tools for non-Claude providers
    // (Claude gates them natively through canUseTool by excluding them from allowedTools).
    if (
      thread.thread.provider !== 'claude'
      && thread.thread.mode !== 'full-access'
      && !thread.ironToolAllowed
      && (tool === 'iron_run' || tool === 'iron_undo')
    ) {
      await confirmIronTool(thread, tool, args, signal);
    }

    const explicitDoc = typeof args.document === 'string' && args.document.trim() ? args.document.trim() : undefined;
    const boundDoc = thread.thread.documentId;
    const needsBoundDoc = (tool === 'iron_run' && !explicitDoc) || tool === 'iron_capture' || tool === 'iron_undo';
    const socket = selectSocketForThread(boundDoc, needsBoundDoc);
    if (!socket) {
      if (sockets.size > 0 && needsBoundDoc && boundDoc) {
        throw new Error(`The document bound to this chat (${boundDoc}) is not currently open in Iron.`);
      }
      throw new Error("Iron's editor window is not connected.");
    }
    if (signal.aborted) throw new Error('Tool call aborted.');
    const callId = randomUUID();
    return new Promise((resolve, reject) => {
      const onAbort = () => {
        if (!relays.delete(callId)) return;
        cleanup();
        reject(new Error('Tool call aborted.'));
      };
      const timer = setTimeout(() => {
        if (!relays.delete(callId)) return;
        cleanup();
        reject(new Error(`Tool ${tool} timed out after ${RELAY_TIMEOUT_MS / 1000}s.`));
      }, RELAY_TIMEOUT_MS);
      const cleanup = () => {
        clearTimeout(timer);
        signal.removeEventListener('abort', onAbort);
      };
      signal.addEventListener('abort', onAbort, { once: true });
      relays.set(callId, { socket, resolve, reject, cleanup });
      socket.send(JSON.stringify({
        type: 'tool_call',
        callId,
        threadId,
        ...(boundDoc ? { documentId: boundDoc } : {}),
        tool,
        args,
      } satisfies HostMessage));
    });
  }

  const handleMcp = createMcpHandler({
    registry: mcpRegistry,
    dataDir: options.dataDir,
    relay: relayTool,
    sendCard(threadId, title, markdown) {
      const thread = threads.get(threadId);
      if (!thread) return;
      upsertItem(thread, { kind: 'card', id: `card:${randomUUID()}`, turnId: activeTurnId(thread), title, markdown });
    },
    askUser(threadId, questions: Question[], signal: AbortSignal) {
      const thread = threads.get(threadId);
      if (!thread) return Promise.resolve({ cancelled: true as const, reason: 'No such thread.' });
      if (signal.aborted) return Promise.resolve({ cancelled: true as const, reason: 'Cancelled.' });
      const requestId = `request:mcp:${randomUUID()}`;
      const item: Extract<Item, { kind: 'request' }> = {
        kind: 'request',
        id: requestId,
        turnId: activeTurnId(thread),
        status: 'pending',
        body: { type: 'question', questions },
      };
      upsertItem(thread, item);
      return new Promise(resolve => {
        const onAbort = () => settleMcpQuestion(requestId, 'cancelled', { cancelled: true, reason: 'Cancelled.' });
        signal.addEventListener('abort', onAbort, { once: true });
        mcpQuestions.set(requestId, {
          threadId,
          item,
          resolve,
          cleanup: () => signal.removeEventListener('abort', onAbort),
        });
      });
    },
    showHtml(threadId, attachmentId, title, html, height) {
      const thread = threads.get(threadId);
      if (!thread) return;
      upsertItem(thread, { kind: 'html', id: `html:${attachmentId}`, turnId: activeTurnId(thread), attachmentId, title, html, height });
    },
  });

  function closeSession(thread: Thread): Promise<void> {
    const existing = thread.session;
    thread.session = undefined;
    const closed = trackCleanup(Promise.resolve(existing?.close()).catch(() => {}));
    if (thread.mcpSessionId) {
      mcpRegistry.revokeSession(thread.mcpSessionId);
      thread.mcpSessionId = undefined;
    }
    cancelThreadMcpRequests(thread.thread.id, 'The session closed.');
    return closed;
  }

  function session(thread: Thread): ProviderSession {
    if (thread.session) return thread.session;
    const { executable, env } = resolveExecAndEnv(thread.thread.provider);
    if (!executable) {
      throw new Error(`${PROVIDER_DEFINITIONS[thread.thread.provider].label} is not installed.`);
    }

    let created: ProviderSession | null = null;
    const active = () => threads.get(thread.thread.id) === thread && (!created || thread.session === created);
    const sink = {
      item(item: Item) {
        if (!active()) return;
        upsertItem(thread, item);
      },
      delta(itemId: string, text: string) {
        if (!active()) return;
        const item = thread.items.find(existing => existing.id === itemId);
        if (item && (item.kind === 'assistant' || item.kind === 'reasoning')) item.text += text;
        broadcast({ type: 'delta', threadId: thread.thread.id, itemId, text });
        save(thread);
      },
      turn(turn: Turn) {
        if (!active()) return;
        const index = thread.turns.findIndex(existing => existing.id === turn.id);
        if (index >= 0) thread.turns[index] = turn; else thread.turns.push(turn);
        if (turn.status !== 'running') cancelThreadMcpRequests(thread.thread.id, 'The turn ended.');
        broadcast({ type: 'turn', threadId: thread.thread.id, turn });
        save(thread);
      },
      thread(change: Partial<ThreadInfo>) {
        if (!active()) return;
        patch(thread, change);
      },
    };

    const mcp = options.disableMcp ? undefined : mcpRegistry.issue({ threadId: thread.thread.id, provider: thread.thread.provider });
    thread.mcpSessionId = mcp?.sessionId;
    try {
      created = thread.thread.provider === 'codex'
        ? codexSession(thread.thread, sink, {
            executable,
            env,
            instructions: instructions({ hasIronMcp: !!mcp }),
            mcp,
          })
        : thread.thread.provider === 'antigravity'
          ? acpSession(thread.thread, sink, {
              executable,
              args: ['acp'],
              env,
              instructions: instructions({ hasIronMcp: !!mcp }),
              mcp,
              flavor: 'antigravity',
              acceptsUnadvertisedHttpMcp: true,
            })
          : claudeSession(thread.thread, sink, {
              executable,
              env,
              instructions: instructions({ hasIronMcp: !!mcp }),
              mcp,
            });
      thread.session = created;
      return created;
    } catch (error) {
      if (thread.mcpSessionId) {
        mcpRegistry.revokeSession(thread.mcpSessionId);
        thread.mcpSessionId = undefined;
      }
      throw error;
    }
  }

  function respondMcp(requestId: string, response: RequestResponse): boolean {
    if (mcpQuestions.has(requestId)) {
      if ('answers' in response) {
        return settleMcpQuestion(requestId, 'resolved', { answers: response.answers }, Object.values(response.answers).join('; '));
      }
      return settleMcpQuestion(requestId, 'resolved', { cancelled: true, reason: 'The user skipped this question.' }, 'Skipped');
    }
    if (mcpApprovals.has(requestId)) {
      if ('answers' in response) return false;
      if (response.decision === 'deny') return settleMcpApproval(requestId, 'resolved', 'deny', 'Declined');
      if (response.decision === 'allow-session') return settleMcpApproval(requestId, 'resolved', 'allow-session', 'Allowed for this chat');
      return settleMcpApproval(requestId, 'resolved', 'allow', 'Allowed');
    }
    return false;
  }

  function handle(socket: ServerWebSocket<unknown>, message: ClientMessage) {
    if (message.type === 'window_state') {
      socketDocs.set(socket, message.documentId?.trim() || undefined);
      return;
    }
    if (message.type === 'tool_result') {
      const pending = relays.get(message.callId);
      if (!pending) return;
      relays.delete(message.callId);
      pending.cleanup();
      if (message.ok) pending.resolve(message.result);
      else pending.reject(new Error(message.error || 'Tool call failed.'));
      return;
    }
    if (message.type === 'probe_providers') {
      void refreshProviders(message.provider, message.requestId).catch(err => sendError(socket, err, message.requestId));
      return;
    }
    if (message.type === 'save_provider') {
      void (async () => {
        await setupStore.saveProvider(message.provider, message.config);
        await refreshProviders(message.provider, message.requestId);
      })().catch(err => sendError(socket, err, message.requestId));
      return;
    }
    if (message.type === 'start_login') {
      const { executable, env } = resolveExecAndEnv(message.provider);
      if (!executable) throw new Error(`${PROVIDER_DEFINITIONS[message.provider].label} is not installed yet.`);
      void authManager.start(message.provider, message.methodId, executable, env).catch(err => sendError(socket, err));
      return;
    }
    if (message.type === 'submit_login') {
      void authManager.submit(message.provider, message.value).catch(err => sendError(socket, err));
      return;
    }
    if (message.type === 'cancel_login') {
      authManager.cancel(message.provider);
      return;
    }
    if (message.type === 'logout_provider') {
      const { executable, env } = resolveExecAndEnv(message.provider);
      if (!executable) throw new Error(`${PROVIDER_DEFINITIONS[message.provider].label} is not installed.`);
      void authManager.logout(message.provider, executable, env).catch(err => sendError(socket, err));
      return;
    }
    if (message.type === 'install_provider') {
      const { env } = resolveExecAndEnv(message.provider);
      installManager.start(message.provider, env);
      return;
    }
    if (message.type === 'cancel_install') {
      installManager.cancel(message.provider);
      return;
    }
    if (message.type === 'dismiss_welcome') {
      void setupStore.setWelcomeDone(message.done ?? true)
        .then(() => broadcastSetup())
        .catch(err => sendError(socket, err));
      return;
    }
    if (message.type === 'create') {
      const { id, provider, cwd, mode, model, documentId } = message.thread;
      if (!SAFE_THREAD_ID.test(id)) throw new Error('Invalid thread id.');
      if (threads.has(id)) throw new Error('That thread already exists.');
      const now = Date.now();
      const boundDoc = documentId?.trim() || socketDocs.get(socket);
      const thread: Thread = {
        thread: {
          id,
          provider,
          cwd: canonicalCwd(cwd || homedir()),
          mode,
          model,
          ...(boundDoc ? { documentId: boundDoc } : {}),
          title: 'New chat',
          createdAt: now,
          updatedAt: now,
          status: 'idle',
        },
        turns: [],
        items: [],
      };
      threads.set(id, thread);
      broadcast({ type: 'thread', thread: thread.thread });
      save(thread);
      return;
    }
    const thread = threads.get(message.threadId);
    if (!thread) throw new Error('No such thread.');
    switch (message.type) {
      case 'send': {
        const text = message.text.trim();
        if (!text) return;
        const docId = message.documentId?.trim() || socketDocs.get(socket);
        if (!thread.thread.documentId && docId) patch(thread, { documentId: docId });
        const turn: Turn = { id: randomUUID(), status: 'running', startedAt: Date.now() };
        const user: Item = { kind: 'user', id: `user:${turn.id}`, turnId: turn.id, text };
        const provider = session(thread);
        mcpRegistry.touch(thread.thread.id);
        if (!thread.turns.length) patch(thread, { title: text.length > TITLE_CHARS ? `${text.slice(0, TITLE_CHARS - 1)}…` : text });
        provider.send(turn, text);
        upsertItem(thread, user);
        return;
      }
      case 'interrupt':
        cancelThreadMcpRequests(thread.thread.id, 'The user stopped the turn.');
        thread.session?.interrupt();
        return;
      case 'respond':
        if (respondMcp(message.requestId, message.response)) return;
        if (!thread.session?.respond(message.requestId, message.response)) throw new Error('That request is no longer waiting.');
        return;
      case 'configure': {
        if (thread.turns.some(turn => turn.status === 'running')) {
          throw new Error('Wait for the turn to finish first.');
        }
        const change: Partial<ThreadInfo> = {};
        const needsRestart = message.cwd !== undefined || message.model !== undefined;
        if (message.cwd !== undefined) change.cwd = canonicalCwd(message.cwd);
        if (message.model !== undefined) change.model = message.model || undefined;
        if (message.mode) {
          if (message.mode !== 'full-access') thread.ironToolAllowed = false;
          if (needsRestart || !thread.session) {
            change.mode = message.mode;
            if (needsRestart) closeSession(thread);
            patch(thread, change);
          } else {
            const nextMode = message.mode;
            void Promise.resolve(thread.session.setMode(nextMode))
              .then(() => {
                if (threads.get(thread.thread.id) !== thread) return;
                patch(thread, { mode: nextMode });
              })
              .catch(err => sendError(socket, err));
          }
          return;
        }
        if (needsRestart) closeSession(thread);
        patch(thread, change);
        return;
      }
      case 'delete': {
        clearTimeout(thread.saving);
        thread.saving = undefined;
        thread.dirty = false;
        threads.delete(thread.thread.id);
        closeSession(thread);
        mcpRegistry.revokeThread(thread.thread.id);
        const delPromise = (thread.writeChain ?? Promise.resolve())
          .catch(() => {})
          .finally(() => rm(join(threadDir, `${thread.thread.id}.json`), { force: true }).catch(() => {}));
        pendingDeletes.add(delPromise);
        void delPromise.finally(() => pendingDeletes.delete(delPromise));
        broadcast({ type: 'deleted', threadId: thread.thread.id });
        return;
      }
    }
  }

  const trusted = (request: Request) => {
    const host = request.headers.get('host') ?? '';
    const origin = request.headers.get('origin');
    return /^(127\.0\.0\.1|localhost):\d+$/.test(host) && (!origin || options.origins.includes(origin));
  };
  const expected = Buffer.from(options.token);
  const tokenMatches = (value: string | undefined) => {
    if (!value) return false;
    const buf = Buffer.from(value);
    return buf.length === expected.length && timingSafeEqual(buf, expected);
  };

  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: options.port ?? 0,
    fetch(request, server) {
      const url = new URL(request.url);
      if (url.pathname === '/mcp') return handleMcp(request);
      if (!trusted(request)) {
        console.error(`Refused ${url.pathname}: host ${request.headers.get('host')}, origin ${request.headers.get('origin')}`);
        return new Response('Forbidden', { status: 403 });
      }
      if (url.pathname === '/pair' && options.allowPairing && request.method === 'POST') {
        const origin = request.headers.get('origin');
        // Require an explicitly allowed browser Origin so local non-browser processes cannot fetch the WS token.
        if (!origin || !options.origins.includes(origin)) return new Response('Forbidden', { status: 403 });
        return Response.json({ token: options.token }, { headers: { 'Access-Control-Allow-Origin': origin } });
      }
      if (url.pathname === '/ws') {
        const offered = (request.headers.get('sec-websocket-protocol') ?? '').split(',').map(part => part.trim());
        if (offered[0] !== AGENT_PROTOCOL || !tokenMatches(offered[1])) return new Response('Unauthorized', { status: 401 });
        if (server.upgrade(request, { headers: { 'Sec-WebSocket-Protocol': AGENT_PROTOCOL } })) return undefined;
        return new Response('Upgrade failed', { status: 400 });
      }
      return new Response('Not found', { status: 404 });
    },
    websocket: {
      maxPayloadLength: 16 * 1024 * 1024,
      open(socket) {
        sockets.add(socket);
        const snapshot: HostMessage = {
          type: 'hello', home: homedir(), providers: providers(), setup: setupState(),
          threads: [...threads.values()].map(({ thread, turns, items }) => ({ thread, turns, items })),
        };
        socket.send(JSON.stringify(snapshot));
      },
      close(socket) {
        sockets.delete(socket);
        socketDocs.delete(socket);
        for (const [callId, pending] of [...relays]) {
          if (pending.socket !== socket) continue;
          relays.delete(callId);
          pending.cleanup();
          pending.reject(new Error("Iron's editor window disconnected."));
        }
      },
      message(socket, raw) {
        try {
          handle(socket, JSON.parse(String(raw)) as ClientMessage);
        } catch (error) {
          sendError(socket, error);
        }
      },
    },
  });
  boundPort = server.port!;
  if (options.autoProbe) {
    // Run passive auth + model probes after the port is ready so startup never blocks.
    void refreshProviders().catch(err => console.error(`Initial provider probe failed: ${err}`));
  }

  return {
    port: boundPort,
    mcpRegistry,
    refreshProviders,
    stop(): Promise<void> {
      stopped = true;
      const pendingCleanup: Promise<unknown>[] = [
        authManager.cancel(),
        installManager.cancel(),
        ...pendingDeletes,
        ...pendingCleanups,
      ];
      const reflushes: Promise<unknown>[] = [];
      for (const thread of threads.values()) {
        pendingCleanup.push(closeSession(thread));
        const hadInFlight = (thread.inFlightWrites ?? 0) > 0;
        const flushed = flushSync(thread);
        if (thread.writeChain) {
          // If an async rename was already dispatched before stop(), wait for it to settle
          // and then re-flush the latest snapshot so the older rename can never win.
          const drain = thread.writeChain.finally(() => {
            if (flushed || hadInFlight) flushSync(thread, true);
          });
          reflushes.push(drain);
        }
      }
      for (const [callId, pending] of [...relays]) {
        relays.delete(callId);
        pending.cleanup();
        pending.reject(new Error('Agent host stopped.'));
      }
      mcpRegistry.revokeAll();
      server.stop(true);
      return Promise.allSettled([...pendingCleanup, ...reflushes]).then(() => {});
    },
  };
}
