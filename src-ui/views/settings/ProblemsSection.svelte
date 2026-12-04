<script lang="ts">
  // Settings → Problems: what is wrong in the document, one row per cause
  // (`problems`, Store::problem_causes): a binding that failed, with how
  // many others fail because they read it. Read when shown and again when
  // the engine says the problems moved (the `problems` event); nothing is
  // computed while this is closed. Show goes to the node in its composition.
  import { controllerManager } from "../../controller-manager.svelte";
  import { problems, type ProblemCause } from "../../runtime/problems.svelte";
  import { showIn } from "../show_in";
  import Button from "../../lib/ui/Button.svelte";
  import TriangleAlert from "@lucide/svelte/icons/triangle-alert";
  import CircleCheck from "@lucide/svelte/icons/circle-check";

  let { onShow }: { onShow?: () => void } = $props();
  let causes: ProblemCause[] = $state([]);
  let loaded = $state(false);

  $effect(() => {
    void problems.revision;
    if (!controllerManager.isInitialized) return;
    controllerManager.docClient.command<{ ok: boolean; causes: ProblemCause[] }>({ op: "problems" })
      .then((r) => { causes = r.ok ? r.causes : []; loaded = true; })
      .catch(() => { causes = []; loaded = true; });
  });

  async function show(c: ProblemCause) {
    onShow?.();
    await showIn({ node: c.select, composition: c.composition });
  }

  function copyAll() {
    void navigator.clipboard?.writeText(causes.map((c) => `${c.composition_name ?? "(no composition)"} · ${c.line}`).join("\n"));
  }
</script>

<div class="heading">
  <div>
    <h2>Problems</h2>
    <p class="intro">What is broken in this document, grouped by what caused it.</p>
  </div>
  {#if causes.length}<Button small variant="outline" onclick={copyAll}>Copy</Button>{/if}
</div>
{#if loaded && !causes.length}
  <div class="ui-empty"><CircleCheck size={20} strokeWidth={1.75} /><strong>No problems</strong><span>Every binding in the document evaluates.</span></div>
{:else}
  <ul class="causes" aria-label="Problems">
    {#each causes as c (c.node + (c.leaf ?? c.kind) + c.message)}
      <li class="cause">
        <TriangleAlert class="icon" size={15} strokeWidth={1.75} aria-hidden="true" />
        <div class="body">
          <div class="where">
            <span class="page">{c.composition_name ?? "No composition"}</span>
            <span class="sep">›</span>
            <span class="node">{c.name ?? c.shown}</span>
            {#if c.leaf}<span class="ui-badge is-mono">{c.leaf}</span>{:else}<span class="ui-badge">{c.kind}</span>{/if}
          </div>
          <p class="message">{c.message}</p>
          {#if c.readers}<p class="readers">{c.readers} more {c.readers === 1 ? "fails" : "fail"} because {c.readers === 1 ? "it reads" : "they read"} it</p>{/if}
        </div>
        <Button small variant="outline" onclick={() => show(c)} title="Show {c.name ?? c.shown} in {c.composition_name ?? 'its composition'}">Show</Button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .heading { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; }
  h2 { margin: 0; font-size: 20px; line-height: 28px; font-weight: 600; letter-spacing: -0.3px; }
  .intro { margin: 5px 0 16px; color: var(--fg-muted); font-size: var(--text-lg); line-height: 20px; }
  .causes { margin: 0; padding: 0; list-style: none; }
  .cause { display: flex; align-items: flex-start; gap: 10px; padding: 12px 0; border-top: 1px solid var(--border); }
  .cause :global(.icon) { flex: none; margin-top: 2px; color: var(--danger); }
  .body { flex: 1; min-width: 0; }
  .where { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; font-size: var(--text-md); line-height: 18px; }
  .page { color: var(--fg-muted); }
  .sep { color: var(--fg-faint); }
  .node { color: var(--fg); font-weight: 500; }
  .message { margin: 4px 0 0; color: var(--fg); font-size: var(--text-md); line-height: 18px; overflow-wrap: anywhere; }
  .readers { margin: 2px 0 0; color: var(--fg-muted); font-size: var(--text-sm); line-height: 16px; }
  .cause :global(.ui-button) { flex: none; }
</style>
