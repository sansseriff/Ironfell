<script lang="ts">
  // The view selector strip (plans/specs/panel-primitives.md §5), Blender's
  // property tabs as data: a column of icons at a view's left edge, one per
  // view `std:workspace` offers (`workspace.strip`, viewStrip). Click shows
  // that view here in this group; Shift-click opens it in a split below, so
  // two show at once (Layers and the agent, or Layers and a lesson). The lit
  // icon is this group's view; a dot marks one showing elsewhere.
  import type { DockviewPanelApi } from "dockview-core";
  import { onDestroy } from "svelte";
  import { viewStrip } from "./view_strip.svelte";
  import { dockApi, showStripView } from "./workspace";
  import type { ViewSpec } from "./views";

  let { api, spec }: { api: DockviewPanelApi; spec: ViewSpec } = $props();

  // Re-read where views are when the dock changes.
  let tick = $state(0);
  const dock = dockApi();
  const subs = dock ? [dock.onDidLayoutChange(() => tick++), dock.onDidActivePanelChange(() => tick++)] : [];
  onDestroy(() => subs.forEach((s) => s.dispose()));

  function where(item: { spec: ViewSpec }): "here" | "elsewhere" | null {
    void tick;
    const p = dockApi()?.panels.find((x) => {
      const s = (x.params as { spec?: ViewSpec } | undefined)?.spec;
      return s?.notation === item.spec.notation && s.source === item.spec.source;
    });
    if (!p || !p.api.isVisible) return null;
    return p.group.id === api.group.id ? "here" : "elsewhere";
  }
</script>

<nav class="view-strip canvas-ui" aria-label="Views" data-view-strip>
  {#each viewStrip.items as item (item.key)}
    {@const at = where(item)}
    {@const Icon = item.icon}
    <button class="ui-icon-button is-nav item" class:here={at === "here"} class:elsewhere={at === "elsewhere"} aria-pressed={at === "here"} aria-label={item.label}
      title="{item.label}{at === 'elsewhere' ? ' (showing)' : ''} · Shift-click: open below"
      onclick={(e) => showStripView(api, item.spec, item.id, item.label, e.shiftKey)}>
      <Icon size={16} strokeWidth={1.75} />
    </button>
  {/each}
</nav>

<style>
  /* Navigation, not an action: a rail of the shared nav icon buttons
     (`.ui-icon-button.is-nav`, pressed for the view shown here), with a bar
     beside the shown one and a dot for one showing elsewhere. Under the
     window's traffic lights it starts a row lower (`--corner-rail`,
     Workspace.svelte). */
  .view-strip { position: absolute; left: 0; top: 0; bottom: 0; width: 40px; display: flex; flex-direction: column; align-items: center; gap: 4px; padding-bottom: 80px; padding-top: calc((var(--panel-header-h) - var(--control-h)) / 2 + var(--corner-rail, 0px)); pointer-events: auto;
    /* Its right border, and under the traffic lights the top row's bottom
       line instead: the corner cell is part of the top row, not the rail. */
    background:
      linear-gradient(var(--border), var(--border)) right bottom / 1px calc(100% - var(--corner-rail, 0px)) no-repeat,
      linear-gradient(var(--border), var(--border)) left calc(var(--corner-rail, 0px) - 1px) / 100% 1px no-repeat,
      var(--bg-rail); z-index: 2; box-sizing: border-box; }
  .item { position: relative; }
  .item.here::before { content: ""; position: absolute; left: -6px; top: 6px; bottom: 6px; width: 2px; border-radius: 1px; background: var(--accent); }
  .item.elsewhere::after { content: ""; position: absolute; right: 3px; bottom: 3px; width: 4px; height: 4px; border-radius: 50%; background: var(--accent); }
</style>
