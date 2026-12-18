/**
 * Failed-build drafts for `iron_run` (mission M2, AF-48 step 1).
 *
 * A failed run keeps its TypeScript source as a draft, scoped to the MCP session
 * (thread + provider session) and to the document it targeted, resolved when the
 * draft is made. The agent patches it with small guarded edits and retries it
 * explicitly instead of resending the script.
 *
 * Replay safety: every native `iron_run` script runs wrapped in a ledger that
 * records each `tx.commit` (and any `iron.undo`) the script reaches. A retry of
 * a draft whose last attempt committed, or may have committed, is refused unless
 * the caller passes `confirmReplay`. Anything the host cannot prove (a relay
 * timeout, an abort, a lost ledger) counts as "may have committed".
 *
 * Peer safety: the ledger also records the installation and last version each attempt wrote or began
 * at. A retry first checks the document is still at that version, before any of
 * the script runs, so a person's or another script's edit made after the agent
 * inspected the failure is never silently built over: the retry is refused until
 * the caller rereads and passes `acceptChanges`. Source edits inside the script
 * stay guarded per source by `rev` (iron.source, `sourceRev`).
 */
import { randomUUID } from 'node:crypto';
import { transpileScript } from './iron-tools';

export const MAX_DRAFT_BYTES = 512 * 1024;
export const MAX_DRAFTS_PER_SESSION = 8;
export const MAX_DRAFTS = 64;
export const MAX_EDITS = 16;
export const MAX_EDIT_BYTES = 32 * 1024;
export const MAX_SHOW_LINES = 80;

/** Where a draft's last attempt failed. */
export type DraftFailure =
  | 'parse'     // TypeScript did not parse on the host; nothing ran.
  | 'runtime'   // The script threw (or Iron returned ok:false).
  | 'rejected'  // The script finished but returned `{ ok: false, ... }` (e.g. a rejected commit).
  | 'relay';    // The call to Iron failed (timeout, abort, window missing); whether it ran is unknown.

/** Whether the last attempt left anything in the document. */
export type DraftCommitted = 'none' | 'some' | 'unknown';

export interface LedgerEntry {
  label: string;
  state: 'pending' | 'committed' | 'rejected' | 'unknown';
  version?: number;
}

export interface Draft {
  id: string;
  threadId: string;
  sessionId: string;
  /** The stored document (scope) id every retry targets; null when none was known. */
  document: string | null;
  source: string;
  revision: number;
  attempts: number;
  failure: DraftFailure;
  committed: DraftCommitted;
  /** Commits (and undos) the last attempt reached, in order. */
  commits: LedgerEntry[];
  /** The document version the last attempt that reached Iron ended at; null when unknown. */
  seen: number | null;
  instance: string | null;
  error: string;
  at?: { line: number; column: number };
  running: boolean;
  touched: number;
}

const LEDGER_MARK = '\u0000iron-draft-ledger:';

/** What one attempt reports through its ledger line. */
export interface LedgerMark {
  entries: LedgerEntry[];
  instance: string | null;
  /** Run start and last successful commit. Never adopt a peer edit as our own. */
  start: number | null;
  end: number | null;
  /** The retry was refused before the script ran: the document was not at `expect`. */
  stale?: boolean;
}

/**
 * Wrap transpiled script JS so its commits are recorded and reported in the
 * logs, whether it returns or throws. Appended after transpiling, so parse
 * locations stay those of the person's source. With `expect`, nothing in the
 * script runs unless the document is still at that version.
 */
export function withLedger(js: string, expect: number | null = null, instance: string | null = null, retry = false): string {
  return `const __draftIron = iron; const __draftLedger = [];
const __draftAt = { start: null, end: null, instance: null };
iron = Object.assign({}, __draftIron, {
  async tx(...args) {
    const t = await __draftIron.tx(...args);
    const commit = t.commit.bind(t);
    t.commit = async (...cargs) => {
      const entry = { label: String(cargs[0] ?? 'agent script'), state: 'pending' };
      __draftLedger.push(entry);
      try {
        // Protect property writes too if a peer edits between retry and commit.
        if (${retry} && cargs[1] == null) cargs[1] = __draftAt.end;
        const r = await commit(...cargs);
        entry.state = r && r.ok === false ? 'rejected' : 'committed';
        if (r && typeof r.version === 'number') entry.version = r.version;
        if (entry.state === 'committed' && entry.version !== undefined) __draftAt.end = entry.version;
        return r;
      } catch (e) { entry.state = 'unknown'; throw e; }
    };
    return t;
  },
  async undo(...args) { __draftLedger.push({ label: 'iron.undo()', state: 'unknown' }); return __draftIron.undo(...args); },
});
try {
const __draftIdentity = await __draftIron.runIdentity();
__draftAt.start = __draftAt.end = __draftIdentity.version;
__draftAt.instance = __draftIdentity.instance;
if ((${JSON.stringify(instance)} !== null && __draftAt.instance !== ${JSON.stringify(instance)}) ||
    (${JSON.stringify(expect)} !== null && __draftAt.start !== ${JSON.stringify(expect)})) {
  __draftAt.stale = true;
  throw new Error('DraftStale: the document changed since the last attempt (version ${expect} → ' + __draftAt.start + '); nothing ran');
}
${js}
} finally {
  __draftIron.log(${JSON.stringify(LEDGER_MARK)} + JSON.stringify({ entries: __draftLedger, ...__draftAt }));
}`;
}

