<script lang="ts">
  // The dock: every tab and split is a view (views.ts). The dock floats over
  // the one canvas; its chrome (tabs, sashes, HTML views) takes the pointer
  // and everything else falls through to the canvas, except while a tab is
  // being dragged, when the drop targets over canvas views must see it.
  import { onMount, onDestroy } from "svelte";
  import type { DockviewApi } from "dockview-core";
  import { createWorkspace, destroyWorkspace } from "./workspace";
  import { controllerManager } from "../controller-manager.svelte";
  import GlobalSettings from "./GlobalSettings.svelte";
  import { dockState } from "./dock_state.svelte";

  let el: HTMLDivElement;
  let api: DockviewApi | null = null;
  let dragging = $state(false);

  // A tab or group drag: drop targets over canvas views must see the
  // pointer until it is released (after dockview handles the drop).
  const stop = () => setTimeout(() => (dragging = false), 0);

  // A tab strip ends at its last whole tab: a tab the strip's edge would
  // cut is hidden (dockview's overflow menu lists it), unless it is the
  // active tab. Checked after anything that moves tabs: layout, activation,
  // a scroll of the strip, a resize, tabs added or removed.
  let clipFrame = 0;
  function clipTabs() {
    clipFrame = 0;
    for (const strip of el.querySelectorAll<HTMLElement>(".dv-tabs-container")) {
      const box = strip.getBoundingClientRect();
      // The active tab whole, clear of the strip's 10 px inset: dockview
      // scrolls to it only when it is wholly outside.
      const active = strip.querySelector<HTMLElement>(":scope > .dv-tab.dv-active-tab")?.getBoundingClientRect();
      if (active && active.width > 0 && active.width < box.width - 20) {
        const by = active.right > box.right - 10 ? active.right - box.right + 10 : active.left < box.left + 10 ? active.left - box.left - 10 : 0;
        if (Math.abs(by) >= 1) {
          strip.scrollLeft += by;
          // dockview keeps its own copy of the offset and restores it each
          // frame; tell it now, before its next frame puts the old one back.
          strip.dispatchEvent(new Event("scroll"));
        }
      }
      for (const tab of strip.querySelectorAll<HTMLElement>(":scope > .dv-tab")) {
        const r = tab.getBoundingClientRect();
        const cut = r.width > 0 && !tab.classList.contains("dv-active-tab") && (r.left < box.left - 0.5 || r.right > box.right + 0.5);
        if (cut !== tab.hasAttribute("data-iron-clipped")) tab.toggleAttribute("data-iron-clipped", cut);
      }
    }
  }
  const scheduleClip = () => { if (!clipFrame) clipFrame = requestAnimationFrame(clipTabs); };

  // A sash drag must not select text. WebKit (the native app) starts a text
  // selection from the sash's mousedown and extends it over both panes as the
  // pointer moves; dockview guards its tab drags against this but not its
  // sashes. So, until the button is released: no user-select on the page, and
  // `selectstart` refused (user-select alone is not enough on WebKit).
  function guardSashDrag(event: PointerEvent) {
    if (event.button !== 0 || !(event.target as Element).closest?.(".dv-sash")) return;
    const root = document.documentElement;
    const before = root.style.getPropertyValue("-webkit-user-select");
    root.style.setProperty("-webkit-user-select", "none");
    root.style.setProperty("user-select", "none");
    const refuse = (e: Event) => e.preventDefault();
    const release = () => {
      document.removeEventListener("selectstart", refuse, true);
      document.removeEventListener("pointerup", release, true);
      document.removeEventListener("pointercancel", release, true);
      if (before) root.style.setProperty("-webkit-user-select", before);
      else root.style.removeProperty("-webkit-user-select");
      root.style.removeProperty("user-select");
    };
    document.addEventListener("selectstart", refuse, true);
    document.addEventListener("pointerup", release, true);
    document.addEventListener("pointercancel", release, true);
  }
  let clipObservers: { disconnect(): void }[] = [];

  onMount(() => {
    api = createWorkspace(el);
    api.onDidLayoutChange(scheduleClip);
    api.onDidActivePanelChange(scheduleClip);
    el.addEventListener("scroll", scheduleClip, true);
    el.addEventListener("pointerdown", guardSashDrag, true);
    const resize = new ResizeObserver(scheduleClip);
    resize.observe(el);
    // Only tab strips' own changes: not every edit inside an HTML view.
    const tabs = new MutationObserver((changes) => {
      if (changes.some((c) => (c.target as Element).closest?.(".dv-tabs-and-actions-container"))) scheduleClip();
    });
    tabs.observe(el, { childList: true, subtree: true });
    clipObservers = [resize, tabs];
    scheduleClip();
    // For the driver (.claude/skills/run-iron): open views as the + menu would.
    (window as any).__dock = api;
    // Splits and tab moves change rectangles without resizing the window.
    api.onDidLayoutChange(() => controllerManager.syncAllPanels());
    api.onWillDragPanel(() => (dragging = true));
    api.onWillDragGroup(() => (dragging = true));
    document.addEventListener("pointerup", stop, true);
    document.addEventListener("pointercancel", stop, true);
  });

  onDestroy(() => {
    clipObservers.forEach((o) => o.disconnect());
    cancelAnimationFrame(clipFrame);
    document.removeEventListener("pointerup", stop, true);
    document.removeEventListener("pointercancel", stop, true);
    destroyWorkspace();
    api?.dispose();
  });
