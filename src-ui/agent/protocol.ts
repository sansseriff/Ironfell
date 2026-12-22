/**
 * The wire between Iron's agent panel and the agent host (`src-agent/`), the
 * Bun sidecar that runs CLI agents natively (plans/specs/native-agents.md).
 * One WebSocket per window; the host is the owner of threads, turns and items,
 * and the panel renders what it is sent. Items are upserted by id; `delta`
 * appends streamed text to an item the panel already has.
 */

export type BuiltinDriver = 'claude' | 'codex' | 'antigravity';
export type ProviderDriver = BuiltinDriver | 'acp-registry';
/** Provider instance identifier: built-ins use 'claude' | 'codex' | 'antigravity';
 *  additional accounts and ACP Registry agents use slug IDs (e.g. 'claude-work', 'acp-gemini-cli'). */
export type ProviderId = string;

/** The provider's own permission modes, never emulated (§4). */
export type PermissionMode = 'full-access' | 'auto-edit' | 'supervised';

export const PERMISSION_MODES: { value: PermissionMode; label: string; hint: string }[] = [
  { value: 'full-access', label: 'Full access', hint: 'Runs commands and edits files without asking' },
  { value: 'auto-edit', label: 'Auto-edit', hint: 'Edits files; asks before commands' },
  { value: 'supervised', label: 'Supervised', hint: 'Asks before edits and commands' },
];

export interface ThreadInfo {
  id: string;
  provider: ProviderId;
  /** The folder the agent works in. */
  cwd: string;
  mode: PermissionMode;
  model?: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  /** `starting` while a session opens; `phase` names the step when the provider says. */
  status: 'idle' | 'starting' | 'running' | 'error';
  phase?: string;
  error?: string;
  /** The provider's session id, for resuming after the process ends. */
  sessionId?: string;
  /** The Iron document (scope) id this thread is bound to, if any. */
  documentId?: string;
}

export interface Turn {
  id: string;
  status: 'running' | 'completed' | 'interrupted' | 'failed';
  startedAt: number;
  endedAt?: number;
  error?: string;
  /** `usage_limit` when the provider refused for quota (§6). */
  reason?: 'usage_limit';
  costUsd?: number;
}

export interface Question {
  /** Stable provider-supplied question id when available (e.g. Codex requestUserInput). */
  id?: string;
  question: string;
  header?: string;
  options: { label: string; description?: string }[];
  multiSelect?: boolean;
}

export type RequestBody =
  | { type: 'approval'; tool: string; input: unknown; reason?: string; canRemember: boolean }
  | { type: 'question'; questions: Question[] };

export type Item =
  | { kind: 'user'; id: string; turnId: string; text: string }
  | { kind: 'assistant'; id: string; turnId: string; text: string; parentId?: string }
  | { kind: 'reasoning'; id: string; turnId: string; text: string; parentId?: string }
  | { kind: 'tool'; id: string; turnId: string; name: string; input: unknown; status: 'running' | 'completed' | 'failed'; output?: string; parentId?: string }
  | { kind: 'request'; id: string; turnId: string; body: RequestBody; status: 'pending' | 'resolved' | 'cancelled'; answer?: string }
  | { kind: 'card'; id: string; turnId: string; title?: string; markdown: string }
  | { kind: 'html'; id: string; turnId: string; attachmentId: string; title?: string; html: string; height?: number }
  | { kind: 'notice'; id: string; turnId: string; level: 'info' | 'error'; text: string };

export interface ThreadSnapshot { thread: ThreadInfo; turns: Turn[]; items: Item[] }

export type CompatibilityStatus = 'supported' | 'graceful' | 'unsupported' | 'broken' | 'unknown';

export interface CompatibilityAdvisory {
  status: CompatibilityStatus;
  message?: string;
  recommendedRange?: string;
}

export interface ProviderAuthMethod {
  id: string;
  name: string;
  description?: string;
  kind: 'browser' | 'deviceCode' | 'apiKey';
}

export interface ProviderModel {
  slug: string;
  name: string;
}

export type AcpRegistryDistributionKind = 'binary' | 'npx' | 'uvx';

export interface ProviderConfig {
  driver?: ProviderDriver;
  label?: string;
  binaryPath?: string;
  args?: string[];
  env?: Record<string, string>;
  configDir?: string;
  defaultModel?: string;
  enabled?: boolean;
  registryAgentId?: string;
  registryVersion?: string;
  registryDistribution?: AcpRegistryDistributionKind;
}

