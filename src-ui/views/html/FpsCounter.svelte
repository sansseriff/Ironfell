<script lang="ts">
  // A composition view's FPS readout, in its lower right corner: how many
  // frames per second this view rendered (src/view_rates.rs). Off by
  // default; the composition settings menu's "Show FPS" turns it on, kept
  // with the layout (the panel's `fps` parameter).
  import { onDestroy } from "svelte";
  import { Tooltip } from "bits-ui";
  import { frameStats } from "../../runtime/frame_stats.svelte";
  import { frameMode } from "../../runtime/frame_mode.svelte";
  import { settings } from "../../runtime/settings.svelte";
  import ChartColumn from "@lucide/svelte/icons/chart-column";
  import FrameModeGraph from "./FrameModeGraph.svelte";

  import FrameInspector from "./FrameInspector.svelte";
  import { isNativeHost } from "../../runtime/native_host";
  const recorder = __IRON_ENGINE__ === "retained" && !isNativeHost();

  let { panel }: { panel: string } = $props();

  const stop = frameStats.use();
  onDestroy(stop);

  const fps = $derived(frameStats.fps[panel]);
  const idle = $derived(fps !== undefined && fps < 0.5);
  // The worker canvas's frame mode (plans/rendering/worker-frame-hold.md §6g).
  // Normally shown only when it is worth knowing: late and half rate (warning
  // colour), and ahead while this view animates. In developer mode always,
  // including early and off, so it is plain whether frame modes are running.
  const modeLabel = $derived.by(() => {
    const m = frameMode.mode;
    if (settings.developer) return m;
    if (m === "late" || m === "half") return m;
    return m === "ahead" && fps !== undefined && fps >= 0.5 ? m : null;
  });
  const modeDetail = $derived.by(() => {
    const m = frameMode.mode;
    const what = m === "off" ? "Frame mode: off (frame modes are not running)"
      : m === "early" ? "Frame mode: early (targets the same frame as the page)"
      : m === "late" ? "Frame mode: late (targets one frame behind the page)"
      : m === "half" ? "Frame mode: half rate (canvas every second frame, steady)"
      : "Frame mode: ahead (between interactions: frames drawn for the frame they are shown at)";
    const n = frameMode.numbers;
    const last = frameMode.lastLate;
    // Hovering here ends the interaction (no input for 100 ms), so a late
    // mode has usually become ahead by the time this opens: keep its reason.
    const lastLate = last && m !== "late" ? `Last late (${new Date(last.at).toLocaleTimeString()}): ${last.reason}` : "";
    return [what, frameMode.reason, lastLate, n && m === "early" ? `Limit ${n.limit.toFixed(1)} ms · tick p75 ${n.tick.toFixed(1)} ms · page after p75 ${n.after.toFixed(1)} ms` : ""].filter(Boolean).join("\n");
  });
  // Developer mode: the frame modes' timeline above the readout (FrameModeGraph).
  const graphOpen = $derived(settings.developer && frameMode.graphPanel === panel);
  function toggleGraph(): void {
    frameMode.graphPanel = frameMode.graphPanel === panel ? null : panel;
  }
  const detail = $derived.by(() => {
    const b = frameStats.build;
    const lines = [
      `Engine ${__IRON_ENGINE__}`,
      modeDetail,
      "Frames this view rendered per second. A view renders only when what it shows changes.",
      frameStats.tick != null ? `Engine ticks/s ${frameStats.tick.toFixed(1)}` : "",
      b ? `Engine build ${b.profile} (opt ${b.opt}, ${b.simd ? "SIMD" : "no SIMD"})${b.fast ? "" : " - slow build"} · ${b.gfx}` : "",
      `Frontend ${__IRON_FRONTEND_VERSION__}`,
      frameStats.canvas ? `Canvas ${frameStats.canvas[0]}×${frameStats.canvas[1]} px` : "",
    ];
    return lines.filter(Boolean).join("\n");
  });
</script>

<!-- A Bits UI tooltip, not a `title`: the detail is re-read twice a second,
     and the browser closes (or never opens) a native tooltip whose text
     changes under the pointer. This one updates in place. -->
<Tooltip.Provider delayDuration={300}>
  <Tooltip.Root>
    <Tooltip.Trigger>
      {#snippet child({ props })}
        <div {...props} class="fps canvas-ui" class:idle data-fps={panel}>
          <span class="value">{fps === undefined ? "–" : fps.toFixed(0)}</span>
          <span class="unit">fps</span>
          {#if settings.developer}<span class="mode" data-engine={__IRON_ENGINE__}>{__IRON_ENGINE__}</span>{/if}
          {#if modeLabel}<span class="mode" class:warn={modeLabel === "late" || modeLabel === "half"} class:off={modeLabel === "off"} data-frame-mode={modeLabel}>{modeLabel}</span>{/if}
          {#if settings.developer && (recorder || frameMode.mode !== "off")}
            <button type="button" class="graph-toggle" class:on={graphOpen} aria-label={graphOpen ? "Hide the frame timeline" : "Show the frame timeline"} aria-pressed={graphOpen} data-frame-graph-toggle onclick={toggleGraph}>
              <ChartColumn size={13} strokeWidth={2} />
            </button>
          {/if}
        </div>
      {/snippet}
    </Tooltip.Trigger>
    <Tooltip.Portal>
      <Tooltip.Content class="ui-tooltip" side="top" align="end" sideOffset={6} data-fps-detail={panel}>{detail}</Tooltip.Content>
    </Tooltip.Portal>
  </Tooltip.Root>
</Tooltip.Provider>
{#if graphOpen}
  {#if recorder}<FrameInspector />{:else}<FrameModeGraph />{/if}
{/if}

<style>
  .fps {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: flex;
    align-items: baseline;
    gap: 3px;
    padding: 3px 7px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--raised);
    color: var(--fg);
    box-shadow: var(--menu-shadow);
    font-size: var(--text-sm);
    line-height: 1.3;
    font-variant-numeric: tabular-nums;
    user-select: none;
  }
  .value {
    min-width: 2ch;
    text-align: right;
    font-weight: 600;
  }
  .unit {
    color: var(--fg-muted);
  }
  .idle .value {
    color: var(--fg-faint);
  }
  .mode {
    margin-left: 3px;
    padding-left: 6px;
    border-left: 1px solid var(--border);
    color: var(--fg-muted);
  }
  .mode.warn {
    color: var(--warning);
    font-weight: 600;
  }
  .graph-toggle {
    display: inline-flex;
    align-items: center;
    align-self: center;
    margin: -2px -3px -2px 2px;
    padding: 2px;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--fg-muted);
    cursor: pointer;
  }
  .graph-toggle:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .graph-toggle:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  .graph-toggle.on {
    background: var(--active);
    color: var(--fg);
  }
  .mode.off {
    color: var(--fg-faint);
    text-decoration: line-through;
  }
</style>
