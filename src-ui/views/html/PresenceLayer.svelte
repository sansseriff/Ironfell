<script lang="ts">
  // Who else is in this 2D view (mission M1): peers' cursors and selection
  // bounds through this view's camera, and a chip per peer to follow their
  // view (opt-in; Escape, a press or wheel here, or other navigation stops
  // it). The active view publishes its camera and cursor. `view_camera` is
  // read after input, resize or focus at most 15 times a second, never idly.
  import { onDestroy, untrack } from "svelte";
  import Eye from "@lucide/svelte/icons/eye";
  import LocateFixed from "@lucide/svelte/icons/locate-fixed";
  import MousePointer2 from "@lucide/svelte/icons/mouse-pointer-2";
  import { controllerManager } from "../../controller-manager.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import { activeView } from "../active_view.svelte";
  import { follow, presence, publishView, releaseView, usePresence } from "../presence.svelte";
  import { boxInView, guestHue, guestName, inside, sameView, toComposition, toView, type Camera, type Point } from "../presence_map";

  let { panel }: { panel: string } = $props();
  const doc = controllerManager.docClient;
  onDestroy(usePresence());

  let root: HTMLDivElement;
  let cam = $state<Camera | null>(null);
  let size = $state({ width: 0, height: 0 });
  let cursor = $state<Point | null>(null);
  let client: { x: number; y: number } | null = null;
  /** The cameras following set last and before: a read matching neither
   *  (a reply may predate the newest set) means the person moved the view. */
  let applied: Camera | null = null, prior: Camera | null = null;
  const active = $derived(activeView.panel === panel);

  async function read() {
    try {
      const r = await doc.command<{ ok: boolean; composition: string | null; x: number; y: number; zoom: number }>({ op: "view_camera", panel });
      const next = r.ok && r.composition ? { composition: r.composition, x: r.x, y: r.y, zoom: r.zoom } : null;
      if (presence.following !== null && applied && !sameView(applied, next) && !sameView(prior, next)) stopFollowing();
      if (!sameView(cam, next)) cam = next;
    } catch {
      cam = null; // no engine session, or an engine without `view_camera`
    }
    track();
  }

  // Input-driven reads: one trailing frame after the event so the engine has
  // applied it, throttled to 15 Hz, plus one late read when input stops.
  let due: ReturnType<typeof setTimeout> | undefined, tail: ReturnType<typeof setTimeout> | undefined;
  let frame = 0, lastRead = 0;
  function refresh() {
    if (due || frame || document.hidden) return;
    due = setTimeout(() => {
      due = undefined;
      frame = requestAnimationFrame(() => {
        frame = 0;
        lastRead = performance.now();
        void read();
      });
    }, Math.max(0, lastRead + 1000 / 15 - performance.now()));
  }
  function poke() {
    refresh();
    clearTimeout(tail);
    tail = setTimeout(refresh, 150);
  }

  /** The cursor in composition units, while it is over this view. */
  function track() {
    const r = root?.getBoundingClientRect();
    const over = !!r && !!client && inside(r, client.x, client.y);
    const next = over && cam ? toComposition({ x: client!.x - r!.left, y: client!.y - r!.top }, cam, size) : null;
    if (next?.x !== cursor?.x || next?.y !== cursor?.y) cursor = next;
  }

  function stopFollowing() {
    follow(null);
    applied = prior = null;
  }

  const mine = (e: Event) => !(e.target as Element | null)?.closest?.("[data-presence-peers]");
  const inView = (e: MouseEvent) => !!root && inside(root.getBoundingClientRect(), e.clientX, e.clientY);
  function onPointer(e: PointerEvent) {
    client = { x: e.clientX, y: e.clientY };
    if (e.type === "pointerdown" && inView(e) && mine(e) && presence.following !== null && active) stopFollowing();
    if (e.buttons || e.type !== "pointermove") poke(); // a drag may pan
    track();
  }
  function onWheel(e: WheelEvent) {
    if (!inView(e)) return;
    if (active && presence.following !== null) stopFollowing();
    poke();
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape" && presence.following !== null) {
      stopFollowing();
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    poke(); // zoom keys
  }
  // A hidden page neither follows nor asks the engine for bounds.
  let shown = $state(!document.hidden);
  const onShow = () => { shown = !document.hidden; poke(); };
  const listeners: [EventTarget, string, (e: any) => void, AddEventListenerOptions][] = [
    [window, "pointermove", onPointer, { capture: true }], [window, "pointerdown", onPointer, { capture: true }],
    [window, "pointerup", onPointer, { capture: true }], [window, "wheel", onWheel, { capture: true, passive: true }],
    [window, "keydown", onKey, { capture: true }], [window, "focus", onShow, {}], [document, "visibilitychange", onShow, {}],
  ];
  $effect(() => {
    for (const [t, type, f, o] of listeners) t.addEventListener(type, f, o);
    const observer = new ResizeObserver(([entry]) => {
      size = { width: entry.contentRect.width, height: entry.contentRect.height };
      poke();
    });
    observer.observe(root);
    return () => {
      for (const [t, type, f, o] of listeners) t.removeEventListener(type, f, o);
      observer.disconnect();
      clearTimeout(due);
      clearTimeout(tail);
      cancelAnimationFrame(frame);
    };
  });

  // Only the active view speaks for this client.
  $effect(() => {
    if (!active) return;
    publishView(panel, cam, cursor);
    return () => releaseView(panel);
  });
  $effect(() => {
    if (active) untrack(poke);
  });

  const followed = $derived(presence.following === null ? null : presence.peers.find((p) => p.client === presence.following) ?? null);
  // Follow: put this view where the followed peer's is, if it shows the same
  // composition. A view already there (within half a pixel) is left alone,
  // so two clients following each other settle.
  $effect(() => {
    const v = followed?.view;
    if (!active || !v || !cam || v.composition !== cam.composition || !shown || sameView(cam, v)) return;
    [prior, applied] = [applied, { ...v }];
    const set = { op: "view_camera_set" as const, panel, composition: v.composition, x: v.x, y: v.y, zoom: v.zoom };
    void doc.command<{ ok: boolean }>(set).then((r) => {
      if (r?.ok) poke();
      else applied = prior;
    }, () => {});
  });

  // Peers looking at this composition, and the bounds of what they selected.
  const here = $derived(cam ? presence.peers.filter((p) => p.view?.composition === cam!.composition) : []);
  const wanted = $derived([...new Set(here.flatMap((p) => p.selection))].slice(0, 200).sort().join(" "));
  let bounds = $state<Record<string, [number, number, number, number] | null>>({});
  $effect(() => {
    const ids = wanted;
    void doc.version; // an edit moves them
    if (!ids || !shown) return void (bounds = {});
    let live = true;
    const query = { op: "spatial_query" as const, query_json: JSON.stringify({ ids: ids.split(" "), visiblePanel: panel }) };
    const t = setTimeout(() => doc.command<typeof bounds>(query).then((r) => { if (live && r && !("ok" in r)) bounds = r; }, () => {}), 1000 / 15);
    return () => { live = false; clearTimeout(t); };
  });
  const color = (client: number) => `hsl(${guestHue(client)} 80% 50%)`;
