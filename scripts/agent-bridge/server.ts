import { validImages } from '../../src-ui/model/images';
import { createServer, type IncomingMessage } from 'node:http';
import { timingSafeEqual, randomBytes } from 'node:crypto';
import { codexRuntime, claudeRuntime, codexModels, claudeModels, claudeAuth, type ModelEntry, type ModelLister, type Runtime, type RuntimeSession } from './runtimes';
import { resolveClaude, resolveCodex } from '../../src-agent/resolve';
import { agentLog, agentLogDir, type AgentLog } from './log';
import { fileURLToPath } from 'node:url';
import type { CompletionRequest } from '../../src-ui/model/runtime-options';
import { isEffort, isLoopbackOrigin, isServiceTier } from '../../src-ui/model/runtime-options';

/** History (12) + request + a turn's 20 model calls after the first (each a
 *  reply and an answer: steps, pictures, looks, topics, repairs), with room. */
const MAX_MESSAGES = 64;

export function validateRequest(value: unknown): CompletionRequest {
  const request = value as CompletionRequest;
  if (!request || !['codex', 'claude'].includes(request.provider) || typeof request.system !== 'string' || !request.system.trim() ||
    !Array.isArray(request.messages) || !request.messages.length || request.messages.length > MAX_MESSAGES ||
    request.messages.some(message => !message || !['user', 'assistant'].includes(message.role) || typeof message.content !== 'string' || (message.images !== undefined && (message.role !== 'user' || !validImages(message.images)))) ||
    (request.model !== undefined && (typeof request.model !== 'string' || request.model.length > 200)) ||
    (request.effort !== undefined && !isEffort(request.effort)) ||
    (request.serviceTier !== undefined && (request.provider !== 'codex' || !isServiceTier(request.serviceTier))) ||
    (request.turn !== undefined && !isTurnId(request.turn))) {
    throw new Error('Invalid completion request');
  }
  return request;
}

/** A chat turn's id: a UUID, or any short word-like name. */
function isTurnId(value: unknown): value is string {
  return typeof value === 'string' && /^[\w-]{1,100}$/.test(value);
}

/** How long a turn's runtime session waits for its next call before it is
 *  closed: about the provider's prompt-cache lifetime, after which reusing it
 *  saves little. The page ends it sooner with `POST /end`. */
const SESSION_IDLE_MS = 300_000;

type Message = CompletionRequest['messages'][number];
const sameMessage = (a: Message, b: Message) => a.role === b.role && a.content === b.content &&
  (a.images ?? []).length === (b.images ?? []).length && (a.images ?? []).every((image, i) => image.data === b.images![i].data);

/** The messages a request adds to a session that has seen `history`, or
 *  null when it does not continue it: the same conversation so far, then
 *  only user messages (the page's answers to the last reply). */
export function continuation(history: Message[], messages: Message[]): Message[] | null {
  if (!history.length || messages.length <= history.length || !history.every((m, i) => sameMessage(m, messages[i]))) return null;
  const added = messages.slice(history.length);
  return added.every(m => m.role === 'user') ? added : null;
}

/** Image-bearing completions may be large; every other route stays small. */
const SMALL_BODY = 1_000_000;
const COMPLETION_BODY = 32_000_000;