export interface ProviderStatus {
  id: ProviderId;
  driver: ProviderDriver;
  builtin?: boolean;
  label: string;
  installed: boolean;
  /** The host has just started and has not asked this agent about itself yet. */
  checking?: boolean;
  /** Whether Iron's chat runtime currently drives this provider. */
  runtimeSupported?: boolean;
  version?: string;
  path?: string;
  isShim?: boolean;
  compatibility?: CompatibilityAdvisory;
  auth?: {
    status: 'signed-in' | 'signed-out' | 'unknown';
    detail?: string;
    methods: ProviderAuthMethod[];
  };
  models?: ProviderModel[];
  installCommand?: string;
  registryAgentId?: string;
  config?: ProviderConfig;
  error?: string;
}

export interface AcpRegistryDistributionSummary {
  kind: AcpRegistryDistributionKind;
  packageSpec?: string;
  archive?: string;
  sha256?: string;
}

export interface AcpRegistryEntry {
  id: string;
  name: string;
  version: string;
  description: string;
  website?: string;
  repository?: string;
  distributions: AcpRegistryDistributionSummary[];
  installedInstanceId?: string;
}

export interface AuthFlowState {
  provider: ProviderId;
  methodId: string;
  status: 'starting' | 'waiting' | 'verifying' | 'completed' | 'failed' | 'cancelled';
  url?: string;
  userCode?: string;
  acceptsCode?: boolean;
  acceptsApiKey?: boolean;
  message?: string;
  error?: string;
}

export interface InstallJobState {
  provider: ProviderId;
  command: string;
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  output: string;
  error?: string;
}

export interface SetupState {
  welcomeDone: boolean;
  authFlow: AuthFlowState | null;
  installJob: InstallJobState | null;
}

export type RequestResponse =
  | { decision: 'allow' | 'allow-session' | 'deny' }
  | { answers: Record<string, string> };

/** Panel → host. */
export type ClientMessage =
  | { type: 'create'; thread: { id: string; provider: ProviderId; cwd: string; mode: PermissionMode; model?: string; documentId?: string } }
  | { type: 'send'; threadId: string; text: string; documentId?: string }
  | { type: 'interrupt'; threadId: string }
  | { type: 'respond'; threadId: string; requestId: string; response: RequestResponse }
  | { type: 'configure'; threadId: string; mode?: PermissionMode; model?: string; cwd?: string }
  | { type: 'delete'; threadId: string }
  | { type: 'window_state'; documentId?: string }
  | { type: 'tool_result'; callId: string; ok: boolean; result?: unknown; error?: string }
  | { type: 'probe_providers'; provider?: ProviderId; requestId?: string }
  | { type: 'save_provider'; provider: ProviderId; config: ProviderConfig; requestId?: string }
  | { type: 'create_provider'; id: ProviderId; driver: ProviderDriver; config: ProviderConfig; requestId?: string }
  | { type: 'delete_provider'; provider: ProviderId; requestId?: string }
  | { type: 'fetch_acp_registry'; refresh?: boolean; query?: string; requestId?: string }
  | { type: 'install_acp_registry_agent'; agentId: string; instanceId?: string; label?: string; preference?: 'auto' | AcpRegistryDistributionKind; requestId?: string }
  | { type: 'start_login'; provider: ProviderId; methodId: string }
  | { type: 'submit_login'; provider: ProviderId; value: string }
  | { type: 'cancel_login'; provider: ProviderId }
  | { type: 'logout_provider'; provider: ProviderId }
  | { type: 'install_provider'; provider: ProviderId }
  | { type: 'cancel_install'; provider: ProviderId }
  | { type: 'dismiss_welcome'; done?: boolean };

/** Host → panel. */
export type HostMessage =
  | { type: 'hello'; threads: ThreadSnapshot[]; providers: ProviderStatus[]; home: string; setup: SetupState }
  | { type: 'providers'; providers: ProviderStatus[]; requestId?: string }
  | { type: 'acp_registry'; version: string; agents: AcpRegistryEntry[]; requestId?: string }
  | { type: 'acp_install'; agentId: string; status: 'running' | 'completed' | 'failed'; output: string; instanceId?: ProviderId; error?: string }
  | { type: 'setup'; setup: SetupState }
  | { type: 'thread'; thread: ThreadInfo }
  | { type: 'turn'; threadId: string; turn: Turn }
  | { type: 'item'; threadId: string; item: Item }
  | { type: 'delta'; threadId: string; itemId: string; text: string }
  | { type: 'deleted'; threadId: string }
  | { type: 'tool_call'; callId: string; threadId: string; documentId?: string; tool: string; args: Record<string, unknown> }
  | { type: 'error'; error: string; requestId?: string };

/** The WebSocket subprotocol; the token rides as a second protocol entry
 *  because a browser WebSocket cannot send an Authorization header. */
export const AGENT_PROTOCOL = 'iron-agent.v1';
