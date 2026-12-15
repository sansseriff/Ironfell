/**
 * The agent host: owns threads, their turns and items, persists them, and
 * serves Iron's panels over one loopback WebSocket (src-ui/agent/protocol.ts).
 * A thread's provider session lives here, not in a window, so work goes on
 * while the person looks at something else or reloads the page.
 */
import { mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { timingSafeEqual } from 'node:crypto';
import type { ServerWebSocket } from 'bun';
import { AGENT_PROTOCOL, type ClientMessage, type HostMessage, type Item, type ProviderStatus, type ThreadInfo, type ThreadSnapshot, type Turn } from '../src-ui/agent/protocol';
import { claudeSession, type ProviderSession } from './claude';
import { instructions } from './instructions';

interface Thread extends ThreadSnapshot { session?: ProviderSession; saving?: ReturnType<typeof setTimeout> }

export interface HostOptions {
  token: string;
  /** Origins allowed to connect (the native app's, and dev pages when pairing). */
  origins: string[];
  dataDir: string;
  claude: { executable: string | null; version?: string; env: Record<string, string | undefined> };
  port?: number;
  /** Dev only: `POST /pair` hands the token to a loopback dev page. */
  allowPairing?: boolean;
}

const MAX_ITEMS = 2000;
const TITLE_CHARS = 60;

export async function startHost(options: HostOptions) {
  const threads = new Map<string, Thread>();
  const sockets = new Set<ServerWebSocket<unknown>>();
  const threadDir = join(options.dataDir, 'threads');
  await mkdir(threadDir, { recursive: true });
  for (const name of await readdir(threadDir)) {
    if (!name.endsWith('.json')) continue;
    try {
      const saved = JSON.parse(await readFile(join(threadDir, name), 'utf8')) as ThreadSnapshot;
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

  const providers = (): ProviderStatus[] => [{
    id: 'claude', label: 'Claude Code', installed: !!options.claude.executable, version: options.claude.version,
    path: options.claude.executable ?? undefined, error: options.claude.executable ? undefined : 'Claude Code was not found on this computer.',
  }];

  const broadcast = (message: HostMessage) => {
    const text = JSON.stringify(message);
    for (const socket of sockets) socket.send(text);
  };
  const save = (thread: Thread) => {
    clearTimeout(thread.saving);
    thread.saving = setTimeout(() => {
      const { thread: info, turns, items } = thread;
      void writeFile(join(threadDir, `${info.id}.json`), JSON.stringify({ thread: info, turns, items })).catch(error => console.error(`Could not save thread ${info.id}: ${error}`));
    }, 500);
  };
  const patch = (thread: Thread, change: Partial<ThreadInfo>) => {
    Object.assign(thread.thread, change, { updatedAt: Date.now() });
    broadcast({ type: 'thread', thread: thread.thread });
    save(thread);
  };

  function session(thread: Thread): ProviderSession {
    if (thread.session) return thread.session;
    if (!options.claude.executable) throw new Error('Claude Code is not installed.');
    thread.session = claudeSession(thread.thread, {
      item(item) {
        const index = thread.items.findIndex(existing => existing.id === item.id);
        if (index >= 0) thread.items[index] = item;
        else { thread.items.push(item); if (thread.items.length > MAX_ITEMS) thread.items.splice(0, thread.items.length - MAX_ITEMS); }
        broadcast({ type: 'item', threadId: thread.thread.id, item });
        save(thread);
      },
      delta(itemId, text) {
        const item = thread.items.find(existing => existing.id === itemId);
        if (item && (item.kind === 'assistant' || item.kind === 'reasoning')) item.text += text;
        broadcast({ type: 'delta', threadId: thread.thread.id, itemId, text });
      },
      turn(turn) {
        const index = thread.turns.findIndex(existing => existing.id === turn.id);
        if (index >= 0) thread.turns[index] = turn; else thread.turns.push(turn);
        broadcast({ type: 'turn', threadId: thread.thread.id, turn });
        save(thread);
      },
      thread(change) { patch(thread, change); },
    }, { executable: options.claude.executable, env: options.claude.env, instructions: instructions() });
    return thread.session;
  }

  function handle(message: ClientMessage) {
    if (message.type === 'create') {
      const { id, provider, cwd, mode, model } = message.thread;
      if (threads.has(id)) throw new Error('That thread already exists.');
      const now = Date.now();
      const thread: Thread = { thread: { id, provider, cwd: cwd || homedir(), mode, model, title: 'New chat', createdAt: now, updatedAt: now, status: 'idle' }, turns: [], items: [] };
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
        const turn: Turn = { id: crypto.randomUUID(), status: 'running', startedAt: Date.now() };
        const user: Item = { kind: 'user', id: `user:${turn.id}`, turnId: turn.id, text };
        const provider = session(thread);
        if (!thread.turns.length) patch(thread, { title: text.length > TITLE_CHARS ? `${text.slice(0, TITLE_CHARS - 1)}…` : text });
        provider.send(turn, text);
        thread.items.push(user);
        broadcast({ type: 'item', threadId: thread.thread.id, item: user });
        save(thread);
        return;
      }
      case 'interrupt': thread.session?.interrupt(); return;
      case 'respond':
        if (!thread.session?.respond(message.requestId, message.response)) throw new Error('That request is no longer waiting.');
        return;
      case 'configure': {
        const change: Partial<ThreadInfo> = {};
        if (message.mode) { change.mode = message.mode; thread.session?.setMode(message.mode); }
        // A new folder or model needs a new process; the conversation resumes in it.
        if (message.cwd !== undefined || message.model !== undefined) {
          if (thread.turns.some(turn => turn.status === 'running')) throw new Error('Wait for the turn to finish first.');
          if (message.cwd !== undefined) change.cwd = message.cwd;
          if (message.model !== undefined) change.model = message.model || undefined;
          thread.session?.close();
          thread.session = undefined;
        }
        patch(thread, change);
        return;
      }
      case 'delete':
        thread.session?.close();
        clearTimeout(thread.saving);
        threads.delete(thread.thread.id);
        void rm(join(threadDir, `${thread.thread.id}.json`), { force: true });
        broadcast({ type: 'deleted', threadId: thread.thread.id });
        return;
    }
  }

  const trusted = (request: Request) => {
    const host = request.headers.get('host') ?? '';
    const origin = request.headers.get('origin');
    return /^(127\.0\.0\.1|localhost):\d+$/.test(host) && (!origin || options.origins.includes(origin));
  };
  const expected = Buffer.from(options.token);
  const tokenMatches = (value: string | undefined) => !!value && value.length === options.token.length && timingSafeEqual(Buffer.from(value), expected);

  const server = Bun.serve({
    hostname: '127.0.0.1',
    port: options.port ?? 0,
    fetch(request, server) {
      if (!trusted(request)) {
        console.error(`Refused ${new URL(request.url).pathname}: host ${request.headers.get('host')}, origin ${request.headers.get('origin')}`);
        return new Response('Forbidden', { status: 403 });
      }
      const url = new URL(request.url);
      if (url.pathname === '/pair' && options.allowPairing && request.method === 'POST') {
        // Dev pages only: the origin check above already limited who asks.
        return Response.json({ token: options.token }, { headers: { 'Access-Control-Allow-Origin': request.headers.get('origin') ?? '' } });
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
          type: 'hello', home: homedir(), providers: providers(),
          threads: [...threads.values()].map(({ thread, turns, items }) => ({ thread, turns, items })),
        };
        socket.send(JSON.stringify(snapshot));
      },
      close(socket) { sockets.delete(socket); },
      message(socket, raw) {
        try {
          handle(JSON.parse(String(raw)) as ClientMessage);
        } catch (error) {
          socket.send(JSON.stringify({ type: 'error', error: error instanceof Error ? error.message : String(error) } satisfies HostMessage));
        }
      },
    },
  });

  return {
    port: server.port!,
    stop() {
      for (const thread of threads.values()) thread.session?.close();
      server.stop(true);
    },
  };
}
