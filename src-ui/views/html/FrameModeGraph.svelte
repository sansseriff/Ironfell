<script lang="ts">
  // The frame modes' timeline (plans/rendering/worker-frame-hold.md §6j),
  // opened from the FPS readout in developer mode. One column per page
  // frame, newest at the right: the worker's tick (where it ran after the
  // vsync, coloured by whether its frame made the page's frame), the hold's
  // cap, the mode beneath, page frames that missed their vsync, and mode
  // changes with their reasons. Drawn on a 2D canvas at the start of every
  // page frame (FrameHold calls `draw` from its rAF callback), all of it
  // redrawn, batched into a few paths per colour; no DOM changes per frame.
  import { onDestroy, onMount } from "svelte";
  import { frameMode } from "../../runtime/frame_mode.svelte";
  import { FRAMES, Outcome, Mode, MISSED, INTERACTING, GRACE, type FrameGraphSource } from "../../runtime/frame_log";

  /** Frames shown, and the layout in CSS px. */
  const SHOWN = 240;
  const W = 360, H = 176;
  const TEXT_H = 36, GRAPH_TOP = 40, GRAPH_H = 104, BAND_Y = GRAPH_TOP + GRAPH_H + 3, BAND_H = 4, LEGEND_Y = H - 9;
  const COL = W / SHOWN;

  let canvas: HTMLCanvasElement;
  let ctx: CanvasRenderingContext2D | null = null;
  let dpr = 1;
  type Colors = { bg: string; fg: string; muted: string; faint: string; ok: string; warn: string; danger: string; accent: string; border: string };
  let colors: Colors | null = null;
  let colorsAt = 0;

  function readColors(): Colors {
    const s = getComputedStyle(canvas);
    const v = (name: string) => s.getPropertyValue(name).trim() || "#888";
    return { bg: v("--raised"), fg: v("--fg"), muted: v("--fg-muted"), faint: v("--fg-faint"), ok: v("--ok"), warn: v("--warning"), danger: v("--danger"), accent: v("--accent"), border: v("--border") };
  }

  function size(): void {
    // The backing store follows the display's pixel ratio so lines stay crisp;
    // the panel itself is laid out in CSS px.
    dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(W * dpr);
    canvas.height = Math.round(H * dpr);
    ctx = canvas.getContext("2d");
  }

  const ms = (x: number) => (x >= 10 ? x.toFixed(0) : x.toFixed(1));

  function draw(src: FrameGraphSource): void {
    if (!ctx) return;
    const now = performance.now();
    if (!colors || now - colorsAt > 1000) { colors = readColors(); colorsAt = now; }
    if ((window.devicePixelRatio || 1) !== dpr) size();
    const c = colors, g = ctx!;
    const log = src.log;
    const n = Math.min(SHOWN, log.count - 1);
    const { estimate, after, limit, interval } = src.numbers();
    // Vertical scale: from one frame before the vsync to one after. A tick
    // started by pointer motion often runs before the vsync it is shown at.
    const span = Math.max(interval, 1);
    const y = (t: number) => GRAPH_TOP + GRAPH_H / 2 - Math.max(-span, Math.min(span, t)) / span * (GRAPH_H / 2);

    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = c.bg;
    g.fillRect(0, 0, W, H);

    // Paths per colour, filled once each.
    const tickOk = new Path2D(), tickMiss = new Path2D(), tickLate = new Path2D(), tickQuiet = new Path2D();
    const bandEarly = new Path2D(), bandLate = new Path2D(), bandAhead = new Path2D(), bandHalf = new Path2D();
    const grace = new Path2D(), missed = new Path2D(), cap = new Path2D();
    let early = 0, behind = 0, pageMissed = 0, capOpen = false;
    // Finished frames only: the newest (this frame's predecessor) is complete.
    for (let k = 0; k < n; k++) {
      const frame = log.count - 2 - k;
      const i = frame % FRAMES;
      const x = W - (k + 1) * COL;
      const mode = log.mode[i], flags = log.flags[i], out = log.outcome[i];
      (mode === Mode.Early ? bandEarly : mode === Mode.Late ? bandLate : mode === Mode.Half ? bandHalf : bandAhead).rect(x, BAND_Y, COL, BAND_H);
      if (flags & GRACE) grace.rect(x, GRAPH_TOP, COL, GRAPH_H);
      if (flags & MISSED) { missed.rect(x, GRAPH_TOP - 3, COL, 3); pageMissed++; }
      if (mode === Mode.Early && flags & INTERACTING && out !== Outcome.None) { early++; if (out === Outcome.Miss) behind++; }
      const start = log.tickStart[i], len = log.tickMs[i];
      if (!Number.isNaN(start) && !Number.isNaN(len)) {
        const top = y(start + len), bottom = y(start);
        const path = out === Outcome.Miss ? tickMiss : out === Outcome.Late ? tickLate : out === Outcome.Held || out === Outcome.Out ? tickOk : tickQuiet;
        path.rect(x, top, Math.max(COL - 0.5, 0.5), Math.max(1, bottom - top));
      }
      const cy = log.cap[i];
      if (!Number.isNaN(cy)) { if (capOpen) cap.lineTo(x + COL / 2, y(cy)); else cap.moveTo(x + COL / 2, y(cy)); capOpen = true; } else capOpen = false;
    }

    // Grid: the vsync, and a frame either side.
    g.fillStyle = c.border;
    g.fillRect(0, y(0), W, 1);
    g.fillRect(0, GRAPH_TOP, W, 0.5);
    g.fillRect(0, GRAPH_TOP + GRAPH_H, W, 1);
    g.font = "9px var(--font-ui, system-ui)";
    g.fillStyle = c.faint;
    g.fillText("vsync", 3, y(0) - 2);
    g.fillText(`+${ms(span)} ms`, 3, GRAPH_TOP + 9);
    g.globalAlpha = 0.12; g.fillStyle = c.accent; g.fill(grace); g.globalAlpha = 1;
    g.fillStyle = c.faint; g.fill(tickQuiet);
    g.fillStyle = c.muted; g.fill(tickOk);
    g.fillStyle = c.warn; g.fill(tickLate);
    g.fillStyle = c.danger; g.fill(tickMiss); g.fill(missed);
    g.strokeStyle = c.fg; g.lineWidth = 1; g.stroke(cap);
    g.fillStyle = c.ok; g.fill(bandEarly);
    g.fillStyle = c.warn; g.fill(bandLate);
    g.fillStyle = c.accent; g.fill(bandAhead);
    g.fillStyle = c.danger; g.fill(bandHalf);

    // Mode changes and disturbances: a line where each happened.
    g.font = "10px var(--font-ui, system-ui)";
    let label: { x: number; text: string; color: string } | null = null;
    for (const m of log.marks) {
      const k = log.count - 2 - m.frame;
      if (k < 0 || k >= n) continue;
      const x = W - (k + 1) * COL;
      const color = m.kind === "late" ? c.danger : m.kind === "early" ? c.ok : c.faint;
      g.fillStyle = color;
      g.fillRect(x, GRAPH_TOP, 1, GRAPH_H);
      label = { x, text: m.text, color };
    }
    if (label) {
      g.fillStyle = label.color;
      g.textAlign = label.x > W / 2 ? "right" : "left";
      g.fillText(label.text.length > 56 ? label.text.slice(0, 55) + "…" : label.text, label.x + (label.x > W / 2 ? -3 : 3), GRAPH_TOP + 10);
      g.textAlign = "left";
    }

    // Text: the numbers now, then what the mode is waiting for.
    const hz = Math.round(1000 / interval);
    g.font = "600 11px var(--font-ui, system-ui)";
    g.fillStyle = c.fg;
    const mode = frameMode.mode;
    g.fillText(mode, 6, 13);
    const head = g.measureText(mode).width + 12;
    g.font = "11px var(--font-ui, system-ui)";
    g.fillStyle = c.muted;
    g.fillText(`${hz} Hz · tick p75 ${ms(estimate)} · page ${ms(after)} · limit ${ms(limit)} ms`, head, 13);
    const cooldown = src.cooldownLeftMs(), graceLeft = src.graceLeftMs();
    let status: string, statusColor = c.muted;
    if (cooldown > 0) { status = `early again in ${(cooldown / 1000).toFixed(1)} s · ${src.fallbackReason()}`; statusColor = c.warn; }
    else if (graceLeft > 0) status = `grace ${(graceLeft / 1000).toFixed(1)} s: misses not judged`;
    else status = `${early ? Math.round(100 * behind / early) : 0}% of early frames a frame behind · ${pageMissed} page frames missed`;
    g.fillStyle = statusColor;
    g.fillText(status.length > 64 ? status.slice(0, 63) + "…" : status, 6, 29);

    // Legend.
    g.font = "10px var(--font-ui, system-ui)";
    let lx = 6;
    for (const [color, text] of [[c.muted, "in time"], [c.danger, "a frame behind"], [c.warn, "late"], [c.fg, "cap"], [c.ok, "early"], [c.accent, "ahead"]] as const) {
      g.fillStyle = color;
      g.fillRect(lx, LEGEND_Y - 6, 6, 6);
      g.fillStyle = c.muted;
      g.fillText(text, lx + 9, LEGEND_Y);
      lx += 9 + g.measureText(text).width + 9;
    }
  }

  onMount(() => {
    size();
    frameMode.graphs.add(draw);
  });
  onDestroy(() => frameMode.graphs.delete(draw));
</script>

<div class="frame-graph" data-frame-graph>
  <canvas bind:this={canvas} style:width="{W}px" style:height="{H}px" aria-label="Frame modes: the worker's tick per frame, the hold's cap and the mode"></canvas>
</div>

<style>
  .frame-graph {
    position: absolute;
    right: 8px;
    bottom: 38px;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--raised);
    box-shadow: var(--menu-shadow);
    overflow: hidden;
    /* The view's input passes through: the graph only shows. */
    pointer-events: none;
  }
  canvas {
    display: block;
  }
</style>
