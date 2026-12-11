/**
 * Shared Virtual File System engine backing both `--mode vfs-svelte` and `--mode vfs-tx`.
 *
 * Provides:
 *   - `iron_ls`, `iron_read`, `iron_edit`, `iron_write`, `iron_grep`
 *   - `iron_inspect` (live runtime bounds / evaluated node JSON by `#id`)
 *   - `iron_patch` (ID-based atomic surgical ops: set, reparent, delete, setParam, setOverrides)
 *
 * Staleness / human-edit protection:
 *   Tracks the exact content hash of every file on `iron_read`.
 *   - On `iron_edit`: re-projects from live Iron state first. If human edits touched
 *     the target lines, `oldString` fails to match with a clear "changed since last read"
 *     hint; if human edits were elsewhere, the edit applies onto the fresh projection,
 *     preserving 100% of untouched human edits.
 *   - On `iron_write` over an existing non-empty `.iron.svelte` file: refuses blind
 *     overwrite if the live file changed since the agent's last `iron_read`.
 */
import { createHash } from "node:crypto";
import { diffIronSvelte } from "./diff-svelte";
import { normalizeModelSource, projectDocToVfs, type VfsSnapshot } from "./project";

export type VfsMode = "vfs-svelte" | "vfs-tx";

export interface VfsHost {
  /** Save raw Iron document JSON from the live WASM engine. */
  saveDoc(): Promise<string>;
  /** Execute a JS script inside `window.__iron.code.run(...)`. */
  runCode(js: string): Promise<any>;
  /** Evaluate arbitrary JS inside the page (for `iron_inspect`). */
  evalPage(js: string): Promise<any>;
}

const hashOf = (s: string) => createHash("sha1").update(s).digest("hex").slice(0, 12);