</script>

<div class="workspace">
  <div bind:this={el} class="dock" class:dragging={dragging || dockState.dragging}></div>
  <GlobalSettings />
</div>

<style>
  .workspace { position: relative; width: 100%; height: 100%; }
  .dock {
    width: 100%;
    height: 100%;
  }
  /* Tabs, VS Code's current look: the active tab is outlined on its top
     and sides, and its outline curves out at the bottom into the tab bar's
     bottom line (the ::before/::after rings), joining it to the content. */
  .dock :global(.dv-tabs-and-actions-container) {
    box-shadow: inset 0 -1px var(--tab-outline);
  }
  .dock :global(.dv-tabs-container) {
    padding: 0 10px;
  }
  /* A group whose views wear the view strip (ViewStrip.svelte) shows only
     its active tab: the strip is how you switch (panel-primitives.md §5). */
  .dock :global(.dv-groupview:has([data-view-strip]) .dv-tab:not(.dv-active-tab)) {
    display: none;
  }
  /* The scope menu (ScopeMenu.svelte) sits before the tabs and keeps its
     width; the tabs scroll instead. */
  .dock :global(.dv-pre-actions-container) {
    flex: none;
  }
  .dock :global(.dv-tabs-container > .dv-tab) {
    position: relative;
    padding: 0;
    margin-top: 5px;
    height: calc(100% - 5px);
    border: 1px solid transparent;
    border-bottom: none;
    border-radius: var(--radius-lg) var(--radius-lg) 0 0;
  }
  /* A hovered inactive tab takes a faint tint over its whole shape, down to
     the bar's line, as in VS Code; its box never changes. `!important`:
     dockview sets every inactive tab's background with a longer selector. */
  .dock :global(.dv-tabs-container > .dv-tab.dv-inactive-tab:hover) {
    background: var(--tab-hover) !important;
  }
  /* Faint dividers between unselected tabs; none beside the active tab or a
     hovered one. */
  .dock :global(.dv-tabs-container > .dv-tab.dv-inactive-tab + .dv-tab.dv-inactive-tab::before) {
    content: "";
    position: absolute;
    left: -1px;
    top: 25%;
    height: 50%;
    width: 1px;
    background: var(--tab-divider);
    pointer-events: none;
  }
  /* Only dividers: the active tab's ::before is its left fillet. */
  .dock :global(.dv-tabs-container > .dv-tab.dv-inactive-tab:hover + .dv-tab.dv-inactive-tab::before),
  .dock :global(.dv-tabs-container > .dv-tab.dv-inactive-tab + .dv-tab.dv-inactive-tab:hover::before) {
    display: none;
  }
  .dock :global(.dv-tabs-container > .dv-tab.dv-active-tab) {
    z-index: 1;
    border-color: var(--tab-outline);
  }
  .dock :global(.dv-tabs-container > .dv-tab.dv-active-tab::before),
  .dock :global(.dv-tabs-container > .dv-tab.dv-active-tab::after) {
    content: "";
    position: absolute;
    bottom: 0;
    width: 8px;
    height: 8px;
    pointer-events: none;
  }
  /* A quarter ring of the outline (radii 7–8px), filled with the content
     colour outside it. The 8px box ends on the tab's side border, so the
     ring's top meets that border's 1px column exactly and its fill covers
     the border below the curve; the ring's bottom meets the bar's line. */
  .dock :global(.dv-tabs-container > .dv-tab.dv-active-tab::before) {
    left: -8px;
    background: radial-gradient(circle at 0 0, transparent 6.6px, var(--tab-outline) 7.2px, var(--tab-outline) 7.8px, var(--bg) 8.4px);
  }
  .dock :global(.dv-tabs-container > .dv-tab.dv-active-tab::after) {
    right: -8px;
    background: radial-gradient(circle at 100% 0, transparent 6.6px, var(--tab-outline) 7.2px, var(--tab-outline) 7.8px, var(--bg) 8.4px);
  }
  .dock :global(*) {
    pointer-events: none;
  }
  .dock :global(.dv-tabs-and-actions-container),
  .dock :global(.dv-tabs-and-actions-container *),
  .dock :global(.dv-sash),
  .dock :global(.html-view),
  .dock :global(.html-view *),
  /* Controls a hybrid view lays over its canvas (the composition toolbar). */
  .dock :global(.canvas-ui),
  .dock :global(.canvas-ui *),
  .dock :global(.dv-tabs-overflow-dropdown-root),
  .dock :global(.dv-tabs-overflow-dropdown-root *),
  .dock.dragging :global(*) {
    pointer-events: auto;
  }

  /* HTML views: a page in the theme's background, scrolling, inside their tab. */
  .dock :global(.html-view) {
    box-sizing: border-box;
    height: 100%;
    overflow: auto;
    padding: 12px;
    background: var(--bg);
    display: flex;
    flex-direction: column;
    gap: 8px;
    color: var(--fg);
    font-size: var(--text-lg);
  }
  .dock :global(.html-view .row) {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .dock :global(.html-view .small),
  .dock :global(.html-view .hint) {
    font-size: var(--text-md);
    margin: 0;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .dock :global(.html-view .error) {
    color: var(--danger);
    font-size: var(--text-md);
    margin: 0;
  }
  .dock :global(.html-view p) {
    margin: 0;
  }
</style>
