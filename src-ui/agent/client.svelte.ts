/**
 * The panel's view of the agent host (src-agent/): one WebSocket for the
 * window, holding every thread the host owns. The host decides; this mirrors
 * what it sends and forwards what the person does. Native asks Tauri for the
 * host's address and token (`agent_host`); a loopback dev page pairs with a
 * host started by `bun run agent:dev`.
 */
import { isNativeHost } from '../runtime/native_host';
import { AGENT_PROTOCOL, type AcpRegistryEntry, type ClientMessage, type HostMessage, type Item, type PermissionMode, type ProviderConfig, type ProviderDriver, type ProviderId, type ProviderStatus, type RequestResponse, type SetupState, type ThreadSnapshot } from './protocol';

const DEV_HOST = 'http://127.0.0.1:4319';
const LAST_THREAD = 'iron.agent.thread';

export type ConnectionState = { status: 'connecting' } | { status: 'connected' } | { status: 'unavailable'; reason: string };

interface PendingAck {
  resolve(): void;
  reject(error: Error): void;
  timer: ReturnType<typeof setTimeout>;
}

function currentDocumentId(): string | undefined {
  const id = (window as any).__iron?.scope?.()?.current?.id;
  return typeof id === 'string' && id.trim() ? id.trim() : undefined;
}

async function discover(): Promise<{ endpoint: string; token: string }> {
  if (isNativeHost()) return await (window as any).__TAURI__.core.invoke('agent_host');
  if (!/^(localhost|127\.0\.0\.1)$/.test(location.hostname)) throw new Error('Agents run in the Iron desktop app.');
  const response = await fetch(`${DEV_HOST}/pair`, { method: 'POST' }).catch(() => null);
  if (!response?.ok) throw new Error('Start the agent host with `bun run agent:dev`, or use the Iron desktop app.');
  return { endpoint: `${DEV_HOST.replace('http', 'ws')}/ws`, token: (await response.json()).token };
}

/** Open an `https://` URL in the system browser on native, or a new tab in web dev mode. */
export async function openExternalUrl(url: string): Promise<void> {
  if (isNativeHost()) {
    await (window as any).__TAURI__.core.invoke('open_external', { url });
    return;
  }
  const page = window.open(url, '_blank');
  if (!page) throw new Error('The browser blocked the page.');
  page.opener = null;
}

export class AgentClient {
  connection: ConnectionState = $state({ status: 'connecting' });
  threads: ThreadSnapshot[] = $state([]);
  providers: ProviderStatus[] = $state([]);
  setup: SetupState = $state({ welcomeDone: true, authFlow: null, installJob: null });
  /** The ACP Registry catalogue, once Settings → Agents has asked for it. */
  acpRegistry: { version: string; agents: AcpRegistryEntry[] } | null = $state(null);
  /** The registry install in progress or last finished, keyed by agent id. */
  acpInstall: { agentId: string; status: 'running' | 'completed' | 'failed'; output: string; error?: string } | null = $state(null);
  helloReceived = $state(false);
  home = $state('');
  currentId = $state('');
  lastError = $state('');
  private socket: WebSocket | null = null;
  private retry = 0;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;
  private activeDocumentId: string | undefined = undefined;
  private pendingAcks = new Map<string, PendingAck>();

  constructor() {
    try { this.currentId = localStorage.getItem(LAST_THREAD) ?? ''; } catch { /* storage may be blocked */ }
    void this.connect();
  }

  get current(): ThreadSnapshot | undefined {
    return this.threads.find(t => t.thread.id === this.currentId);
  }

  /** Threads, most recently active first. */
  get listed(): ThreadSnapshot[] {
    return [...this.threads].sort((a, b) => b.thread.updatedAt - a.thread.updatedAt);
  }

