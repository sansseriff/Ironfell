<script lang="ts">
  // The timeline's transport (plans/specs/timeline.md §5, §6, §12), in the
  // corner of its DOM column (TimelinePanel.svelte) over the ruler: play and
  // pause, back to the start, loop, fit, auto-keyframe, and the time. The
  // playhead is the focused page's session clock (`clock_read`, `clock_set`;
  // each page has its own, EN-20, named in the time's tooltip): never
  // saved, never undone. Typing a time in the readout seeks. With the pointer over
  // the timeline its keys are the transport's: Space plays and pauses, Home
  // and End go to 0 and to the last clip's end, ← and → step a frame
  // (1/30 s; with Shift, 1 s), I and O set the loop's ends at the playhead,
  // F fits the clips. Shift+K (anywhere but a text field) toggles
  // auto-keyframe, Figma's key: while it is on, a drag on an object keys it
  // at the playhead (§12.2), and the canvas views wear a red frame.
  import { onDestroy } from "svelte";
  import Play from "@lucide/svelte/icons/play";
  import Pause from "@lucide/svelte/icons/pause";
  import SkipBack from "@lucide/svelte/icons/skip-back";
  import Repeat from "@lucide/svelte/icons/repeat";
  import Maximize from "@lucide/svelte/icons/maximize-2";
  import CircleDot from "@lucide/svelte/icons/circle-dot";
  import { controllerManager } from "../../controller-manager.svelte";
  import Button from "../../lib/ui/Button.svelte";
  import IconButton from "../../lib/ui/IconButton.svelte";
  import TextInput from "../../lib/ui/TextInput.svelte";

  const doc = controllerManager.docClient;

  /** The timeline view's box, and whether the pointer is over it. */
  let { area, over }: { area: () => DOMRect | undefined; over: () => boolean } = $props();

  type Clock = { ok: boolean; page_name?: string; t: number; playing: boolean; autokey: boolean; rate: number; end: number; loop_in: number; loop_out: number; cues: { id: string; start: number }[] };
  let clock: Clock = $state({ ok: false, page_name: "", t: 0, playing: false, autokey: false, rate: 1, end: 0, loop_in: 0, loop_out: 0, cues: [] });
  const looping = $derived(clock.loop_out > clock.loop_in);
  let editing = $state(false);
  let draft = $state("");

  async function read() {
    if (writes) return;
    try {
      const r = await doc.command({ op: "clock_read" });
      if (r.ok) clock = r;
    } catch {
      // No engine session yet.
    }
  }
  // Applied here first, so keys pressed faster than a round trip build on
  // each other (End then ← is a frame before the end).
  let writes = 0;
  async function set(fields: Record<string, number | boolean>) {
    clock = { ...clock, ...fields };
    writes++;
    try {
      await doc.command({ op: "clock_set", fields: JSON.stringify(fields) });
    } finally {
      writes--;
    }
    if (!writes) await read();
  }
  // Polled while it plays, though the rest of the panel holds still: the player advances the clock without telling the shell, and a
  // drag on the playhead is a gesture in the engine.
  const timer = setInterval(() => doc.motion !== "drag" && read(), 100);
  read();

  // What a text plays is brought into sight; who scrubs here sees it already.
  let told = "";
  $effect(() => {
    const cue = clock.cues.findLast((c) => c.start <= clock.t + 1e-6)?.id ?? "", r = area();
    if (cue === told || !r || (over() && !clock.playing)) return;
    told = cue;
    if (cue) show(cue, r);
  });
  const show = (of: string, r: DOMRect) => void doc.command({ op: "timeline_axis", fields: JSON.stringify({ show: of, width: r.width, height: r.height }) });
  // And the rows of what is picked elsewhere.
  $effect(() => {
    const of = doc.selection[0], r = area();
    if (of && r && clock.cues.length && !over()) show(of, r);
  });

  const FRAME = 1 / 30;
  function fit() {
    const r = area();
    if (r) doc.command({ op: "timeline_axis", fields: JSON.stringify({ fit: r.width }) });
  }
  const toggleAutokey = () => set({ autokey: !clock.autokey });
  function toggleLoop() {
    if (looping) set({ loop_in: 0, loop_out: 0 });
    else set({ loop_in: 0, loop_out: clock.end });
  }
  // Captured before the engine's own key handling, and only with the
  // pointer over the timeline and no text field focused.
  const onKey = (e: KeyboardEvent) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const t = e.target as HTMLElement | null;
    if (document.querySelector('[role="dialog"][data-state="open"], [role="alertdialog"][data-state="open"]')) return;
    if (t && (t.isContentEditable || t.tagName === "INPUT" || t.tagName === "TEXTAREA")) return;
    if (e.key.toLowerCase() === "k" && e.shiftKey) {
      e.preventDefault();
      e.stopImmediatePropagation();
      toggleAutokey();
      return;
    }
    if (!over()) return;
    // Where a text has cues, ← and → go through them (NarrativeView).
    if (clock.cues.length && !e.shiftKey && e.key.startsWith("Arrow")) return;
    const step = e.shiftKey ? 1 : FRAME;
    const actions: Record<string, () => void> = {
      " ": toggle,
      home: () => set({ t: 0, playing: false }),
      end: () => set({ t: clock.end, playing: false }),
      arrowleft: () => set({ t: Math.max(0, clock.t - step), playing: false }),
      arrowright: () => set({ t: clock.t + step, playing: false }),
      i: () => set({ loop_in: clock.t, loop_out: Math.max(clock.loop_out, clock.t) }),
      o: () => set({ loop_out: clock.t, loop_in: Math.min(clock.loop_in, clock.t) }),
      f: fit,
    };
    const act = actions[e.key.toLowerCase()];
    if (!act) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    act();
  };
  window.addEventListener("keydown", onKey, true);
  onDestroy(() => {
    clearInterval(timer);
    window.removeEventListener("keydown", onKey, true);
  });

  const fmt = (t: number) => {
    const m = Math.floor(t / 60);
    const s = t - m * 60;
    return `${m}:${s.toFixed(2).padStart(5, "0")}`;
  };
  function toggle() {
    // Play from the start again once the end has been reached.
    if (!clock.playing && clock.end > 0 && clock.t >= clock.end - 1e-6) set({ t: 0, playing: true });
    else set({ playing: !clock.playing });
  }
  function seek(text: string) {
    const parts = text.trim().split(":").map(Number);
    const t = parts.length === 2 ? parts[0] * 60 + parts[1] : parts[0];
    if (Number.isFinite(t) && t >= 0) set({ t });
  }