/** Remove the ledger line from a run result's logs, returning it (undefined when absent). */
export function takeLedger(result: unknown): LedgerMark | undefined {
  if (!result || typeof result !== 'object' || !Array.isArray((result as { logs?: unknown }).logs)) return undefined;
  const r = result as { logs: unknown[] };
  let ledger: LedgerMark | undefined;
  r.logs = r.logs.filter(line => {
    if (typeof line !== 'string' || !line.startsWith(LEDGER_MARK)) return true;
    try { ledger = JSON.parse(line.slice(LEDGER_MARK.length)); } catch { ledger = undefined; }
    return false;
  });
  return ledger;
}

export function committedOf(ledger: LedgerEntry[] | undefined): DraftCommitted {
  if (!ledger) return 'unknown';
  if (ledger.some(e => e.state === 'pending' || e.state === 'unknown')) return 'unknown';
  return ledger.some(e => e.state === 'committed') ? 'some' : 'none';
}

/** Transpile, returning JS or a parse diagnostic at the source's own line and column. */
export function compile(source: string): { js: string } | { error: string; at?: { line: number; column: number } } {
  try {
    return { js: transpileScript(source) };
  } catch (error) {
    const e = error as { message?: string; position?: { line?: number; column?: number } };
    const pos = e?.position;
    // transpileScript wraps the source in one leading line.
    const at = pos && typeof pos.line === 'number'
      ? { line: Math.max(1, pos.line - 1), column: typeof pos.column === 'number' ? pos.column : 0 }
      : undefined;
    return { error: `TypeScript did not parse: ${e?.message ?? String(error)}`, ...(at ? { at } : {}) };
  }
}

/** Up to `count` numbered lines around `line` (1-based), marking it. */
export function excerpt(source: string, line: number, radius = 2): string {
  const lines = source.split('\n');
  const from = Math.max(1, line - radius);
  const to = Math.min(lines.length, line + radius);
  const width = String(to).length;
  const out: string[] = [];
  for (let n = from; n <= to; n++) out.push(`${n === line ? '>' : ' '} ${String(n).padStart(width)} | ${clip(lines[n - 1] ?? '', 160)}`);
  return out.join('\n');
}

const clip = (text: string, max: number) => (text.length > max ? `${text.slice(0, max)}…` : text);

/** Which line of `source` holds character `offset` (1-based). */
const lineAt = (source: string, offset: number) => source.slice(0, offset).split('\n').length;

export interface DraftEdit { old: string; new: string }

/**
 * Apply exact-substring edits in order, each of which must match exactly once in
 * the text it is applied to. All or none: any missing, ambiguous or oversized
 * edit rejects the batch.
 */
export function applyEdits(source: string, edits: unknown): { source: string; diff: string } | { error: string } {
  if (!Array.isArray(edits) || !edits.length) return { error: '`edits` must be a non-empty array of { old, new }.' };
  if (edits.length > MAX_EDITS) return { error: `At most ${MAX_EDITS} edits per patch.` };
  let bytes = 0;
  let text = source;
  const diff: string[] = [];
  for (const [i, raw] of edits.entries()) {
    const edit = raw as Partial<DraftEdit> | null;
    if (!edit || typeof edit.old !== 'string' || typeof edit.new !== 'string') return { error: `Edit ${i + 1}: needs string \`old\` and \`new\`.` };
    if (!edit.old) return { error: `Edit ${i + 1}: \`old\` must not be empty.` };
    bytes += Buffer.byteLength(edit.old, 'utf8') + Buffer.byteLength(edit.new, 'utf8');
    if (bytes > MAX_EDIT_BYTES) return { error: `A patch may carry at most ${MAX_EDIT_BYTES} bytes of edit text; resend with iron_run for larger rewrites.` };
    const first = text.indexOf(edit.old);
    if (first < 0) return { error: `Edit ${i + 1}: \`old\` not found (no edit applied).` };
    const second = text.indexOf(edit.old, first + 1);
    if (second >= 0) {
      return { error: `Edit ${i + 1}: \`old\` matches more than once (lines ${lineAt(text, first)} and ${lineAt(text, second)}); include more context (no edit applied).` };
    }
    const line = lineAt(text, first);
    text = text.slice(0, first) + edit.new + text.slice(first + edit.old.length);
    const minus = edit.old.split('\n').map(l => `- ${clip(l, 160)}`);
    const plus = edit.new ? edit.new.split('\n').map(l => `+ ${clip(l, 160)}`) : [];
    diff.push(`@@ line ${line}`, ...minus.slice(0, 12), ...(minus.length > 12 ? [`- … ${minus.length - 12} more`] : []),
      ...plus.slice(0, 12), ...(plus.length > 12 ? [`+ … ${plus.length - 12} more`] : []));
  }
  if (Buffer.byteLength(text, 'utf8') > MAX_DRAFT_BYTES) return { error: `The patched draft would exceed ${MAX_DRAFT_BYTES} bytes.` };
  return { source: text, diff: diff.join('\n') };
}

