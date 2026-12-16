/**
 * ACP client permission policy with symlink-safe workspace containment
 * (plans/specs/native-agents.md §3, NA-6).
 *
 * Ported from T3 Code's `packages/provider-acp/src/server/clientPolicy.ts`
 * (MIT License, Copyright (c) 2026 T3 Tools Inc.; see third-party-licenses/t3code.txt).
 */
import { lstatSync, realpathSync } from 'node:fs';
import { basename, dirname, isAbsolute, relative, resolve, sep } from 'node:path';
import type { PermissionMode } from '../../src-ui/agent/protocol';

export type AcpPermissionDisposition = 'allow' | 'ask' | 'deny';
export type AcpChangedPaths = readonly string[] | 'unknown';

const MAX_ACP_CHANGED_PATHS = 256;
const ACP_RAW_INPUT_PATH_KEYS = ['path', 'filePath', 'file_path'] as const;

export function unknownRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function resolvePermissionPath(filePath: string, cwd: string | null): string | undefined {
  if (!filePath.trim()) return undefined;
  if (isAbsolute(filePath)) return filePath;
  if (!cwd || !cwd.trim()) return undefined;
  return `${cwd}${cwd.endsWith(sep) ? '' : sep}${filePath}`;
}

function pathWithinRoot(target: string, root: string): boolean {
  const rel = relative(root, target);
  return rel === '' || (rel !== '..' && !rel.startsWith(`..${sep}`) && !isAbsolute(rel));
}

/**
 * Canonicalize existing ancestors via `realpathSync.native` so symlink escapes
 * cannot bypass `..` traversal checks; fail closed on permission/symlink errors.
 */
export function canonicalPathForContainment(filePath: string): string | undefined {
  let candidate = filePath;
  const missingSuffix: string[] = [];

  while (true) {
    try {
      return resolve(realpathSync.native(candidate), ...missingSuffix);
    } catch (cause) {
      if ((cause as NodeJS.ErrnoException | undefined)?.code !== 'ENOENT') {
        return undefined;
      }
    }

    // Dangling symlink: realpath failed with ENOENT, but lstat succeeds -> fail closed.
    try {
      lstatSync(candidate);
      return undefined;
    } catch (cause) {
      if ((cause as NodeJS.ErrnoException | undefined)?.code !== 'ENOENT') {
        return undefined;
      }
    }

    const parent = dirname(candidate);
    if (parent === candidate) return undefined;
    missingSuffix.unshift(basename(candidate));
    candidate = parent;
  }
}

function checkablePath(value: unknown): string | undefined {
  if (typeof value !== 'string' || !value.trim() || value.includes('\0')) return undefined;
  if (isAbsolute(value)) return value;
  if (value.startsWith('~') || /^[A-Za-z][A-Za-z0-9+.-]*:/.test(value)) return undefined;
  if (sep === '/' && value.includes('\\')) return undefined;
  return value;
}

/** Collect every path a tool call touches, or `'unknown'` if any part cannot be verified. */
export function acpChangedPathsOfToolCall(toolCall: {
  locations?: unknown;
  content?: unknown;
  rawInput?: unknown;
}): AcpChangedPaths {
  const paths = new Set<string>();
  let complete = true;
  const requirePath = (value: unknown) => {
    const p = checkablePath(value);
    if (p === undefined) complete = false;
    else paths.add(p);
  };

  const { locations, content, rawInput } = toolCall;
  if (Array.isArray(locations)) {
    for (const loc of locations) requirePath(unknownRecord(loc)?.path);
  } else if (locations !== undefined && locations !== null) {
    complete = false;
  }

  if (Array.isArray(content)) {
    for (const item of content) {
      const entry = unknownRecord(item);
      if (entry?.type === 'content' || entry?.type === 'terminal') continue;
      if (entry?.type !== 'diff') {
        complete = false;
        continue;
      }
      if (entry.changes === undefined || entry.changes === null) {
        requirePath(entry.path);
        continue;
      }
      if (!Array.isArray(entry.changes)) {
        complete = false;
        continue;
      }
      if (entry.path !== undefined && entry.path !== null) requirePath(entry.path);
      for (const rawChange of entry.changes) {
        const change = unknownRecord(rawChange);
        switch (change?.operation) {
          case 'move':
            requirePath(change.oldPath);
            requirePath(change.path);
            break;
          case 'add':
          case 'delete':
          case 'modify':
          case 'copy':
            requirePath(change.path);
            break;
          default:
            complete = false;
        }
      }
    }
  } else if (content !== undefined && content !== null) {
    complete = false;
  }

  const input = unknownRecord(rawInput);
  if (input) {
    for (const key of ACP_RAW_INPUT_PATH_KEYS) {
      const value = input[key];
      if (value !== undefined && value !== null) requirePath(value);
    }
  }

  return complete && paths.size <= MAX_ACP_CHANGED_PATHS ? [...paths] : 'unknown';
}

export function isAcpReadKind(kind: string): boolean {
  return kind === 'read' || kind === 'search' || kind === 'think';
}

export function isAcpMutationKind(kind: string): boolean {
  return kind === 'edit' || kind === 'delete' || kind === 'move';
}

export function acpMutationStaysInWorkspace(
  cwd: string | null,
  changedPaths: AcpChangedPaths,
  extraRoots: readonly string[] = [],
): boolean {
  if (changedPaths === 'unknown' || changedPaths.length === 0) return false;
  const resolvedCwd = cwd && cwd.trim() ? (resolvePermissionPath(cwd, process.cwd()) ?? null) : null;
  const roots: string[] = [];
  if (resolvedCwd) {
    const canonical = canonicalPathForContainment(resolvedCwd);
    if (canonical) roots.push(canonical);
  }
  for (const extra of extraRoots) {
    const resolved = resolvePermissionPath(extra, resolvedCwd);
    if (!resolved) continue;
    const canonical = canonicalPathForContainment(resolved);
    if (canonical) roots.push(canonical);
  }
  if (!roots.length) return false;

  for (const changed of changedPaths) {
    const resolved = resolvePermissionPath(changed, resolvedCwd);
    const canonical = resolved ? canonicalPathForContainment(resolved) : undefined;
    if (!canonical || !roots.some(root => pathWithinRoot(canonical, root))) {
      return false;
    }
  }
  return true;
}

/**
 * Decide whether an ACP `session/request_permission` should be allowed, asked,
 * or denied under Iron's permission mode (`full-access`, `auto-edit`, `supervised`).
 */
export function acpPermissionDisposition(
  mode: PermissionMode,
  cwd: string | null,
  toolCall: { kind?: string | null; locations?: unknown; content?: unknown; rawInput?: unknown },
  extraRoots: readonly string[] = [],
): AcpPermissionDisposition {
  const kind = toolCall.kind ?? 'other';
  if (isAcpReadKind(kind)) return 'allow';
  if (mode === 'full-access') return 'allow';
  if (mode === 'supervised') return 'ask';
  // auto-edit: allow verified in-workspace file mutations; ask for execute or external/unknown paths.
  if (isAcpMutationKind(kind)) {
    const changed = acpChangedPathsOfToolCall(toolCall);
    return acpMutationStaysInWorkspace(cwd, changed, extraRoots) ? 'allow' : 'ask';
  }
  return 'ask';
}