function cleanPath(p: string): string {
  return p.trim().replace(/^\/+/, "").replace(/^\.\//, "");
}

function numberLines(content: string, startLine = 1, endLine?: number): { text: string; totalLines: number; shown: [number, number] } {
  const all = content.split("\n");
  // Drop trailing empty line from final `\n` for accurate line count
  const totalLines = all.length > 0 && all[all.length - 1] === "" ? all.length - 1 : all.length;
  const lo = Math.max(1, Math.floor(startLine));
  const hi = Math.min(totalLines, endLine ? Math.floor(endLine) : totalLines);
  const pad = String(hi).length;
  const out: string[] = [];
  for (let i = lo; i <= hi; i++) {
    out.push(`${String(i).padStart(pad, " ")} | ${all[i - 1] ?? ""}`);
  }
  return { text: out.join("\n"), totalLines, shown: [lo, hi] };
}

export interface PatchOp {
  op: "set" | "reparent" | "delete" | "setParam" | "setOverrides";
  id: string;
  props?: Record<string, unknown>;
  parent?: string;
  value?: number | string | boolean;
  entries?: Record<string, Record<string, number>>;
}

export class IronVfs {
  /** Unmounted `models/*.ts` files written with `iron_write` before mounting into the doc. */
  readonly staged = new Map<string, string>();
  /** Last content hash observed by `iron_read` (or written by the agent) per path. */
  private readonly lastSeenHash = new Map<string, string>();

  constructor(
    readonly mode: VfsMode,
    private readonly host: VfsHost,
  ) {}

  async snapshot(): Promise<VfsSnapshot> {
    const saved = await this.host.saveDoc();
    const snap = projectDocToVfs(saved, this.mode, this.staged);
    // Clean up any staged path that is now backed by a live node
    for (const [p, f] of snap.files) {
      if (f.kind === "model" && this.staged.has(p)) this.staged.delete(p);
    }
    return snap;
  }

  /** Export all current virtual `models/*.ts` contents (normalized) for injection into `iron_run` in `vfs-tx`. */
  async modelSourceMap(): Promise<Record<string, string>> {
    const snap = await this.snapshot();
    const out: Record<string, string> = {};
    for (const [p, f] of snap.files) {
      if (f.kind === "model" || f.kind === "staged-model") {
        out[p] = normalizeModelSource(f.content);
      }
    }
    return out;
  }

  async ls(dirPath?: string) {
    const snap = await this.snapshot();
    const prefix = dirPath ? cleanPath(dirPath).replace(/\/$/, "") + "/" : "";
    const entries = [...snap.files.values()]
      .filter((f) => !prefix || f.path.startsWith(prefix))
      .sort((a, b) => a.path.localeCompare(b.path))
      .map((f) => ({
        path: f.path,
        kind: f.kind,
        lines: f.content.split("\n").length - (f.content.endsWith("\n") ? 1 : 0),
        bytes: f.content.length,
        ...(f.nodeId ? { nodeId: f.nodeId } : {}),
        writable: f.writable,
      }));
    return { mode: this.mode, files: entries };
  }

  async read(rawPath: string, startLine?: number, endLine?: number) {
    const path = cleanPath(rawPath);
    const snap = await this.snapshot();
    const file = snap.files.get(path);
    if (!file) {
      const available = [...snap.files.keys()].sort();
      throw new Error(`File not found: "${path}". Available files: ${available.join(", ")}`);
    }
    this.lastSeenHash.set(path, hashOf(file.content));
    const { text, totalLines, shown } = numberLines(file.content, startLine ?? 1, endLine);
    return {
      path,
      kind: file.kind,
      ...(file.nodeId ? { nodeId: file.nodeId } : {}),
      writable: file.writable,
      totalLines,
      shown,
      content: text,
    };
  }

  async grep(pattern: string, rawPath?: string, ignoreCase = false) {
    const snap = await this.snapshot();
    let re: RegExp;
    try {
      re = new RegExp(pattern, ignoreCase ? "i" : "");
    } catch (e: any) {
      throw new Error(`Invalid regex "${pattern}": ${e?.message ?? e}`);
    }
    const filter = rawPath ? cleanPath(rawPath) : "";
    const matches: string[] = [];
    for (const path of [...snap.files.keys()].sort()) {
      if (filter && path !== filter && !path.startsWith(filter.replace(/\/$/, "") + "/")) continue;
      const lines = snap.files.get(path)!.content.split("\n");
      for (let i = 0; i < lines.length; i++) {
        if (re.test(lines[i])) {
          matches.push(`${path}:${i + 1}: ${lines[i].slice(0, 200)}`);
          if (matches.length >= 100) return { matches, truncated: true };
        }
      }
    }
    return { matches, truncated: false };
  }

  async edit(args: { path: string; oldString: string; newString: string; replaceAll?: boolean; label?: string }) {
    const path = cleanPath(args.path);
    if (!args.oldString) throw new Error("oldString must be non-empty.");
    const snap = await this.snapshot();
    const file = snap.files.get(path);
    if (!file) {
      throw new Error(`File not found: "${path}". Use iron_ls to list files or iron_write to create a new file.`);
    }
    if (!file.writable) {
      throw new Error(`File "${path}" is a read-only projection (${file.kind}). Edit models/*.ts or use iron_run instead.`);
    }

    const currentHash = hashOf(file.content);
    const prevHash = this.lastSeenHash.get(path);
    const externallyChanged = prevHash !== undefined && prevHash !== currentHash;

    // Count occurrences of `oldString`
    const parts = file.content.split(args.oldString);
    const occurrences = parts.length - 1;
    if (occurrences === 0) {
      const hint = externallyChanged
        ? ` The file changed externally since your last read (likely a human canvas edit). Call iron_human_delta and iron_read({ path: ${JSON.stringify(path)} }) first.`
        : ` Call iron_read({ path: ${JSON.stringify(path)} }) to inspect exact lines.`;
      throw new Error(`oldString not found in "${path}".${hint}`);
    }
    if (occurrences > 1 && !args.replaceAll) {
      throw new Error(`oldString matched ${occurrences} times in "${path}". Include more surrounding context or pass replaceAll: true.`);
    }

    const nextContent = args.replaceAll
      ? parts.join(args.newString)
      : file.content.slice(0, file.content.indexOf(args.oldString)) + args.newString + file.content.slice(file.content.indexOf(args.oldString) + args.oldString.length);

    return this.applyFileChange(path, file, nextContent, snap, args.label ?? `edit ${path}`);
  }

  async write(args: { path: string; content: string; label?: string }) {
    const path = cleanPath(args.path);
    const snap = await this.snapshot();
    const existing = snap.files.get(path);

    if (existing && !existing.writable) {
      throw new Error(`File "${path}" is read-only (${existing.kind}).`);
    }

    // Staleness guard: refuse blind full-file overwrite of an existing `.iron.svelte` file if it changed externally since last read
    if (existing && (existing.kind === "composition" || existing.kind === "component")) {
      const currentHash = hashOf(existing.content);
      const prevHash = this.lastSeenHash.get(path);
      const hasBodyNodes = existing.content.split("\n").length > 8;
      if (hasBodyNodes && prevHash !== undefined && prevHash !== currentHash) {
        throw new Error(
          `Refused full overwrite of "${path}": the live document changed since your last read (likely a human edit). Call iron_human_delta and iron_read({ path: ${JSON.stringify(path)} }) first, then use iron_edit to preserve human edits.`,
        );
      }
    }

    // Case 1: New or staged `models/*.ts`
    if (path.endsWith(".ts") || path.endsWith(".js")) {
      if (existing && existing.kind === "model" && existing.nodeId) {
        return this.applyFileChange(path, existing, args.content, snap, args.label ?? `write ${path}`);
      }
      this.staged.set(path, args.content);
      this.lastSeenHash.set(path, hashOf(args.content));
      return {
        ok: true,
        staged: true,
        path,
        lines: args.content.split("\n").length,
        note: this.mode === "vfs-svelte"
          ? `Staged "${path}". Import it in main.iron.svelte or components/*.iron.svelte (e.g. import runFn from "./${path}") to mount it.`
          : `Staged "${path}". Reference it in iron_run via vfs.read(${JSON.stringify(path)}) inside tx.createCodeModel(..., { source: vfs.read(${JSON.stringify(path)}) }).`,
      };
    }

    // Case 2: `.iron.svelte` file (only in `vfs-svelte` mode)
    if (path.endsWith(".iron.svelte") || path.endsWith(".svelte")) {
      if (this.mode !== "vfs-svelte") {
        throw new Error(`.iron.svelte files are only enabled in vfs-svelte mode. In vfs-tx mode, edit models/*.ts and run tx.* scripts via iron_run.`);
      }
      const isComponent = path.startsWith("components/");
      const diff = diffIronSvelte(
        path,
        existing ? existing.content : null,
        args.content,
        snap,
        args.label ?? `write ${path}`,
        {
          isComponent,
          compositionId: existing?.nodeId,
          compositionName: existing?.name,
        },
      );
      if (diff.opCount === 0) {
        this.lastSeenHash.set(path, hashOf(existing?.content ?? args.content));
        return { ok: true, path, opCount: 0, summary: [], note: "No changes detected." };
      }
      const res = await this.host.runCode(diff.script);
      if (!res?.ok) return { ...res, path, diffSummary: diff.summary };
      // Refresh hash from newly projected state
      const afterSnap = await this.snapshot();
      const updated = afterSnap.files.get(path);
      if (updated) this.lastSeenHash.set(path, hashOf(updated.content));
      return { ok: true, ...(res.returned ?? {}), path, opCount: diff.opCount, summary: diff.summary };
    }

    throw new Error(`Unsupported virtual file path "${path}". Use models/<name>.ts${this.mode === "vfs-svelte" ? ", main.iron.svelte, or components/<Name>.iron.svelte" : ""}.`);
  }

  private async applyFileChange(
    path: string,
    file: { kind: string; content: string; nodeId?: string; name?: string },
    nextContent: string,
    snap: VfsSnapshot,
    label: string,
  ) {
    if (file.kind === "staged-model") {
      this.staged.set(path, nextContent);
      this.lastSeenHash.set(path, hashOf(nextContent));
      return { ok: true, staged: true, path, lines: nextContent.split("\n").length };
    }

    if (file.kind === "model" && file.nodeId) {
      const normalized = normalizeModelSource(nextContent);
      const js = [
        `const tx = await iron.tx();`,
        `tx.setCodeModel(${JSON.stringify(file.nodeId)}, { source: ${JSON.stringify(normalized)} });`,
        `return await tx.commit(${JSON.stringify(label)});`,
      ].join("\n");
      const res = await this.host.runCode(js);
      if (!res?.ok) return { ...res, path, nodeId: file.nodeId };
      const afterSnap = await this.snapshot();
      const updated = afterSnap.files.get(path);
      if (updated) this.lastSeenHash.set(path, hashOf(updated.content));
      return { ok: true, ...(res.returned ?? {}), path, nodeId: file.nodeId };
    }

    if (file.kind === "composition" || file.kind === "component") {
      const diff = diffIronSvelte(path, file.content, nextContent, snap, label, {
        isComponent: file.kind === "component",
        compositionId: file.nodeId,
        compositionName: file.name,
      });
      if (diff.opCount === 0) {
        this.lastSeenHash.set(path, hashOf(file.content));
        return { ok: true, path, opCount: 0, summary: [], note: "No structural changes detected." };
      }
      const res = await this.host.runCode(diff.script);
      if (!res?.ok) return { ...res, path, diffSummary: diff.summary };
      const afterSnap = await this.snapshot();
      const updated = afterSnap.files.get(path);
      if (updated) this.lastSeenHash.set(path, hashOf(updated.content));
      return { ok: true, ...(res.returned ?? {}), path, opCount: diff.opCount, summary: diff.summary };
    }

    throw new Error(`Cannot edit file "${path}" of kind ${file.kind}.`);
  }

  /** Live runtime node/tree inspector (evaluated bounds, values, code-model data). */
  async inspect(args: { id?: string; depth?: number; includeBounds?: boolean }) {
    const id = args.id;
    const depth = args.depth ?? 4;
    const includeBounds = args.includeBounds ?? true;
    const js = id
      ? `
        const node = await window.__iron.code.get(${JSON.stringify(id)});
        let outline = null;
        try {
          const t = await window.__iron.code.tree(${JSON.stringify(id)}, { depth: ${depth}, includeBounds: ${includeBounds} });
          outline = t.outline();
        } catch {}
        return { id: ${JSON.stringify(id)}, node, outline };
      `
      : `
        const idx = await window.__iron.code.index();
        const mainId = idx.compositions.find((c) => c.name.toLowerCase() === "main")?.id ?? idx.compositions[0]?.id;
        const t = mainId ? await window.__iron.code.tree(mainId, { depth: ${depth}, includeBounds: ${includeBounds} }) : null;
        return { mainId, outline: t ? t.outline() : "(empty)", codeModels: idx.codeModels };
      `;
    return this.host.evalPage(js);
  }

  /** ID-based atomic surgical patcher (set, reparent, delete, setParam, setOverrides). */
  async patch(args: { ops: PatchOp[]; label?: string }) {
    if (!Array.isArray(args.ops) || args.ops.length === 0) {
      throw new Error("ops must be a non-empty array of patch operations.");
    }
    const lines = [`const tx = await iron.tx();`];
    for (const op of args.ops) {
      if (!op.id || !/^#[\w/~]+$/.test(op.id)) {
        throw new Error(`Invalid node id "${op.id}": expected an Iron id like "#12".`);
      }
      switch (op.op) {
        case "set":
          lines.push(`tx.set(${JSON.stringify(op.id)}, ${JSON.stringify(op.props ?? {})});`);
          break;
        case "reparent":
          if (!op.parent) throw new Error(`reparent on ${op.id} requires "parent" id.`);
          lines.push(`tx.reparent(${JSON.stringify(op.id)}, ${JSON.stringify(op.parent)});`);
          break;
        case "delete":
          lines.push(`tx.delete(${JSON.stringify(op.id)});`);
          break;
        case "setParam":
          lines.push(`tx.setParam(${JSON.stringify(op.id)}, ${JSON.stringify(op.value)});`);
          break;
        case "setOverrides":
          lines.push(`tx.setOverrides(${JSON.stringify(op.id)}, ${JSON.stringify(op.entries ?? {})});`);
          break;
        default:
          throw new Error(`Unknown patch op "${(op as any).op}".`);
      }
    }
    lines.push(`return await tx.commit(${JSON.stringify(args.label ?? "iron_patch")});`);
    return this.host.runCode(lines.join("\n"));
  }
}
