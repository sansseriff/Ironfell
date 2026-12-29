/**
 * The agent's source workspace (mission M2, AF-48 step 2): code model and component
 * kernel sources as bounded, numbered reads, searches and guarded edits.
 *
 * The document owns every source; nothing here keeps a copy. A read reports each
 * source's revision (`sourceRev`), and an edit that carries it (`tx.editModel(id, old,
 * new, { rev })`, `tx.setCodeModel(id, { source, rev })`) is refused as a batch by the
 * Rust planner (`edit::plan_intents`, `sourceRev`) when a person or another script
 * changed that source since. These helpers are pure: `code-tools.ts` supplies the
 * sources it read and binds them to one installed document.
 */

/** Numbered lines one read returns at most. */
export const MAX_READ_LINES = 200;
/** Characters of one line a read or match shows. */
export const MAX_LINE_CHARS = 400;
export const DEFAULT_MATCHES = 50;
export const MAX_MATCHES = 200;
export const MAX_CONTEXT = 5;

const utf8 = new TextEncoder();

/** A source's revision: UTF-8 length in base 36, then 32-bit FNV-1a in hex. Rust's
 *  `edit::source_rev` computes the same, so the planner can check it atomically. */
export function sourceRev(source: string): string {
  const bytes = utf8.encode(source);
  let hash = 0x811c9dc5;
  for (const b of bytes) hash = Math.imul(hash ^ b, 0x01000193) >>> 0;
  return `${bytes.length.toString(36)}-${hash.toString(16).padStart(8, '0')}`;
}

/** Who owns a source, and so what editing it changes. */
export type SourceOwner =
  | { kind: 'page'; composition: string | null }
  /** A component kernel: editing it changes every placed instance of `definition`.
   *  `imported` (std:…) definitions are read-only: tx.fork(definition, name) first. */
  | { kind: 'definition'; definition: string; name: string; imported?: string };

export interface SourceFile {
  id: string;
  name: string;
  kind: 'model' | 'feed' | 'kernel' | 'module';
  owner: SourceOwner;
  editable: boolean;
  /** Why it is not editable, and what to do instead. */
  why?: string;
  lines: number;
  bytes: number;
  rev: string;
  status?: string;
  error?: string;
}

/** One source as read from the document. */
export interface SourceEntry extends Omit<SourceFile, 'lines' | 'bytes' | 'rev'> { source: string }

export function describe(entry: SourceEntry): SourceFile {
  const { source, ...rest } = entry;
  return { ...rest, lines: source.split('\n').length, bytes: utf8.encode(source).length, rev: sourceRev(source) };
}

const clip = (text: string, max = MAX_LINE_CHARS) => (text.length > max ? `${text.slice(0, max)}…` : text);

/** Lines `from`..`to` (1-based, inclusive) numbered as `  12 | text`, `mark` flagged with `>`. */
export function numbered(lines: string[], from: number, to: number, mark?: Set<number>): string {
  const width = String(to).length;
  const out: string[] = [];
  for (let n = from; n <= to; n++) out.push(`${mark?.has(n) ? '>' : ' '}${String(n).padStart(width)} | ${clip(lines[n - 1] ?? '')}`);
  return out.join('\n');
}

export interface ReadRange { from?: number; to?: number; around?: number }

/** A bounded numbered read: `from`/`to`, or `around` a line (±20); the first 200 lines by default. */
export function readLines(source: string, range: ReadRange = {}) {
  const lines = source.split('\n');
  const total = lines.length;
  const int = (v: unknown, name: string) => {
    if (v === undefined) return undefined;
    if (typeof v !== 'number' || !Number.isFinite(v)) throw new Error(`source.read: ${name} must be a line number`);
    return Math.floor(v);
  };
  const around = int(range.around, 'around');
  let from = int(range.from, 'from') ?? (around !== undefined ? around - 20 : 1);
  let to = int(range.to, 'to') ?? (around !== undefined ? around + 20 : from + MAX_READ_LINES - 1);
  from = Math.max(1, from);
  to = Math.min(total, to, from + MAX_READ_LINES - 1);
  const text = from > to ? `(the source has ${total} lines)` : numbered(lines, from, to, around !== undefined ? new Set([around]) : undefined);
  return { lines: total, from, to: Math.max(from - 1, to), ...(to < total || from > 1 ? { more: true } : {}), text };
}

export interface SearchOptions { ids?: string[]; context?: number; limit?: number }
export interface SourceMatch {
  id: string;
  name: string;
  rev: string;
  line: number;
  column: number;
  /** What matched (clipped). */
  match: string;
  /** The matched line with `context` lines either side, numbered, the match marked `>`. */
  text: string;
}