</script>

<div class="transport" role="toolbar" aria-label="Transport">
  <div class="buttons">
    <IconButton icon={SkipBack} label="Back to start" title="Back to start (Home)" onclick={() => set({ t: 0 })} />
    <IconButton icon={clock.playing ? Pause : Play} label={clock.playing ? "Pause" : "Play"} title={clock.playing ? "Pause (Space)" : "Play (Space)"} onclick={toggle} />
    <IconButton icon={Repeat} label="Loop" title={looping ? "Loop off" : "Loop every clip (I, O set its ends)"} pressed={looping} onPressedChange={toggleLoop} />
    <IconButton icon={Maximize} label="Fit" title="Fit the clips (F)" onclick={fit} />
    <IconButton icon={CircleDot} label="Auto-keyframe" title={clock.autokey ? "Turn off auto-keyframe (⇧K)" : "Turn on auto-keyframe (⇧K): a drag keys the object at the playhead"} pressed={clock.autokey} onPressedChange={toggleAutokey} class="autokey" data-action="autokey" />
  </div>
  <div class="time-row">
    {#if editing}
      <!-- svelte-ignore a11y_autofocus -->
      <TextInput
        class="time"
        autofocus
        aria-label="Seek to time"
        bind:value={draft}
        onkeydown={(e: KeyboardEvent) => {
          if (e.key === "Enter") {
            seek(draft);
            editing = false;
          } else if (e.key === "Escape") editing = false;
        }}
        onblur={() => (editing = false)}
      />
    {:else}
      <Button
        class="time"
        title={clock.page_name ? `${clock.page_name}'s playhead (each page has its own; pages it embeds play in step, and hidden it holds where it is). Type a time to seek` : "Type a time to seek"}
        onclick={() => {
          draft = clock.t.toFixed(2);
          editing = true;
        }}>{fmt(clock.t)}</Button
      >
    {/if}
    <span class="end">/ {fmt(clock.end)}</span>
  </div>
</div>

<style>
  .transport {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 4px;
    height: 100%;
    padding: 0 8px;
    user-select: none;
    font-variant-numeric: tabular-nums;
  }
  .buttons,
  .time-row {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  /* The readout and the field it turns into are the same box: a compact
     control, so typing a time does not move anything. */
  .transport :global(.time) {
    width: 72px;
    min-height: var(--control-h-sm);
    height: var(--control-h-sm);
    padding: 0 8px;
    justify-content: flex-start;
    font-size: var(--text-md);
  }
  .transport :global(button.time) {
    cursor: text;
  }
  /* Auto-keyframe on: the record colour, as the canvas frame is. */
  .transport :global(.autokey[data-state="on"]) {
    background: color-mix(in srgb, var(--record) 20%, transparent);
    color: var(--record);
  }
  .end {
    white-space: nowrap;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
</style>
