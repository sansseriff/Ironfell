<script lang="ts">
  // The canvas's right-click menu (plans/specs/contexts.md §4.2): the items
  // are the view's `menu.canvas`, resolved by the engine after the click has
  // selected what it was on (EngineEvent `menu`). Nothing here names a
  // command: each item is drawn from what the engine sent and runs by id.
  // A Bits dropdown anchored at the click, since its items arrive after the
  // event (a context menu trigger would open before they are known).
  import { DropdownMenu } from "bits-ui";
  import { controllerManager } from "../controller-manager.svelte";
  import { commandFailure } from "../runtime/commands.svelte";
  import { chordLabel } from "../runtime/chords";


  const doc = controllerManager.docClient;
  let open = $state(false);
  // Where the menu opens: a zero-size box at the click.
  let anchor = $state({ x: 0, y: 0 });
  // The click in canvas px, for Paste here.
  let canvasAt: { x: number; y: number } | null = null;
  const point = { getBoundingClientRect: () => DOMRect.fromRect({ x: anchor.x, y: anchor.y, width: 0, height: 0 }) };
  // Why the last command run from the menu could not, shown at the click.
  let ranAt = 0;
  let note = $state<{ text: string; x: number; y: number } | null>(null);
  let noteTimer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    const m = doc.menu;
    if (!m) return;
    anchor = m.client;
    canvasAt = m.canvas;
    open = true;
  });
  $effect(() => {
    const f = commandFailure.current;
    if (!f || f.at < ranAt || f.at - ranAt > 3000) return;
    note = { text: f.reason, x: anchor.x, y: anchor.y };
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (note = null), 2500);
  });

  function run(id: string) {
    ranAt = performance.now();
    void doc.runCommand(id, canvasAt);
  }
</script>

<DropdownMenu.Root bind:open onOpenChange={(o) => { if (!o) doc.menu = null; }}>
  <!-- Bits wants a trigger; the click on the canvas is the real one. -->
  <DropdownMenu.Trigger class="canvas-menu-anchor" tabindex={-1} aria-hidden="true" />
  <DropdownMenu.Portal>
    <DropdownMenu.Content class="ui-menu canvas-menu" customAnchor={point} side="bottom" align="start" sideOffset={2} data-canvas-menu>
      {#each doc.menu?.items ?? [] as item, i (item ? item.id : `divider-${i}`)}
        {#if item}
          <DropdownMenu.Item class="ui-menu-item" disabled={!item.enabled} title={item.enabled ? undefined : item.reason} onSelect={() => run(item.id)} data-command={item.id}>
            <span>{item.label}</span>
            {#if item.chord}<span class="ui-hint chord">{chordLabel(item.chord)}</span>{/if}
          </DropdownMenu.Item>
        {:else}
          <div class="ui-menu-separator"></div>
        {/if}
      {/each}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>

{#if note}
  <div class="ui-tooltip canvas-menu-note" style:left="{note.x}px" style:top="{note.y}px" role="status">{note.text}</div>
{/if}

<style>
  :global(.canvas-menu-anchor) { position: fixed; left: 0; top: 0; width: 0; height: 0; opacity: 0; pointer-events: none !important; border: 0; padding: 0; background: none; }
  :global(.canvas-menu) { min-width: 220px; }
  /* As Figma's: words to act on and the key that does it, no icons, so the
     menu teaches the shortcuts. */
  :global(.canvas-menu .ui-menu-item) { padding-left: 12px; }
  :global(.canvas-menu .chord) { margin-left: auto; padding-left: 24px; }
  .canvas-menu-note { position: fixed; transform: translate(8px, 8px); }
</style>
