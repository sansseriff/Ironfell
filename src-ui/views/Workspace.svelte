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
  import { windowCorners } from "../runtime/window_chrome";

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
  // The window has no title bar (runtime/window_chrome.ts): its top row is
  // the dock's, and the platform's controls take a corner of it (macOS's
  // traffic lights the top left, Windows' and Linux's buttons the top
  // right). Each group whose top edge is the window's makes room: a header
  // row at its top pads itself by exactly how far the corner reaches into
  // it (`--corner-inset-left/right`), and the view strip under the traffic
  // lights starts a row lower (`--corner-rail`). A group with no header row
  // there (a canvas view, the inspector) starts its content a row lower
  // (`--corner-push`). Any layout works, whichever group is in the corner.
  const TOP_ROWS = ".dv-tabs-and-actions-container, .ui-panel-header, [data-top-row]";
  function fitCorners() {
    const corners = windowCorners();
    const px = (n: number) => (n > 0 ? `${Math.round(n)}px` : "");
    const set = (e: HTMLElement, name: string, value: string) => {
      if (e.style.getPropertyValue(name) !== value) value ? e.style.setProperty(name, value) : e.style.removeProperty(name);
    };
    for (const group of el.querySelectorAll<HTMLElement>(".dv-groupview")) {
      const box = group.getBoundingClientRect();
      const atTop = !!corners && box.height > 0 && box.top < 1;
      const left = atTop ? Math.max(0, corners!.left - box.left) : 0;
      const right = atTop ? Math.max(0, box.right - (innerWidth - corners!.right)) : 0;
      const pushed = parseFloat(group.style.getPropertyValue("--corner-push")) || 0;
      // The header rows at the group's top edge (below its push, if pushed).
      const rows = [...group.querySelectorAll<HTMLElement>(TOP_ROWS)].filter((row) => {
        const r = row.getBoundingClientRect();
        return r.height > 0 && Math.abs(r.top - box.top - pushed) < 1.5;
      });
      for (const row of group.querySelectorAll<HTMLElement>(TOP_ROWS)) {
        const r = row.getBoundingClientRect();
        const mine = (left || right) && rows.includes(row);
        set(row, "--corner-inset-left", mine && left ? px(corners!.left - r.left) : "");
        set(row, "--corner-inset-right", mine && right ? px(r.right - (innerWidth - corners!.right)) : "");
      }
      const headed = rows.length > 0;
      set(group, "--corner-push", (left || right) && !headed ? px(corners!.band) : "");
      for (const strip of group.querySelectorAll<HTMLElement>(".view-strip")) {
        set(strip, "--corner-rail", left && headed && strip.getBoundingClientRect().left < corners!.left ? px(corners!.band) : "");
      }
    }
  }
  const scheduleClip = () => { if (!clipFrame) clipFrame = requestAnimationFrame(() => { clipTabs(); fitCorners(); }); };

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
  /** The view the user works in. The canvas lies under them all, so a press on
   *  it goes by place; a menu or a picker outside any view belongs to the last. */
  function usePanel(e: Event) {
    const doc = controllerManager.docClient;
    const target = e.target as Element;
    const view = target.closest?.<HTMLElement>("[data-view]");
    if (view) doc.usePanel(view.dataset.view);
    else if (e instanceof PointerEvent && target.id === "engine-canvas") {
      const under = [...document.querySelectorAll<HTMLElement>("[data-view]")].find((v) => {
        const r = v.getBoundingClientRect();
        return e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom;
      });
      doc.usePanel(under?.dataset.view);
    }
  }
  let clipObservers: { disconnect(): void }[] = [];

  // The canvas hears ⌘Z itself, and a text its own. With the focus on neither (a value was just set in the Inspector) it would be nobody's.
  function undoKey(e: KeyboardEvent) {
    const at = document.activeElement;
    if (e.defaultPrevented || !(e.metaKey || e.ctrlKey) || e.altKey || e.key.toLowerCase() !== "z" || (at && at !== document.body && at.tagName !== "BUTTON")) return;
    e.preventDefault();
    if (e.shiftKey) controllerManager.docClient.redo();
    else controllerManager.docClient.undo();
  }

  onMount(() => {
    api = createWorkspace(el);
    api.onDidLayoutChange(scheduleClip);
    api.onDidActivePanelChange(scheduleClip);
    el.addEventListener("scroll", scheduleClip, true);
    el.addEventListener("pointerdown", guardSashDrag, true);
    window.addEventListener("pointerdown", usePanel, true);
    window.addEventListener("focusin", usePanel, true);
    const resize = new ResizeObserver(scheduleClip);
    resize.observe(el);
    // Only tab strips' own changes, and header rows arriving (a view mounts
    // after its group is laid out): not every edit inside an HTML view.
    const tabs = new MutationObserver((changes) => {
      if (changes.some((c) => (c.target as Element).closest?.(".dv-tabs-and-actions-container")
        || [...c.addedNodes].some((n) => n instanceof Element && (n.matches(TOP_ROWS) || !!n.querySelector(TOP_ROWS))))) scheduleClip();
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
    window.removeEventListener("pointerdown", usePanel, true);
    window.removeEventListener("focusin", usePanel, true);
    document.removeEventListener("pointerup", stop, true);
    document.removeEventListener("pointercancel", stop, true);
    destroyWorkspace();
    api?.dispose();
  });
</script>

<svelte:window onkeydown={undoKey} />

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
    padding-left: var(--corner-inset-left, 0px);
    padding-right: var(--corner-inset-right, 0px);
  }
  /* A group in a window corner with no header row there: its content starts
     below the corner (fitCorners). */
  .dock :global(.dv-groupview) {
    box-sizing: border-box;
    padding-top: var(--corner-push, 0px);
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
</style>