  setDocumentId(documentId: string | undefined) {
    const normalized = documentId?.trim() || undefined;
    if (this.activeDocumentId === normalized) return;
    this.activeDocumentId = normalized;
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.socket.send(JSON.stringify({ type: 'window_state', documentId: normalized } satisfies ClientMessage));
    }
  }

  private scheduleReconnect() {
    if (this.retryTimer) return;
    const delay = Math.min(10_000, 500 * 2 ** Math.min(this.retry++, 5));
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null;
      void this.connect();
    }, delay);
  }

  private failPendingAcks(reason: string) {
    for (const [id, entry] of [...this.pendingAcks]) {
      this.pendingAcks.delete(id);
      clearTimeout(entry.timer);
      entry.reject(new Error(reason));
    }
  }

  private async connect() {
    this.connection = { status: 'connecting' };
    let target: { endpoint: string; token: string };
    try { target = await discover(); }
    catch (error) {
      this.connection = { status: 'unavailable', reason: error instanceof Error ? error.message : String(error) };
      // Keep retrying in case the sidecar is restarting or started slightly later.
      if (isNativeHost() || /^(localhost|127\.0\.0\.1)$/.test(location.hostname)) {
        this.scheduleReconnect();
      }
      return;
    }
    const socket = new WebSocket(target.endpoint, [AGENT_PROTOCOL, target.token]);
    this.socket = socket;
    socket.onopen = () => {
      this.retry = 0;
      this.connection = { status: 'connected' };
      const docId = this.activeDocumentId ?? currentDocumentId();
      this.activeDocumentId = docId;
      socket.send(JSON.stringify({ type: 'window_state', documentId: docId } satisfies ClientMessage));
    };
    socket.onmessage = event => this.receive(JSON.parse(String(event.data)) as HostMessage);
    socket.onclose = () => {
      if (this.socket !== socket) return;
      this.socket = null;
      this.failPendingAcks('Lost connection to the agent host.');
      this.connection = { status: 'unavailable', reason: 'Lost the connection to the agent host. Reconnecting…' };
      // The host outlives page reloads; it may be restarting.
      this.scheduleReconnect();
    };
  }

  private snapshot(id: string) { return this.threads.find(t => t.thread.id === id); }

  private settleAck(requestId: string | undefined, error?: string) {
    if (!requestId) return;
    const entry = this.pendingAcks.get(requestId);
    if (!entry) return;
    this.pendingAcks.delete(requestId);
    clearTimeout(entry.timer);
    if (error) entry.reject(new Error(error));
    else entry.resolve();
  }

  private receive(message: HostMessage) {
    switch (message.type) {
      case 'hello':
        this.threads = message.threads;
        this.providers = message.providers;
        this.setup = message.setup;
        this.helloReceived = true;
        this.home = message.home;
        if (!this.current) this.currentId = this.listed[0]?.thread.id ?? '';
        return;
      case 'acp_registry':
        this.acpRegistry = { version: message.version, agents: message.agents };
        this.settleAck(message.requestId);
        return;
      case 'acp_install':
        this.acpInstall = { agentId: message.agentId, status: message.status, output: message.output, error: message.error };
        return;
      case 'providers':
        this.providers = message.providers;
        this.settleAck(message.requestId);
        return;
      case 'setup':
        // News of the sign-in this one replaced does not take its place.
        if (this.loginAsked && message.setup.authFlow?.provider !== this.loginAsked) { this.setup = { ...message.setup, authFlow: this.setup.authFlow }; return; }
        this.setup = message.setup;
        this.loginAsked = null;
        return;
      case 'thread': {
        const found = this.snapshot(message.thread.id);
        if (found) found.thread = message.thread;
        else this.threads.push({ thread: message.thread, turns: [], items: [] });
        return;
      }
      case 'turn': {
        const found = this.snapshot(message.threadId);
        if (!found) return;
        const index = found.turns.findIndex(t => t.id === message.turn.id);
        if (index >= 0) found.turns[index] = message.turn; else found.turns.push(message.turn);
        return;
      }
      case 'item': {
        const found = this.snapshot(message.threadId);
        if (!found) return;
        const index = found.items.findIndex(i => i.id === message.item.id);
        if (index >= 0) found.items[index] = message.item; else found.items.push(message.item);
        return;
      }
      case 'delta': {
        const item = this.snapshot(message.threadId)?.items.find(i => i.id === message.itemId);
        if (item && (item.kind === 'assistant' || item.kind === 'reasoning')) item.text += message.text;
        return;
      }
      case 'deleted':
        this.threads = this.threads.filter(t => t.thread.id !== message.threadId);
        if (this.currentId === message.threadId) this.open(this.listed[0]?.thread.id ?? '');
        return;
      case 'tool_call':
        void this.executeToolCall(message.callId, message.tool, message.args, message.documentId);
        return;
      case 'error':
        // The sign-in just asked for could not start: its row says so, and offers it again.
        if (this.loginAsked && this.setup.authFlow) {
          this.loginAsked = null;
          this.setup = { ...this.setup, authFlow: { ...this.setup.authFlow, status: 'failed', error: message.error } };
        } else this.lastError = message.error;
        this.settleAck(message.requestId, message.error);
        return;
    }
  }

  private async executeToolCall(callId: string, tool: string, args: Record<string, unknown>, boundDocumentId?: string) {
    try {
      const result = await runIronTool(tool, args, boundDocumentId);
      this.post({ type: 'tool_result', callId, ok: true, result });
    } catch (error) {
      this.post({ type: 'tool_result', callId, ok: false, error: error instanceof Error ? error.message : String(error) });
    }
  }

  private post(message: ClientMessage): boolean {
    if (this.socket?.readyState !== WebSocket.OPEN) { this.lastError = 'The agent host is not connected.'; return false; }
    this.lastError = '';
    this.socket.send(JSON.stringify(message));
    return true;
  }

  private postWithAck(build: (requestId: string) => ClientMessage, timeoutMs = 20_000): Promise<void> {
    if (this.socket?.readyState !== WebSocket.OPEN) {
      const err = new Error('The agent host is not connected.');
      this.lastError = err.message;
      return Promise.reject(err);
    }
    const requestId = crypto.randomUUID();
    return new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pendingAcks.delete(requestId);
        reject(new Error('Request timed out waiting for the agent host.'));
      }, timeoutMs);
      this.pendingAcks.set(requestId, { resolve, reject, timer });
      this.post(build(requestId));
    });
  }

  open(id: string) {
    this.currentId = id;
    try { localStorage.setItem(LAST_THREAD, id); } catch { /* storage may be blocked */ }
  }

  /** A new thread with the chosen (or last) provider, folder and mode (full access first), on `model` or the provider's configured default. */
  create(provider?: ProviderId, chosenModel?: string): string {
    const id = crypto.randomUUID();
    const prior = this.current?.thread;
    const runnable = this.providers.filter(p => p.runtimeSupported !== false);
    const chosen: ProviderId = provider ?? prior?.provider ?? runnable.find(p => p.installed)?.id ?? 'claude';
    const configuredModel = this.providers.find(p => p.id === chosen)?.config?.defaultModel;
    const model = (chosenModel ?? configuredModel) || undefined;
    const cwd = prior?.cwd ?? this.home;
    const mode = prior?.mode ?? 'full-access';
    const documentId = currentDocumentId();
    const now = Date.now();
    // Optimistically insert so rapid create -> send/configure never spawns a second orphaned thread.
    this.threads.push({
      thread: { id, provider: chosen, cwd, mode, model, ...(documentId ? { documentId } : {}), title: 'New chat', createdAt: now, updatedAt: now, status: 'idle' },
      turns: [],
      items: [],
    });
    this.open(id);
    this.post({ type: 'create', thread: { id, provider: chosen, cwd, mode, model, ...(documentId ? { documentId } : {}) } });
    return id;
  }

  /** Whether the message went to the host. */
  send(text: string, provider?: ProviderId): boolean {
    if (this.connection.status !== 'connected') { this.lastError = 'The agent host is not connected.'; return false; }
    const id = this.current ? this.currentId : this.create(provider);
    const documentId = currentDocumentId();
    return this.post({ type: 'send', threadId: id, text, ...(documentId ? { documentId } : {}) });
  }

  interrupt() { if (this.currentId) this.post({ type: 'interrupt', threadId: this.currentId }); }
  respond(requestId: string, response: RequestResponse) { this.post({ type: 'respond', threadId: this.currentId, requestId, response }); }
  configure(change: { mode?: PermissionMode; cwd?: string; model?: string }) { if (this.currentId) this.post({ type: 'configure', threadId: this.currentId, ...change }); }
  dismissError() { this.lastError = ''; }
  remove(id: string) { this.post({ type: 'delete', threadId: id }); }
  probeProviders(provider?: ProviderId): Promise<void> {
    return this.postWithAck(requestId => ({ type: 'probe_providers', provider, requestId })).catch(() => {});
  }
  saveProvider(provider: ProviderId, config: ProviderConfig): Promise<void> {
    return this.postWithAck(requestId => ({ type: 'save_provider', provider, config, requestId }));
  }
  /** Another account on a CLI (its own config folder), or any other instance. */
  createProvider(id: ProviderId, driver: ProviderDriver, config: ProviderConfig): Promise<void> {
    return this.postWithAck(requestId => ({ type: 'create_provider', id, driver, config, requestId }));
  }
  deleteProvider(provider: ProviderId): Promise<void> {
    return this.postWithAck(requestId => ({ type: 'delete_provider', provider, requestId }));
  }
  fetchAcpRegistry(refresh = false): Promise<void> {
    return this.postWithAck(requestId => ({ type: 'fetch_acp_registry', refresh, requestId }), 40_000);
  }
  /** Downloads can be large: wait up to ten minutes. */
  installAcpAgent(agentId: string): Promise<void> {
    return this.postWithAck(requestId => ({ type: 'install_acp_registry_agent', agentId, requestId }), 600_000);
  }
  /** A sign-in was asked for and the host has not answered yet. */
  private loginAsked: ProviderId | null = null;
  startLogin(provider: ProviderId, methodId: string) {
    // Starting from the press, not from the host's answer, so nothing reads the last sign-in's end as this one's.
    if (!this.post({ type: 'start_login', provider, methodId })) return;
    this.setup = { ...this.setup, authFlow: { provider, methodId, status: 'starting' } };
    this.loginAsked = provider;
  }
  submitLogin(provider: ProviderId, value: string) { this.post({ type: 'submit_login', provider, value }); }
  cancelLogin(provider: ProviderId) { this.post({ type: 'cancel_login', provider }); }
  logoutProvider(provider: ProviderId) { this.post({ type: 'logout_provider', provider }); }
  installProvider(provider: ProviderId) { this.post({ type: 'install_provider', provider }); }
  cancelInstall(provider: ProviderId) { this.post({ type: 'cancel_install', provider }); }
  dismissWelcome(done = true) {
    this.setup = { ...this.setup, welcomeDone: done };
    this.post({ type: 'dismiss_welcome', done });
  }

  running(snapshot = this.current): boolean {
    return !!snapshot?.turns.some(turn => turn.status === 'running');
  }
}

