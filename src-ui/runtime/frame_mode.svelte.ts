/**
 * The worker canvas's frame mode (plans/rendering/worker-frame-hold.md §6g),
 * for the FPS readout. Written by FrameHold when the mode changes, not per
 * frame.
 *
 * - `early`: the page holds its frame for the worker's (lowest latency).
 * - `late`: the fallback; the worker's frame follows the page's, one frame
 *   behind the DOM, never flipping.
 * - `half`: the worker draws every second vsync (its tick no longer fits).
 * - `ahead`: playback rendered for the next vsync.
 * - `off`: no frame modes; `reason` says why (not cross-origin isolated, not
 *   Chromium, the main-thread runtime, or `?frameHold=off`).
 */
import type { FrameGraphSource } from './frame_log';

export type FrameModeName = 'off' | 'early' | 'late' | 'half' | 'ahead';

class FrameMode {
  mode: FrameModeName = $state('off');
  /** Why frame modes are off, until something sets it. */
  reason = $state('frame modes not started');
  /** When it last changed (performance.now()). */
  since = $state(0);
  /** Early-mode numbers for the tooltip: learned limit, tick p90, page's later work p90 (ms). */
  numbers: { limit: number; tick: number; after: number } | null = $state(null);
  /**
   * The FPS readout's graphs (FrameModeGraph.svelte), called at the start of
   * every frame of the page's rAF with the controller's log. Not reactive.
   */
  readonly graphs = new Set<(source: FrameGraphSource) => void>();
  /** Asks for the page's next frame: FrameHold rests while nobody interacts and no graph is shown. */
  wake: () => void = () => {};
  /** Show a graph; the function returned takes it away. */
  watch(draw: (source: FrameGraphSource) => void): () => void {
    this.graphs.add(draw);
    this.wake();
    return () => { this.graphs.delete(draw); };
  }
  /** The view whose readout shows the graph (developer mode, the readout's chart button); null: closed. */
  graphPanel: string | null = $state(null);
  /**
   * Why the mode was last late, and when (wall clock), kept after it changes:
   * hovering the readout ends the interaction, which switches it to ahead.
   */
  lastLate: { reason: string; at: number } | null = $state(null);

  set(mode: FrameModeName, reason: string): void {
    if (mode === this.mode && reason === this.reason) return;
    this.mode = mode;
    this.reason = reason;
    this.since = performance.now();
    if (mode === 'late' && reason) this.lastLate = { reason, at: Date.now() };
  }
}

export const frameMode = new FrameMode();
