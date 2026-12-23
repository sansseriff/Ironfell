<script lang="ts">
  // The Entities panel (`EN-21`, plans/handoff-engine.md): every entity of
  // the model, beside Layers and Library. A row is an entity with its
  // definition, the pages that picture it (each a chip that shows it there),
  // a mark when nothing pictures it, and whether its clock is asleep.
  // Choosing a row selects the entity, so the Inspector shows it; a
  // double-click or F2 renames it, as Layers. Read only while the panel is
  // in view (the engine's `entities` call).
  import { getContext } from "svelte";
  import { controllerManager } from "../../controller-manager.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";
  import TextInput from "../../lib/ui/TextInput.svelte";
  import Box from "@lucide/svelte/icons/box";
  import EyeOff from "@lucide/svelte/icons/eye-off";
  import Moon from "@lucide/svelte/icons/moon";
  import Shapes from "@lucide/svelte/icons/shapes";
  import type { ViewSpec } from "../views";
  import { showIn } from "../show_in";

  let { spec: _spec }: { spec: ViewSpec; panel?: string } = $props();

  type Page = { id: string; name: string | null; figure: string; figures: number };
  type Entity = { id: string; name: string | null; definition: { id: string; name: string | null } | null; pages: Page[]; awake: boolean };
  type Reply = { ok: boolean; error?: string; entities?: Entity[] };

  const doc = controllerManager.docClient;
  const active = getContext<() => boolean>("iron-view-active") ?? (() => true);
  const panelOf = getContext<() => string>("iron-panel");

  let entities = $state<Entity[]>([]);
  let error = $state("");

  $effect(() => {
    void doc.generation;
    if (!active()) return;
    return doc.subscribe<Reply>(
      { op: "entities" },
      (r) => {
        if (r.ok) { entities = r.entities ?? []; error = ""; } else error = r.error ?? "entities failed";
      },
      (e) => { error = String(e); },
      panelOf?.(),
    );
  });

  const selected = $derived(new Set(doc.selection));

  function choose(e: Entity) {
    void doc.command({ op: "select", items_json: JSON.stringify([{ node: e.id }]), mode: "replace" });
  }

  const label = (e: Entity) => e.name ?? e.definition?.name ?? e.id;

  // Rename: double-click or F2 on a row, Enter keeps, Escape drops.
  let renaming = $state<string | null>(null);
  let draft = $state("");
  function startRename(e: Entity) {
    renaming = e.id;
    draft = e.name ?? "";
  }
  function focusField(el: HTMLInputElement) {
    el.focus();
    el.select();
  }
  async function finishRename(e: Entity, keep: boolean) {
    if (renaming !== e.id) return;
    renaming = null;
    const name = draft.trim();
    if (!keep || !name || name === e.name) return;
    const r = await doc.command({ op: "author", verb: "rename", args: JSON.stringify({ node: e.id, name }) });
    if (!r.ok) error = r.error ?? "rename failed";
  }
</script>

<div class="html-view entities">
  <header class="ui-panel-header">
    <span class="title">Entities</span>
    <span class="ui-spacer"></span>
    {#if entities.length}<span class="ui-hint">{entities.length}</span>{/if}
  </header>
  {#if !entities.length && !error}
    <EmptyState icon={Box} title="No entities">Place a component to make one; it appears here with the pages that picture it.</EmptyState>
  {:else}
    <ul class="list" aria-label="Entities">
      {#each entities as e (e.id)}
        <li>
          {#if renaming === e.id}
            <div class="row selected">
              <span class="icon"><Box size={14} strokeWidth={1.5} /></span>
              <TextInput class="rename" bind:value={draft} aria-label="Name" {@attach focusField}
                onkeydown={(k: KeyboardEvent) => { k.stopPropagation(); if (k.key === "Enter") void finishRename(e, true); else if (k.key === "Escape") void finishRename(e, false); }}
                onblur={() => void finishRename(e, true)} />
            </div>
          {:else}
          <button class="row" class:selected={selected.has(e.id)} aria-pressed={selected.has(e.id)} title="Select {label(e)}; double-click or F2 to rename" onclick={() => choose(e)} ondblclick={() => startRename(e)} onkeydown={(k) => { if (k.key === "F2") { k.preventDefault(); startRename(e); } }}>
            <span class="icon"><Box size={14} strokeWidth={1.5} /></span>
            <span class="name">{label(e)}</span>
            {#if e.definition && e.name && e.definition.name !== e.name}<span class="def">{e.definition.name ?? e.definition.id}</span>{/if}
            <span class="grow"></span>
            {#if !e.awake}<span class="mark" role="img" title="Asleep: nothing shown reads it, so its clock is paused" aria-label="Asleep"><Moon size={13} strokeWidth={1.75} /></span>{/if}
            {#if !e.pages.length}<span class="mark" role="img" title="Pictured on no page" aria-label="Pictured on no page"><EyeOff size={13} strokeWidth={1.75} /></span>{/if}
          </button>
          {/if}
          {#if e.pages.length}
            <div class="chips">
              {#each e.pages.slice(0, 3) as p (p.figure)}
                <button class="ui-badge is-pill chip" title="Show in {p.name ?? p.id}{p.figures > 1 ? ` (${p.figures} pictures there)` : ''}" aria-label="Show {label(e)} in {p.name ?? p.id}"
                  onclick={() => void showIn({ node: p.figure, composition: p.id })}>
                  <Shapes size={11} strokeWidth={1.75} />
                  <span>{p.name ?? p.id}</span>
                  {#if p.figures > 1}<span class="count">×{p.figures}</span>{/if}
                </button>
              {/each}
              {#if e.pages.length > 3}
                <span class="ui-badge is-pill chip more" title={e.pages.slice(3).map((p) => p.name ?? p.id).join(", ")}>+{e.pages.length - 3}</span>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if error}<p class="error">{error}</p>{/if}
</div>

<style>
  /* An HTML view (Workspace.svelte's `.html-view` takes the pointer), without its page padding, as Layers. */
  .entities { display: flex; flex-direction: column; height: 100%; min-height: 0; padding: 0 !important; gap: 0 !important; overflow: hidden !important; font-size: var(--text-md); color: var(--fg); background: var(--bg); }
  .title { font-weight: 600; }
  .list { list-style: none; margin: 0; padding: 4px 8px; overflow-y: auto; flex: 1; min-height: 0; }
  .row { width: 100%; height: 32px; display: flex; align-items: center; gap: 6px; padding: 0 6px 0 8px; border: 0; border-radius: var(--radius); background: transparent; color: inherit; font: inherit; text-align: left; white-space: nowrap; cursor: default; }
  .row:hover { background: var(--hover); }
  .entities :global(.rename) { flex: 1 1 auto; min-width: 0; height: 24px; margin-left: -5px; padding: 0 4px; }
  .row.selected { background: var(--accent-soft); }
  .row:focus-visible { outline: none; box-shadow: inset 0 0 0 1px var(--accent); }
  .icon { flex: none; display: inline-flex; color: var(--fg-muted); }
  .name { overflow: hidden; text-overflow: ellipsis; }
  .def { flex: none; color: var(--fg-muted); font-size: var(--text-sm); }
  .grow { flex: 1; }
  .mark { flex: none; display: inline-flex; color: var(--fg-muted); }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; padding: 0 6px 6px 30px; }
  .chip { display: inline-flex; align-items: center; gap: 4px; cursor: pointer; }
  .chip.more { cursor: default; }
  .count { color: var(--fg-muted); }
  .error { color: var(--danger, var(--fg)); padding: 8px; margin: 0; }
</style>