let client: AgentClient | null = null;
/** The window's one client, made when an agent panel first shows (or at app boot). */
export function agentClient(): AgentClient {
  return client ??= new AgentClient();
}

/** Run an `iron` MCP tool call against this window's document SDK (NA-2). */
async function runIronTool(tool: string, args: Record<string, unknown>, boundDocumentId?: string): Promise<unknown> {
  const iron = (window as any).__iron;
  const code = iron?.code;
  if (!code) throw new Error('Iron document engine is not ready yet.');
  const openDocId = currentDocumentId();
  const assertBoundOpen = () => {
    if (boundDocumentId && openDocId !== boundDocumentId) {
      throw new Error(`The document bound to this chat (${boundDocumentId}) is not currently open in this window.`);
    }
  };
  switch (tool) {
    case 'iron_run': {
      const script = typeof args.script === 'string' ? args.script : '';
      const targetDoc = typeof args.document === 'string' ? args.document.trim() : '';
      if (targetDoc) {
        if (!openDocId || openDocId !== targetDoc) {
          return await iron.runInDocument(targetDoc, script);
        }
      } else {
        assertBoundOpen();
      }
      return await code.run(script);
    }
    case 'iron_capture': {
      assertBoundOpen();
      let composition = typeof args.composition === 'string' ? args.composition.trim() : '';
      if (!composition) {
        const idx = await code.index();
        composition = idx?.compositions?.[0]?.id ?? idx?.compositions?.[0]?.name ?? '';
      }
      if (!composition) throw new Error('No composition found in the document to capture.');
      const opts: Record<string, unknown> = {};
      if (Array.isArray(args.region) && args.region.length === 4) opts.region = args.region;
      if (typeof args.density === 'number' && Number.isFinite(args.density)) opts.density = args.density;
      if (typeof args.panel === 'string' && args.panel.trim()) opts.panel = args.panel.trim();
      return await code.capture(composition, Object.keys(opts).length ? opts : undefined);
    }
    case 'iron_help': {
      if (typeof args.name === 'string' && args.name.trim()) return code.describe(args.name.trim());
      if (typeof args.query === 'string' && args.query.trim()) {
        const matches: string[] = code.search(args.query.trim());
        if (!matches.length) return `No SDK entries match "${args.query}".`;
        if (matches.length <= 5) return matches.map(m => `// ${m}\n${code.describe(m)}`).join('\n\n');
        return { matches, hint: 'Call iron_help({ name }) for any symbol signature.' };
      }
      if (typeof args.examples === 'string') return code.examples(args.examples).join('\n\n');
      return { overview: code.help(), capabilities: code.capabilities() };
    }
    case 'iron_undo':
      assertBoundOpen();
      return await code.undo();
    default:
      throw new Error(`Unknown Iron tool: ${tool}`);
  }
}

export type { Item };