/** Literal (string, case-sensitive) or RegExp matches across sources, at most `limit`, in order. */
export function search(entries: SourceEntry[], pattern: string | RegExp, o: SearchOptions = {}) {
  if (typeof pattern === 'string' ? !pattern : !(pattern instanceof RegExp)) throw new Error('source.search: pass a non-empty string or a RegExp');
  if (!Number.isFinite(o.limit ?? DEFAULT_MATCHES) || !Number.isFinite(o.context ?? 1)) {
    throw new Error('source.search: limit and context must be finite numbers');
  }
  const context = Math.max(0, Math.min(MAX_CONTEXT, Math.floor(o.context ?? 1)));
  const limit = Math.max(1, Math.min(MAX_MATCHES, Math.floor(o.limit ?? DEFAULT_MATCHES)));
  const only = o.ids ? new Set(o.ids) : null;
  const matches: SourceMatch[] = [];
  let total = 0;
  for (const entry of entries) {
    if (only && !only.has(entry.id)) continue;
    const lines = entry.source.split('\n');
    const rev = sourceRev(entry.source);
    lines.forEach((line, i) => {
      const record = (at: number, text: string) => {
        total++;
        if (matches.length >= limit) return;
        const n = i + 1;
        const from = Math.max(1, n - context), to = Math.min(lines.length, n + context);
        matches.push({ id: entry.id, name: entry.name, rev, line: n, column: at + 1, match: clip(text, 120), text: numbered(lines, from, to, new Set([n])) });
      };
      if (typeof pattern === 'string') {
        for (let at = line.indexOf(pattern); at >= 0; at = line.indexOf(pattern, at + pattern.length)) record(at, pattern);
      } else {
        const re = new RegExp(pattern.source, pattern.flags.includes('g') ? pattern.flags : `${pattern.flags}g`);
        for (const m of line.matchAll(re)) {
          record(m.index ?? 0, m[0]);
          if (!m[0]) break;
        }
      }
    });
  }
  return { total, truncated: total > matches.length, matches };
}

/** One source edit a transaction holds, as `Tx` records it. */
export type PendingEdit =
  | { kind: 'edit'; id: string; old: string; new: string; rev?: string; call: string }
  | { kind: 'replace'; id: string; source: string; rev?: string; call: string };

export interface SourceDiff { id: string; name: string; rev: string; diff: string }

const lineAt = (text: string, offset: number) => text.slice(0, offset).split('\n').length;

/** Hunk lines for one edit, clipped. */
function hunk(line: number, old: string, replacement: string): string[] {
  const side = (text: string, sign: string) => {
    const lines = text ? text.split('\n') : [];
    return [...lines.slice(0, 12).map((l) => `${sign} ${clip(l, 200)}`), ...(lines.length > 12 ? [`${sign} … ${lines.length - 12} more`] : [])];
  };
  return [`@@ line ${line}`, ...side(old, '-'), ...side(replacement, '+')];
}

/**
 * Apply a transaction's source edits to the sources it will change, as the planner
 * will: each `edit` matches exactly once in the text left by the ones before it.
 * Returns each changed source's compact diff, or every problem with its line.
 */
export function checkEdits(edits: PendingEdit[], entries: Map<string, SourceEntry>): { diffs: SourceDiff[] } | { errors: string[] } {
  const errors: string[] = [];
  const texts = new Map<string, string>();
  const hunks = new Map<string, string[]>();
  for (const e of edits) {
    const entry = entries.get(e.id);
    const where = `${e.call}`;
    if (!entry) { errors.push(`${where}: ${e.id} is not a code model with a literal source (iron.source.list() lists them)`); continue; }
    if (!entry.editable) { errors.push(`${where}: ${entry.why ?? `${e.id} is not editable`}`); continue; }
    if (e.rev !== undefined && e.rev !== sourceRev(entry.source)) {
      errors.push(`${where}: ${e.id} changed since it was read (rev ${e.rev}, now ${sourceRev(entry.source)}): reread it with iron.source.read and rebuild the edit`);
      continue;
    }
    const text = texts.get(e.id) ?? entry.source;
    const lines = hunks.get(e.id) ?? [];
    if (e.kind === 'replace') {
      texts.set(e.id, e.source);
      hunks.set(e.id, [...lines, `@@ replaced: ${text.split('\n').length} → ${e.source.split('\n').length} lines`]);
      continue;
    }
    if (!e.old || e.old === e.new) { errors.push(`${where}: \`old\` must be non-empty and differ from the replacement`); continue; }
    const first = text.indexOf(e.old);
    if (first < 0) {
      const head = e.old.split('\n')[0].trim();
      const near = head ? text.split('\n').findIndex((l) => l.includes(head)) : -1;
      errors.push(`${where}: \`old\` not found in ${e.id}${near >= 0 ? ` (its first line appears at line ${near + 1}; the rest differs)` : ''}: reread with iron.source.read`);
      continue;
    }
    const second = text.indexOf(e.old, first + 1);
    if (second >= 0) { errors.push(`${where}: \`old\` matches ${e.id} more than once (lines ${lineAt(text, first)} and ${lineAt(text, second)}): include more context`); continue; }
    const after = text.slice(0, first) + e.new + text.slice(first + e.old.length);
    // Whole lines either side, so the diff reads as the source does.
    const start = first === 0 ? 0 : text.lastIndexOf('\n', first - 1) + 1;
    const stop = (at: number, t: string) => { const n = t.indexOf('\n', at); return n < 0 ? t.length : n; };
    const end = stop(first + e.old.length, text);
    texts.set(e.id, after);
    hunks.set(e.id, [...lines, ...hunk(lineAt(text, first), text.slice(start, end), after.slice(start, stop(first + e.new.length, after)))]);
  }
  if (errors.length) return { errors };
  return {
    diffs: [...hunks].map(([id, lines]) => {
      const entry = entries.get(id)!;
      return { id, name: entry.name, rev: sourceRev(texts.get(id)!), diff: lines.join('\n') };
    }),
  };
}