export interface DraftScope { threadId: string; sessionId: string }

/** In-memory drafts, bounded per session and overall. */
export class DraftStore {
  private readonly drafts = new Map<string, Draft>();

  get(scope: DraftScope, id: string): Draft | undefined {
    const draft = this.drafts.get(id);
    // A handle from another thread or provider session is indistinguishable from a missing one.
    if (!draft || draft.threadId !== scope.threadId || draft.sessionId !== scope.sessionId) return undefined;
    return draft;
  }

  create(scope: DraftScope, init: Pick<Draft, 'document' | 'source'>): Draft {
    const draft: Draft = {
      id: `draft-${randomUUID()}`,
      threadId: scope.threadId,
      sessionId: scope.sessionId,
      document: init.document,
      source: init.source,
      revision: 1,
      attempts: 0,
      failure: 'runtime',
      committed: 'none',
      commits: [],
      seen: null,
      instance: null,
      error: '',
      running: false,
      touched: Date.now(),
    };
    this.drafts.set(draft.id, draft);
    this.evict(scope);
    return draft;
  }

  delete(id: string): void {
    this.drafts.delete(id);
  }

  /** Drop the oldest idle drafts beyond the per-session and global caps. */
  private evict(scope: DraftScope): void {
    const idle = [...this.drafts.values()].filter(d => !d.running).sort((a, b) => a.touched - b.touched);
    let mine = idle.filter(d => d.threadId === scope.threadId && d.sessionId === scope.sessionId).length;
    let total = this.drafts.size;
    for (const d of idle) {
      const ownSession = d.threadId === scope.threadId && d.sessionId === scope.sessionId;
      if (total <= MAX_DRAFTS && !(ownSession && mine > MAX_DRAFTS_PER_SESSION)) continue;
      this.drafts.delete(d.id);
      total--;
      if (ownSession) mine--;
    }
  }
}

/** The compact draft report returned with a failed run, a patch or `show`. */
export function report(draft: Draft): Record<string, unknown> {
  const replay = draft.committed !== 'none';
  const location = draft.at ? `line ${draft.at.line}, column ${draft.at.column}` : undefined;
  const next = !draft.document
    ? 'This draft has no known document, so it cannot be retried; resend with iron_run and an explicit `document`.'
    : replay
      ? (draft.committed === 'some'
          ? 'The last attempt already committed the changes listed in `commits`. Patch the draft so it does not repeat them, then retry with confirmReplay: true.'
          : 'The last attempt may have committed (Iron could not confirm). Check the document first (iron.humanDelta / iron.view), patch the draft so it does not repeat committed work, then retry with confirmReplay: true.')
      : 'Patch the draft with iron_draft { action: "patch", draft, revision, edits: [{ old, new }], retry: true } instead of resending the script.';
  return {
    draft: draft.id,
    revision: draft.revision,
    document: draft.document,
    attempts: draft.attempts,
    failure: draft.failure,
    committed: draft.committed,
    ...(draft.commits.length ? { commits: draft.commits } : {}),
    ...(draft.seen !== null ? { documentVersion: draft.seen } : {}),
    error: clip(draft.error, 600),
    ...(location ? { at: location, excerpt: excerpt(draft.source, draft.at!.line) } : {}),
    lines: draft.source.split('\n').length,
    next,
  };
}

/** Numbered lines `[from, to]` (1-based, inclusive), at most MAX_SHOW_LINES. */
export function show(draft: Draft, range: unknown): string {
  const lines = draft.source.split('\n');
  let from: number;
  let to: number;
  if (Array.isArray(range) && range.length === 2 && range.every(n => typeof n === 'number' && Number.isFinite(n))) {
    from = Math.max(1, Math.floor(range[0]));
    to = Math.min(lines.length, Math.floor(range[1]), from + MAX_SHOW_LINES - 1);
  } else {
    const centre = draft.at?.line ?? 1;
    from = Math.max(1, centre - 20);
    to = Math.min(lines.length, from + 39);
  }
  if (from > to) return `(the draft has ${lines.length} lines)`;
  const width = String(to).length;
  const out: string[] = [];
  for (let n = from; n <= to; n++) out.push(`${String(n).padStart(width)} | ${clip(lines[n - 1], 512)}`);
  return out.join('\n');
}