</script>

<div class="presence" bind:this={root} data-presence-layer={panel} data-presence-active={active} data-presence-composition={cam?.composition ?? ""}>
  {#if cam}
    {#each here as p (p.client)}
      {#each p.selection as id (id)}
        {@const b = bounds[id]}
        {#if b}
          {@const box = boxInView(b, cam, size)}
          <div class="selection" data-presence-selection={p.client} data-node={id} style:--peer={color(p.client)} style:left="{box.left}px" style:top="{box.top}px" style:width="{box.width}px" style:height="{box.height}px"></div>
        {/if}
      {/each}
      {#if p.cursor}
        {@const at = toView(p.cursor, cam, size)}
        <div class="cursor" data-presence-cursor={p.client} style:--peer={color(p.client)} style:transform="translate({at.x}px, {at.y}px)">
          <MousePointer2 size={16} strokeWidth={1.75} />
          <span class="name">{guestName(p.client)}</span>
        </div>
      {/if}
    {/each}
  {/if}
  {#if followed && active}
    <div class="frame" data-presence-following={followed.client} style:--peer={color(followed.client)}></div>
  {/if}
  {#if presence.peers.length}
    <div class="peers canvas-ui" data-presence-peers>
      {#each presence.peers as p (p.client)}
        {@const on = presence.following === p.client}
        {@const elsewhere = !p.view || (cam && p.view.composition !== cam.composition)}
        <Button small variant="outline" class="peer" aria-pressed={on} data-presence-peer={p.client} data-following={on}
          title={on ? `Stop following ${guestName(p.client)} (Esc)` : elsewhere ? `${guestName(p.client)} is in another view; follow anyway` : `Follow ${guestName(p.client)}`}
          onclick={() => (stopFollowing(), on || follow(p.client))}>
          <span class="dot" style:background={color(p.client)}></span>
          {guestName(p.client)}
          {#if on}<LocateFixed size={14} />{:else}<Eye size={14} />{/if}
        </Button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .presence { position: absolute; inset: 0; overflow: hidden; pointer-events: none; }
  .selection { position: absolute; box-sizing: border-box; border: 1.5px solid var(--peer); border-radius: 2px; }
  .cursor { position: absolute; left: 0; top: 0; display: flex; align-items: flex-start; gap: 2px; color: var(--peer); }
  .cursor :global(svg) { fill: var(--peer); stroke: var(--bg); }
  .name { margin-top: 12px; padding: 1px 5px; border-radius: 4px; background: var(--peer); color: white; font-size: 11px; white-space: nowrap; }
  .frame { position: absolute; inset: 0; border: 2px solid var(--peer); }
  .peers { position: absolute; left: 8px; bottom: 8px; display: flex; flex-wrap: wrap; gap: 4px; }
  .peers :global(.peer) { background: var(--bg); }
  .peers :global(.peer[aria-pressed="true"]) { border-color: var(--accent); }
  .dot { width: 8px; height: 8px; border-radius: 50%; }
</style>
