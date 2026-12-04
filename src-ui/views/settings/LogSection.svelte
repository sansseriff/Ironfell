<script lang="ts">
  // Settings → Log: the engine's warnings and errors (src/engine_log.rs), a
  // capped ring kept in the engine, newest first. A line repeated back to
  // back is one row with a count. Read while shown, once a second; in
  // development the same lines also go to the browser console.
  import { onDestroy } from "svelte";
  import { controllerManager } from "../../controller-manager.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import ScrollText from "@lucide/svelte/icons/scroll-text";

  type Line = { seq: number; at: number; level: string; target: string; message: string; count: number };
  type Reply = { entries: Line[]; last: number; errors: number; warnings: number; now: number };

  let lines: Line[] = $state([]);
  let totals = $state({ errors: 0, warnings: 0 });
  /** Engine-clock ms → wall-clock ms: the reply's `now` against Date.now(). */
  let offset = 0;
  let last = 0;

  async function read() {
    if (!controllerManager.isInitialized) return;
    try {
      const r = await controllerManager.docClient.command<Reply>({ op: "engine_log", since: last });
      offset = Date.now() - r.now;
      totals = { errors: r.errors, warnings: r.warnings };
      if (r.entries.length) {
        const bySeq = new Map(lines.map((l) => [l.seq, l]));
        for (const e of r.entries) bySeq.set(e.seq, e);
        lines = [...bySeq.values()].sort((a, b) => b.seq - a.seq).slice(0, 500);
      }
      last = r.last;
    } catch { /* the engine restarting: try again next tick */ }
  }
  void read();
  const timer = setInterval(read, 1000);
  onDestroy(() => clearInterval(timer));

  const time = (at: number) => new Date(at + offset).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });

  async function clear() {
    await controllerManager.docClient.command({ op: "engine_log_clear" });
    lines = [];
    totals = { errors: 0, warnings: 0 };
  }

  function copy() {
    void navigator.clipboard?.writeText([...lines].reverse().map((l) => `${time(l.at)} ${l.level} ${l.target}: ${l.message}${l.count > 1 ? ` (×${l.count})` : ""}`).join("\n"));
  }
</script>

<div class="heading">
  <div>
    <h2>Log</h2>
    <p class="intro">The engine's warnings and errors{totals.errors || totals.warnings ? `: ${totals.errors} ${totals.errors === 1 ? "error" : "errors"}, ${totals.warnings} ${totals.warnings === 1 ? "warning" : "warnings"}` : ""}.</p>
  </div>
  {#if lines.length}
    <div class="actions"><Button small variant="outline" onclick={copy}>Copy</Button><Button small variant="outline" onclick={clear}>Clear</Button></div>
  {/if}
</div>
{#if !lines.length}
  <div class="ui-empty"><ScrollText size={20} strokeWidth={1.75} /><strong>Nothing logged</strong><span>Warnings and errors from the engine appear here.</span></div>
{:else}
  <ol class="lines" aria-label="Log">
    {#each lines as l (l.seq)}
      <li class="line">
        <span class="time">{time(l.at)}</span>
        <span class="ui-badge" class:is-danger={l.level === "ERROR"} class:is-warning={l.level === "WARN"}>{l.level === "ERROR" ? "Error" : l.level === "WARN" ? "Warning" : l.level}</span>
        <div class="text">
          <span class="message">{l.message}</span>
          <span class="target">{l.target}</span>
        </div>
        {#if l.count > 1}<span class="ui-badge is-mono count" title="Repeated {l.count} times in a row">×{l.count}</span>{/if}
      </li>
    {/each}
  </ol>
{/if}

<style>
  .heading { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  .actions { display: flex; gap: 8px; flex: none; }
  h2 { margin: 0; font-size: 20px; line-height: 28px; font-weight: 600; letter-spacing: -0.3px; }
  .intro { margin: 5px 0 16px; color: var(--fg-muted); font-size: var(--text-lg); line-height: 20px; }
  .lines { margin: 0; padding: 0; list-style: none; }
  .line { display: flex; align-items: flex-start; gap: 8px; padding: 8px 0; border-top: 1px solid var(--border); font-size: var(--text-md); line-height: 18px; }
  .time { flex: none; color: var(--fg-muted); font-variant-numeric: tabular-nums; }
  .line :global(.ui-badge) { flex: none; margin-top: 1px; }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .message { color: var(--fg); overflow-wrap: anywhere; }
  .target { color: var(--fg-faint); font-family: var(--font-mono); font-size: var(--text-xs); }
</style>
