<script lang="ts">
  // The timeline of a text (plans/notes/steps-and-time.md): the ruler counts
  // its steps, one press of an arrow key each, and knows of no seconds. What
  // the steps change lies across them as blocks, a row for each property, so
  // one can go on while others come and go. Chapters and paragraphs are the
  // brackets underneath. Press or drag on the ruler to go there, a block's end
  // to let it go on until another step. With the pointer over it, ← and → go a
  // step, ↑ and ↓ a paragraph.
  import { onDestroy } from "svelte";
  import type { Told } from "../../narrative/telling.svelte";
  import Segmented from "../../lib/ui/Segmented.svelte";

  let { told, onSeconds }: { told: Told; onSeconds: () => void } = $props();

  const NAMES = 160, ROW = 26;
  let width = $state(0), scroller: HTMLDivElement | undefined = $state();
  const count = $derived(told.steps.length), cell = $derived(Math.max(44, Math.floor((width - NAMES - 12) / Math.max(1, count))));
  const at = $derived((told.here < 0 ? 0 : told.here + told.far.to) * cell);
  const blocks = $derived(told.changes.filter((c) => c.end > c.start));
  const rows = $derived([...new Set(blocks.map((c) => c.what))].sort((a, b) => a.split(".")[0].localeCompare(b.split(".")[0])).map((what, i, all) => {
    const [thing, ...of] = what.split("."), first = i === 0 || all[i - 1].split(".")[0] !== thing;
    return { what, thing: first ? thing : "", of: of.join("."), blocks: blocks.filter((c) => c.what === what) };
  }));
  // A paragraph of one step is on the ruler already.
  const parts = $derived(told.parts.filter((p) => p.level < 7 || p.end - p.start > 1));
  const levels = $derived([...new Set(parts.map((p) => p.level))].sort((a, b) => b - a));

  // The place that is read stays in sight.
  $effect(() => {
    const el = scroller;
    if (!el) return;
    const x = at, seen = el.clientWidth - NAMES;
    if (x < el.scrollLeft || x > el.scrollLeft + seen - cell) el.scrollTo({ left: Math.max(0, x - seen / 3), behavior: told.far.in ? "smooth" : "auto" });
  });

  // A step plays from its own beginning, wherever the last one had come to.
  let head: HTMLDivElement | undefined = $state();
  $effect(() => {
    const to = `translateX(${at}px)`;
    head?.animate([{ transform: told.far.in ? `translateX(${told.here * cell}px)` : to }, { transform: to }], { duration: told.far.in * 1000, fill: "forwards" });
  });

  const place = (e: PointerEvent, el: Element) => {
    const x = Math.max(0, Math.min(count - 1e-6, (e.clientX - el.getBoundingClientRect().left) / cell));
    return { n: Math.floor(x), far: x % 1 };
  };
  /** Follows a press until it is let go: `move` for each place, `done` at the end, with whether it was moved at all. */
  function follow(e: PointerEvent, ruler: Element, move: (p: { n: number; far: number }) => void, done: (p: { n: number; far: number }, moved: boolean) => void) {
    if (e.button !== 0) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement, x0 = e.clientX;
    let moved = false;
    el.setPointerCapture(e.pointerId);
    const go = (x: PointerEvent) => { moved ||= Math.abs(x.clientX - x0) > 3; if (moved) move(place(x, ruler)); };
    const up = (x: PointerEvent) => { el.removeEventListener("pointermove", go); done(place(x, ruler), moved); };
    el.addEventListener("pointermove", go);
    el.addEventListener("lostpointercapture", up as EventListener, { once: true });
  }
  let track: HTMLDivElement | undefined = $state();
  const scrub = (e: PointerEvent) => track && follow(e, track, (p) => told.stand(p.n, p.far), (p, moved) => moved || told.go(p.n));
  let pulled: { block: object; end: number } | null = $state(null);
  const pull = (e: PointerEvent, b: { start: number; end: number }) => {
    e.stopPropagation();
    if (track) follow(e, track, (p) => (pulled = { block: b, end: Math.max(b.start, p.n) + 1 }), () => {
      if (pulled && pulled.end !== b.end) told.until(b.start, pulled.end - 1);
      pulled = null;
    });
  };

  let over = false;
  const key = (e: KeyboardEvent) => {
    const t = e.target as HTMLElement | null;
    if (!over || e.metaKey || e.ctrlKey || e.altKey || t?.isContentEditable || /^(INPUT|TEXTAREA)$/.test(t?.tagName ?? "")) return;
    const does = { ArrowRight: () => told.step(1), ArrowLeft: () => told.step(-1), ArrowDown: () => told.part(1), ArrowUp: () => told.part(-1), Home: () => told.stand(-1, 1), End: () => told.stand(count - 1, 1) }[e.key];
    if (!does) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    does();
  };
  window.addEventListener("keydown", key, true);
  onDestroy(() => window.removeEventListener("keydown", key, true));
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="steps-timeline canvas-ui" data-steps-timeline bind:clientWidth={width} onpointerenter={() => (over = true)} onpointerleave={() => (over = false)}>
  <div class="scroll" bind:this={scroller}>
    <div class="all" style:width="{NAMES + cell * count + 12}px">
      <div class="top">
        <div class="corner"><Segmented inline label="What the timeline counts" items={[{ value: "steps", label: "Steps" }, { value: "seconds", label: "Seconds" }]} value="steps" onChange={(v) => v === "seconds" && onSeconds()} /></div>
        <div class="ruler" bind:this={track} onpointerdown={scrub}>
          {#each told.steps as s, n (n)}
            <span class="tick" class:here={n === told.here} class:wrong={s.errors.length} style:left="{n * cell}px" style:width="{cell}px" title={s.errors.length ? s.errors.join("\n") : s.words}><b>{n + 1}</b><span>{s.words}</span></span>
          {/each}
        </div>
      </div>
      {#each rows as r (r.what)}
        <div class="row" class:first={r.thing} style:height="{ROW}px">
          <div class="name" title={r.what}><b>{r.thing}</b><span>{r.of}</span></div>
          <div class="lane">
            {#each r.blocks as b (b)}
              {@const end = pulled?.block === b ? pulled.end : b.end}
              <button class="block" class:held={b.held} class:past={b.end <= told.here} style:left="{b.start * cell + 2}px" style:width="{(end - b.start) * cell - 4}px" title="{b.what} → {b.to}, {end - b.start > 1 ? `from step ${b.start + 1} to the end of ${end}` : `in step ${b.start + 1}`}" onclick={() => told.go(b.start)}>
                <span>{b.to}</span><span class="end" onpointerdown={(e) => pull(e, b)} onclick={(e) => e.stopPropagation()} title="Drag to let it go on until another step"></span>
              </button>
            {/each}
          </div>
        </div>
      {/each}
      <div class="grow"></div>
      <div class="parts">
        <div class="corner"></div>
        <div class="lanes">
          {#each levels as level (level)}
            <div class="part-row">
              {#each parts.filter((p) => p.level === level) as p (p.start + p.title)}
                <span class="part" class:chapter={level < 7} style:left="{p.start * cell + 2}px" style:width="{(p.end - p.start) * cell - 4}px" title={p.title}>{p.title}</span>
              {/each}
            </div>
          {/each}
        </div>
      </div>
      <div class="head" bind:this={head} style:left="{NAMES}px"></div>
    </div>
  </div>
</div>

<style>
  .steps-timeline {
    position: absolute;
    inset: 0;
    background: var(--bg-timeline);
    color: var(--fg);
    pointer-events: auto;
    user-select: none;
    font-size: var(--text-sm);
  }
  .scroll {
    position: absolute;
    inset: 0;
    overflow: auto;
  }
  .all {
    position: relative;
    min-width: 100%;
    min-height: 100%;
    display: flex;
    flex-direction: column;
  }
  .top,
  .parts {
    position: sticky;
    z-index: 3;
    display: flex;
    background: var(--bg-timeline);
  }
  .top {
    top: 0;
    border-bottom: 1px solid var(--border);
  }
  .parts {
    bottom: 0;
    padding: 4px 0;
  }
  .grow {
    flex: 1;
  }
  .corner,
  .name {
    position: sticky;
    left: 0;
    z-index: 2;
    flex: none;
    width: 160px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    background: var(--bg-timeline);
    border-right: 1px solid var(--border);
  }
  .ruler {
    position: relative;
    flex: 1;
    height: 40px;
    cursor: pointer;
    touch-action: none;
  }
  .tick {
    position: absolute;
    top: 0;
    bottom: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    justify-content: center;
    padding: 0 6px;
    border-left: 1px solid var(--border);
    color: var(--fg-faint);
    overflow: hidden;
    white-space: nowrap;
  }
  .tick b {
    font-weight: 500;
    color: var(--fg-muted);
    font-variant-numeric: tabular-nums;
  }
  .tick span,
  .block span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tick:hover {
    background: var(--hover);
  }
  .tick.here {
    background: var(--accent-soft);
    color: var(--fg-muted);
  }
  .tick.wrong b {
    color: var(--danger);
  }
  .row {
    position: relative;
    display: flex;
    flex: none;
  }
  .row.first {
    border-top: 1px solid var(--border);
  }
  .name b {
    font-weight: 600;
  }
  .name span {
    color: var(--fg-muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .lane,
  .lanes {
    position: relative;
    flex: 1;
  }
  .block {
    position: absolute;
    top: 3px;
    bottom: 3px;
    display: flex;
    align-items: center;
    padding: 0 10px 0 7px;
    border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    color: var(--fg);
    font: inherit;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    cursor: pointer;
  }
  .block:hover {
    border-color: var(--accent);
  }
  .block:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  /* It goes on by itself for as long: nothing in it is on its way to an end. */
  .block.held {
    border-style: dashed;
    background: repeating-linear-gradient(115deg, var(--accent-soft) 0 6px, transparent 6px 12px);
  }
  .block.past {
    color: var(--fg-muted);
  }
  .end {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 8px;
    cursor: ew-resize;
    touch-action: none;
  }
  .part-row {
    position: relative;
    height: 20px;
  }
  .part {
    position: absolute;
    box-sizing: border-box;
    padding: 2px 5px 0;
    border: 1px solid var(--border-strong);
    border-bottom: 0;
    border-top-width: 2px;
    height: 18px;
    color: var(--fg-faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .part.chapter {
    color: var(--fg);
    border-color: var(--fg-muted);
  }
  .head {
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 1;
    width: 0;
    border-left: 1.5px solid var(--accent);
    pointer-events: none;
  }
</style>
