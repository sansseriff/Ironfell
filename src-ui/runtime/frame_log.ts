/**
 * The frame modes' per-frame record (plans/rendering/worker-frame-hold.md
 * §6j), for the FPS readout's graph: the page's last FRAMES frames, written
 * by FrameHold in its rAF callback (a few typed-array stores a frame) and
 * read by the graph, which draws them at the start of the next callback.
 *
 * Times are ms; "after vsync" is relative to the frame's rAF timestamp.
 */
export const FRAMES = 512;

/** What became of the worker's frame in this page frame. */
export const Outcome = {
  /** No worker tick near this frame. */
  None: 0,
  /** The worker's frame was already out at the page's rAF. */
  Out: 1,
  /** Held for, and it came out within the cap. */
  Held: 2,
  /** The page's frame went out without it: Vello a frame behind (timed out, skipped, no room). */
  Miss: 3,
  /** Late mode: the worker draws after the page's frame, one behind on purpose. */
  Late: 4,
  /** Not held and not judged (no recent input outside `auto`). */
  Quiet: 5,
} as const;

/** The frame's mode, as the readout shows it. */
export const Mode = { Off: 0, Early: 1, Late: 2, Ahead: 3, Half: 4 } as const;

/** Flags per frame. */
export const MISSED = 1, INTERACTING = 2, GRACE = 4, SETTLING = 8, TICK_RUNNING = 16;

export type MarkKind = 'early' | 'late' | 'disturbed';
export type Mark = { frame: number; kind: MarkKind; text: string };

export class FrameLog {
  /** Frames written so far; frame n is at index n % FRAMES. */
  count = 0;
  readonly vsync = new Float64Array(FRAMES);
  /** The rAF interval that ended at this frame. */
  readonly interval = new Float32Array(FRAMES);
  /** The worker tick for this frame: start and length, ms after vsync (NaN: none). */
  readonly tickStart = new Float32Array(FRAMES);
  readonly tickMs = new Float32Array(FRAMES);
  /** The hold's cap and the learned limit, ms after vsync (cap NaN: not computed). */
  readonly cap = new Float32Array(FRAMES);
  readonly limit = new Float32Array(FRAMES);
  /** How long the page held (ms; 0 if it did not). */
  readonly held = new Float32Array(FRAMES);
  readonly outcome = new Uint8Array(FRAMES);
  readonly mode = new Uint8Array(FRAMES);
  readonly flags = new Uint8Array(FRAMES);
  /** Mode changes and disturbances, by frame number (most recent last). */
  marks: Mark[] = [];

  /** Start frame `count`; returns its index. */
  begin(vsync: number, interval: number): number {
    const i = this.count++ % FRAMES;
    this.vsync[i] = vsync;
    this.interval[i] = interval;
    this.tickStart[i] = NaN;
    this.tickMs[i] = NaN;
    this.cap[i] = NaN;
    this.limit[i] = NaN;
    this.held[i] = 0;
    this.outcome[i] = Outcome.None;
    this.mode[i] = Mode.Off;
    this.flags[i] = 0;
    return i;
  }

  mark(kind: MarkKind, text: string): void {
    this.marks.push({ frame: Math.max(0, this.count - 1), kind, text });
    if (this.marks.length > 64) this.marks.shift();
  }
}

/** What the graph reads besides the log: the controller's state now. */
export interface FrameGraphSource {
  log: FrameLog;
  /** ms until early mode is tried again after a fallback (0: it may be), and left of the grace after a disturbance. */
  cooldownLeftMs(): number;
  graceLeftMs(): number;
  /** The last fallback's reason ('' if none). */
  fallbackReason(): string;
  /** The worker's tick estimate, the page's after-work budget, the learned limit, the frame interval (ms). */
  numbers(): { estimate: number; after: number; limit: number; interval: number };
}
