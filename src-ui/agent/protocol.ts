/**
 * The wire between Iron's agent panel and the agent host (`src-agent/`), the
 * Bun sidecar that runs CLI agents natively (plans/specs/native-agents.md).
 * One WebSocket per window; the host is the owner of threads, turns and items,
 * and the panel renders what it is sent. Items are upserted by id; `delta`
 * appends streamed text to an item the panel already has.
 */

export type ProviderId = 'claude' | 'codex';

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

export interface ProviderStatus {
  id: ProviderId;
  label: string;
  installed: boolean;
  version?: string;
  path?: string;
  error?: string;
}

export type RequestResponse =
  | { decision: 'allow' | 'allow-session' | 'deny' }
  | { answers: Record<string, string> };

/** Panel → host. */
export type ClientMessage =
  | { type: 'create'; thread: { id: string; provider: ProviderId; cwd: string; mode: PermissionMode; model?: string } }
  | { type: 'send'; threadId: string; text: string }
  | { type: 'interrupt'; threadId: string }
  | { type: 'respond'; threadId: string; requestId: string; response: RequestResponse }
  | { type: 'configure'; threadId: string; mode?: PermissionMode; model?: string; cwd?: string }
  | { type: 'delete'; threadId: string }
  | { type: 'tool_result'; callId: string; ok: boolean; result?: unknown; error?: string };

/** Host → panel. */
export type HostMessage =
  | { type: 'hello'; threads: ThreadSnapshot[]; providers: ProviderStatus[]; home: string }
  | { type: 'thread'; thread: ThreadInfo }
  | { type: 'turn'; threadId: string; turn: Turn }
  | { type: 'item'; threadId: string; item: Item }
  | { type: 'delta'; threadId: string; itemId: string; text: string }
  | { type: 'deleted'; threadId: string }
  | { type: 'tool_call'; callId: string; threadId: string; tool: string; args: Record<string, unknown> }
  | { type: 'error'; error: string };

/** The WebSocket subprotocol; the token rides as a second protocol entry
 *  because a browser WebSocket cannot send an Authorization header. */
export const AGENT_PROTOCOL = 'iron-agent.v1';