async function readBody(request: IncomingMessage, limit = SMALL_BODY) {
  const chunks: Buffer[] = [];
  let bytes = 0;
  for await (const chunk of request) {
    bytes += chunk.length;
    if (bytes > limit) throw new Error(`Request exceeds ${limit / 1_000_000} MB limit`);
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

export function createAgentBridge(options: {
  token: string;
  origins: string[];
  runtimes?: Record<'codex' | 'claude', Runtime>;
  /** What each runtime offers, for the model picker (`POST /models`). */
  models?: Partial<Record<'codex' | 'claude', ModelLister>>;
  /** How long a runtime may go without producing anything (default 90 s). */
  timeoutMs?: number;
  /** How long one completion may take in all (default 10 min). */
  totalTimeoutMs?: number;
  /** How often a streamed completion pings while the runtime is quiet. */
  pingMs?: number;
  allowPairing?: boolean;
  /** Where model calls and turn outcomes are written (log.ts); none if absent. */
  log?: AgentLog | null;
}) {
  const log = options.log ?? null;
  if (options.token.length < 32) throw new Error('Bridge token must be at least 32 characters');
  const runtimes = options.runtimes ?? { codex: codexRuntime(), claude: claudeRuntime() };
  const models = options.models ?? (options.runtimes ? {} : { codex: codexModels(), claude: claudeModels });
  // A login's model list changes rarely: asked once a few minutes.
  const listed = new Map<string, { at: number; models: ModelEntry[] }>();
  let busy = false;
  const active = new Set<AbortController>();
  // The turn's runtime session (runtimes.ts), one at a time: a call that
  // continues its conversation sends only what is new to the same process.
  let live: { turn: string; key: string; history: Message[]; session: RuntimeSession; idle?: ReturnType<typeof setTimeout> } | null = null;
  const endSession = async () => {
    const ending = live;
    live = null;
    if (!ending) return;
    clearTimeout(ending.idle);
    await ending.session.close().catch(() => {});
  };
  const server = createServer(async (request, response) => {
    response.setHeader('Cache-Control', 'no-store');
    const send = (status: number, value: object) => {
      if (!response.destroyed) response.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(value));
    };
    const host = request.headers.host ?? '';
    if (!/^(127\.0\.0\.1|localhost|\[::1\]):\d+$/.test(host)) return send(403, { error: 'Invalid Host' });
    const origin = request.headers.origin;
    if (origin && !options.origins.includes(origin)) return send(403, { error: 'Origin not allowed' });
    if (origin) {
      response.setHeader('Access-Control-Allow-Origin', origin);
      response.setHeader('Vary', 'Origin');
    }
    if (request.method === 'OPTIONS') {
      response.setHeader('Access-Control-Allow-Methods', 'POST');
      response.setHeader('Access-Control-Allow-Headers', 'Authorization, Content-Type, X-Iron-Local-Pairing');
      response.writeHead(204).end();
      return;
    }
    if (request.url === '/pair' && options.allowPairing) {
      if (request.method !== 'POST' || !origin || !isLoopbackOrigin(origin) || request.headers['x-iron-local-pairing'] !== '1') return send(403, { error: 'Local pairing requires a trusted loopback app origin and pairing header' });
      if (request.headers['content-type'] !== 'application/json') return send(415, { error: 'Expected application/json' });
      request.resume();
      return send(200, { token: options.token });
    }
    const actual = Buffer.from(request.headers.authorization ?? '');
    const expected = Buffer.from(`Bearer ${options.token}`);
    if (actual.length !== expected.length || !timingSafeEqual(actual, expected)) return send(401, { error: 'Invalid bridge token' });
    if (request.url === '/models' && request.method === 'POST') {
      if (request.headers['content-type'] !== 'application/json') return send(415, { error: 'Expected application/json' });
      try {
        const { provider } = await readBody(request);
        if (provider !== 'codex' && provider !== 'claude') throw new Error('Unknown provider');
        const cached = listed.get(provider);
        if (cached && Date.now() - cached.at < 300_000) return send(200, { models: cached.models });
        const lister = models[provider as 'codex' | 'claude'];
        const found = lister ? await lister(AbortSignal.timeout(15000)) : [];
        listed.set(provider, { at: Date.now(), models: found });
        return send(200, { models: found });
      } catch (error) {
        return send(400, { error: String(error) });
      }
    }
    // A turn's outcome, from the page (agent.ts): applied or rejected edits,
    // repairs, looks, Stop. Accepted, and dropped, when logging is off.
    if (request.url === '/log' && request.method === 'POST') {
      if (request.headers['content-type'] !== 'application/json') return send(415, { error: 'Expected application/json' });
      try {
        const record = await readBody(request);
        if (!record || typeof record !== 'object' || Array.isArray(record) || !isTurnId(record.turn)) throw new Error('Invalid log record');
        log?.write({ ...record, kind: 'turn' });
        return send(200, { logged: !!log });
      } catch (error) {
        return send(400, { error: String(error) });
      }
    }
    // The page's turn ended (agent.ts): its session is not needed again.
    if (request.url === '/end' && request.method === 'POST') {
      if (request.headers['content-type'] !== 'application/json') return send(415, { error: 'Expected application/json' });
      try {
        const { turn } = await readBody(request);
        if (!isTurnId(turn)) throw new Error('Invalid turn');
        const ended = live?.turn === turn && !busy;
        if (ended) await endSession();
        return send(200, { ended });
      } catch (error) {
        return send(400, { error: String(error) });
      }
    }
    if (request.url !== '/complete' || request.method !== 'POST') return send(404, { error: 'Not found' });
    if (request.headers['content-type'] !== 'application/json') return send(415, { error: 'Expected application/json' });
    if (busy) return send(429, { error: 'Agent bridge is busy' });
    busy = true;
    const controller = new AbortController();
    active.add(controller);
    // A runtime that is producing output may run long (a big component
    // build); one that has gone quiet is stuck. Each event resets the idle clock.
    let timedOut = false;
    const expire = () => { timedOut = true; controller.abort(); };
    let idle = setTimeout(expire, options.timeoutMs ?? 90000);
    const total = setTimeout(expire, options.totalTimeoutMs ?? 600000);
    const disconnect = () => { if (!response.writableEnded) controller.abort(); };
    response.on('close', disconnect);
    // NDJSON when asked (plans/specs/agent-streaming.md §2): deltas as the
    // runtime produces them, pings while it is quiet, then `done` or `error`.
    const streaming = (request.headers.accept ?? '').includes('application/x-ndjson');
    const line = (value: object) => { if (!response.destroyed && !response.writableEnded) response.write(`${JSON.stringify(value)}\n`); };
    let ping: ReturnType<typeof setInterval> | undefined;
    // What the log records of this call (log.ts).
    const started = Date.now();
    let payload: CompletionRequest | undefined;
    let firstTokenMs: number | undefined;
    let reasoning = '';
    let usage: unknown;
    let reply: string | undefined;
    let failure: string | undefined;
    /** Whether this call opened a session, continued one, or ran alone. */
    let session: 'new' | 'continued' | null = null;
    try {
      payload = validateRequest(await readBody(request, COMPLETION_BODY));
      if (streaming) {
        response.writeHead(200, { 'Content-Type': 'application/x-ndjson' });
        ping = setInterval(() => line({ type: 'ping' }), options.pingMs ?? 10000);
      }
      const onEvent = (event: Parameters<NonNullable<Parameters<Runtime>[2]>>[0]) => {
        firstTokenMs ??= Date.now() - started;
        if (event.type === 'reasoning') reasoning += event.delta;
        if (event.type === 'usage') { const { type: _, ...counts } = event; usage = counts; }
        clearTimeout(idle);
        idle = setTimeout(expire, options.timeoutMs ?? 90000);
        if (streaming) line(event);
      };
      const runtime = runtimes[payload.provider];
      let result: Awaited<ReturnType<Runtime>>;
      if (runtime.open && payload.turn) {
        const key = JSON.stringify([payload.provider, payload.model ?? null, payload.effort ?? null, payload.serviceTier ?? null, payload.system]);
        let added = live && live.turn === payload.turn && live.key === key ? continuation(live.history, payload.messages) : null;
        if (!live || !added) {
          await endSession();
          live = { turn: payload.turn, key, history: [], session: await runtime.open(payload) };
          added = payload.messages;
          session = 'new';
        } else session = 'continued';
        clearTimeout(live.idle);
        const current = live;
        try {
          result = await current.session.send(added, controller.signal, onEvent);
        } catch (error) {
          if (live === current) await endSession();
          throw error;
        }
        current.history = [...payload.messages, { role: 'assistant', content: result.text }];
        current.idle = setTimeout(() => { if (live === current) void endSession(); }, SESSION_IDLE_MS);
        current.idle.unref?.();
      } else result = await runtime(payload, controller.signal, onEvent);
      reply = result.text;
      usage ??= result.usage;
      if (typeof result.text !== 'string' || !result.text.trim()) throw new Error('Runtime returned no text');
      if (streaming) { line({ type: 'done', ...result }); response.end(); }
      else send(200, result);
    } catch (error) {
      const message = timedOut ? 'Agent runtime timed out' : String(error);
      failure = controller.signal.aborted && !timedOut ? 'stopped (the page disconnected)' : message;
      if (streaming && response.headersSent) { line({ type: 'error', error: message }); response.end(); }
      else send(timedOut ? 504 : 400, { error: message });
    } finally {
      if (log && payload) {
        log.write({
          kind: 'call', turn: payload.turn ?? null, provider: payload.provider, model: payload.model ?? null, effort: payload.effort ?? null, serviceTier: payload.serviceTier ?? null,
          ms: Date.now() - started, firstTokenMs: firstTokenMs ?? null, usage: usage ?? null, session,
          ...(failure ? { error: failure } : {}),
          system: log.system(payload.system), messages: log.messages(payload.messages),
          reply: reply ?? null, ...(reasoning ? { reasoning } : {}),
        });
      }
      clearTimeout(idle);
      clearTimeout(total);
      clearInterval(ping);
      response.off('close', disconnect);
      active.delete(controller);
      busy = false;
    }
  });
  server.requestTimeout = 10000;
  server.headersTimeout = 10000;
  return { server, stop: () => { for (const controller of active) controller.abort(); void endSession(); server.close(); server.closeAllConnections(); } };
}

if (import.meta.main) {
  const token = process.env.IRON_AGENT_TOKEN ?? randomBytes(24).toString('hex');
  const port = Number(process.env.IRON_AGENT_PORT ?? 4318);
  const origins = (process.env.IRON_AGENT_ORIGINS ?? 'http://localhost:5173,http://127.0.0.1:5173,tauri://localhost,http://tauri.localhost').split(',');
  // Each CLI is optional: a missing one fails only when it is asked.
  const codexBin = await resolveCodex().catch(() => process.env.IRON_CODEX_BIN ?? 'codex');
  const claudeBin = await resolveClaude().catch(() => process.env.IRON_CLAUDE_BIN ?? 'claude');
  const auth = claudeAuth();
  const logDir = agentLogDir(fileURLToPath(new URL('../..', import.meta.url)));
  const bridge = createAgentBridge({
    token, origins, allowPairing: true, log: logDir ? agentLog(logDir) : null,
    runtimes: { codex: codexRuntime(codexBin), claude: claudeRuntime(claudeBin, auth) },
    models: { codex: codexModels(codexBin), claude: claudeModels },
  });
  bridge.server.listen(port, '127.0.0.1', () => {
    console.log(`Iron agent bridge: http://127.0.0.1:${port}\nSession token: ${token}\nCodex:  ${codexBin}\nClaude: ${claudeBin} (${auth === 'api-key' ? 'ANTHROPIC_API_KEY' : 'your Claude subscription'})\nLog:    ${logDir ?? 'off (IRON_AGENT_LOG=0)'}\nTrusted local Iron dev pages pair automatically. Manual token entry remains available. Provider credentials stay local.`);
  });
  for (const signal of ['SIGINT', 'SIGTERM'] as const) process.on(signal, () => bridge.stop());
}
