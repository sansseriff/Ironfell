/**
 * Frame modes for the worker's canvas (plans/rendering/worker-frame-hold.md §6g).
 *
 * The compositor draws when the page's own frame is ready and does not wait
 * for a worker's canvas, so where the worker's frame lands is a race unless
 * its timing is fixed:
 *
 * - **Early (the hold):** when the worker's tick for this frame is still
 *   running at the page's rAF, the page spins here until the worker says its
 *   frame has been sent, so one draw carries both. Lowest latency.
 * - **Late:** the worker draws in a task after its rAF callback, so its frame
 *   goes out at the canvas's next BeginFrame and always makes that vsync's
 *   draw: one frame behind the DOM, steady, with nearly a whole frame for the
 *   tick (BrowserRuntime). Needs no shared memory.
 *
 * Shared memory (the hold, and switching modes from the page) needs
 * cross-origin isolation (`crossOriginIsolated`).
 *
 * Layout of the shared buffer:
 *   Int32 [0] state (worker): 0 idle, 1 tick running, 2 frame sent
 *   Int32 [1] sequence (worker): counts frames sent
 *   Int32 [2] mode (page): 0 free, 1 early, 2 late
 *   Int32 [3] half rate (worker): 1 while late mode draws every second vsync
 *   Int32 [4] epoch (page): bumped when a disturbance (resize, a display
 *     change) makes recent ticks unrepresentative; the worker starts its
 *     estimate over
 *   Float64 [0] tick start (worker; ms, performance.timeOrigin + now(), a shared clock)
 *   Float64 [1] tick estimate (worker; ms): a high percentile of recent ticks
 *   Float64 [2] the last tick's length (worker; ms), for the FPS readout's graph
 */
export const HOLD_BYTES = 48;
export const IDLE = 0, TICKING = 1, SENT = 2;
export const FREE = 0, EARLY = 1, LATE = 2;
const STATE = 0, SEQ = 1, MODE = 2, HALF = 3, EPOCH = 4;
const START = 0, ESTIMATE = 1, TICK_MS = 2;
const ints = (b: SharedArrayBuffer) => new Int32Array(b, 0, 5);
const floats = (b: SharedArrayBuffer) => new Float64Array(b, 24, 3);
const clock = () => performance.timeOrigin + performance.now();
import { flushSync } from 'svelte';
import { frameMode } from './frame_mode.svelte';
import { FrameLog, Outcome, Mode, MISSED, INTERACTING, GRACE, SETTLING, TICK_RUNNING, type FrameGraphSource } from './frame_log';

/** The worker's side: mark a tick running, then sent; read the mode. */
export class FrameHoldWriter {
  private i32: Int32Array;
  private f64: Float64Array;
  private recent: number[] = [];

  constructor(buffer: SharedArrayBuffer) {
    this.i32 = ints(buffer);
    this.f64 = floats(buffer);
  }

  /** A tick starts now. */
  begin(): void {
    this.f64[START] = clock();
    Atomics.store(this.i32, STATE, TICKING);
  }

  /**
   * The tick took `ms`; its frame goes out at the next frame push. The
   * estimate the page predicts with counts only ticks started by input
   * (`input`): those are the ones it holds for, and late mode's ticks at vsync
   * ran longer (measured 2026-11-06, §6g).
   */
  measured(ms: number, input = true): void {
    this.f64[TICK_MS] = ms;
    // Leaving late mode starts a new estimate, after the first few ticks
    // (those can run long while the canvas settles back).
    const late = this.late();
    if (late !== this.wasLate) { this.wasLate = late; if (!late) { this.recent = []; this.skip = 3; } }
    // A disturbance on the page (resize, another display): earlier ticks drew another canvas.
    const epoch = Atomics.load(this.i32, EPOCH);
    if (epoch !== this.epoch) { this.epoch = epoch; this.recent = []; this.skip = 3; }
    if (!input) return;
    if (this.skip > 0) { this.skip--; return; }
    this.recent.push(ms);
    if (this.recent.length > 40) this.recent.shift();
    const sorted = [...this.recent].sort((a, b) => a - b);
    // A high percentile, but one a couple of outliers in a short window cannot set.
    this.f64[ESTIMATE] = sorted[Math.floor(sorted.length * 0.75)] ?? ms;
  }
  private wasLate = false;
  private skip = 0;
  private epoch = 0;

  /** The frame has been handed to the compositor. */
  sent(): void {
    Atomics.add(this.i32, SEQ, 1);
    Atomics.store(this.i32, STATE, SENT);
  }

  idle(): void {
    Atomics.store(this.i32, STATE, IDLE);
  }

  /** Half rate (late mode), for the page's readout. */
  half(on: boolean): void {
    Atomics.store(this.i32, HALF, on ? 1 : 0);
  }

  /** Late mode: the worker draws after its rAF callback, not on input. */
  late(): boolean {
    return Atomics.load(this.i32, MODE) === LATE;
  }
}

export interface FrameHoldStats {
  frames: number;
  /** Frames with a tick still running at the page's rAF. */
  pending: number;
  held: number;
  /** Held until the worker's frame was sent. */
  released: number;
  /** Held to the cap without the frame. */
  timedOut: number;
  /** Not held: the worker was predicted to finish past the cap. */
  skipped: number;
  /** Not held: the page's own remaining work left no room before the limit. */
  noRoom: number;
  /** Not held: no recent input. */
  disarmed: number;
  /** Not held: backed off for the rest of this interaction after misses. */
  backedOff: number;
  /** rAF intervals over 1.5 frames, and those right after a held frame. */
  missed: number;
  missedAfterHold: number;
  /** Misses after a hold that ran into the last millisecond before the limit: the only ones that lower it or count toward the back-off. */
  missedBlamed: number;
  /** Frames without the worker's frame in the grace after a disturbance (not judged). */
  graceMisses: number;
  /** `auto`, early mode during interactions: frames seen, and those that went out without the worker's frame (Vello a frame behind), settling and grace included. */
  judged: number;
  outOfSync: number;
  /** Interactions the hold switched itself off in. */
  backoffs: number;
  /** `auto`: frames during interactions, those in early mode, and missed ones (rAF interval over 1.5 frames). */
  interactionFrames: number;
  earlyFrames: number;
  interactionMissed: number;
  /** `auto`: interactions started, and fallbacks to late. */
  interactions: number;
  fallbacks: number;
  /** `auto`: the longest stretch of interaction time in late mode (ms; time between interactions does not end or add to it). */
  maxLateRunMs: number;
  /** `auto`: the next fallback's cooldown, and how long until early is tried again (ms; 0 when it may be). */
  cooldownMs: number;
  cooldownLeftMs: number;
  /** The worker's tick estimate now (ms; 0 while it has none). */
  tickEstimateMs: number;
  /** The FPS readout's graph: its drawing per frame over the last 240 frames (ms), while open. */
  graphMs: { p50: number; p90: number; max: number } | null;
  /** Recent frames judged without the worker's frame: ms since the last input then. */
  failSinceInput: number[];
  holdMs: { p50: number; p90: number; max: number; total: number };
  /** The learned limit (ms after vsync the page may commit by), now. */
  limitMs: number;
  /** The page's own work after the hold: style, layout, paint, commit. */
  afterMs: { p50: number; p90: number };
  intervalMs: number;
  adaptive: boolean;
  /** The current mode: free, early or late. */
  mode: 'free' | 'early' | 'late';
  /** `auto`: recent mode changes. */
  events: string[];
  /** Recent skipped frames: when the tick started, its estimate, the cap (ms after vsync). */
  skips: string[];
  /** Recent held frames that timed out: tick start, estimate, cap (ms after vsync), frames sent meanwhile. */
  timeouts: string[];
  /** Work first: the forced layout before a hold (ms). */
  layoutMs: { p50: number; p90: number };
  /** Work first, development builds: DOM changes made after the hold began, in the same frame (each costs a second layout). */
  lateWrites: number;
  workFirst: boolean;
}

export interface FrameHoldOptions {
  /** Starting limit, ms after vsync (§6b: Chrome's was ~6 ms at 60 Hz). */
  limitMs?: number;
  /** Learning stays within [floor, ceiling]; both also scale to the frame interval. */
  floorMs?: number;
  ceilingMs?: number;
  /** Experiment: the ceiling as this share of the frame interval (capped at ceilingMs) instead of ceilingMs scaled from 60 Hz. */
  ceilingFrac?: number;
  /** Hold without recent input (measurement only). */
  always?: boolean;
  /** false: the Phase 1 fixed cap (vsync + limit), for comparison. */
  adaptive?: boolean;
  /** The starting mode (§6g): early holds the page; late, the worker draws a frame later. */
  mode?: 'early' | 'late';
  /**
   * Choose the mode per interaction (§6g): early when the worker's frames
   * keep fitting, late after misses, retried after a doubling cooldown; late
   * between interactions.
   */
  auto?: boolean;
  /**
   * Work, then wait (§6g, default true): the hold runs after the page's
   * other rAF callbacks, applies Svelte's pending updates and forces layout
   * first, then waits only for what the worker still needs. false: the
   * Phase 1–4 order (wait, then the page's work), for comparison.
   */
  workFirst?: boolean;
  /** Hold even when the worker is predicted to finish up to this many ms past the cap (it may finish sooner; the hold still ends at the cap). */
  slackMs?: number;
  /** After a resize, a display change or the page showing again, early mode is not judged for this long (ms; default 3000). */
  graceMs?: number;
}

/** No input for this long ends an interaction (§3). */
const QUIET_MS = 100;
/**
 * Early mode's recent frames that are judged (§6g): the worker's frame was
 * out in time, or held for. 40 frames with a 20-frame warm-up (0.15 s at
 * 144 Hz) fell back on one burst of misses where 88% of frames made it over
 * seconds (a maximised 144 Hz window, 2026-12-04).
 */
const WINDOW = 60;
/** Judged only once this many have been seen in the interaction (the hold's estimates settle first). */
const WARMUP = 30;
/** Frames not judged right after switching to early: the worker may still be finishing a late-mode tick. */
const SETTLE = 8;
/** Early mode ends when more than this share of them went out without the worker's frame. */
const MAX_UNHELD = 0.25;
/**
 * After a fallback, early is tried again at the next interaction after the
 * cooldown: 2 s, doubling per fallback up to COOLDOWN_MAX, back to 2 s after
 * EARLY_RESET of early mode without one. Nothing is remembered across page
 * loads: an interaction where early fails falls back within ~30 frames, while
 * a remembered failure kept every later session late (2026-12-04,
 * frame-modes.ts).
 */
/**
 * The page's work after the hold is budgeted at this quantile of the last 30
 * frames. p90 let one heavy paint every few frames (a tab switch's new panel,
 * 3–4 ms) cut every frame's cap to ~1.5 ms; a frame that does overrun is
 * caught as a miss near the limit, which lowers the limit (2026-12-04).
 */
const AFTER_Q = 0.75;
const COOLDOWN_MIN = 2000, COOLDOWN_MAX = 15000, EARLY_RESET = 10000;

/** A frame interval as a share of a 60 Hz frame, at most 1: allowances shrink at higher rates. */
const interval60 = (interval: number) => Math.min(1, interval / (1000 / 60));

const isEditable = (t: EventTarget | null) =>
  t instanceof HTMLElement && (t.isContentEditable || t instanceof HTMLTextAreaElement || (t instanceof HTMLInputElement && !['button', 'checkbox', 'radio', 'range', 'submit', 'reset', 'color', 'file'].includes(t.type)));

const quantile = (v: number[], p: number) => {
  if (!v.length) return 0;
  const s = [...v].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor(s.length * p))];
};

/**
 * The main thread's side: a rAF loop that holds while armed
 * (plans/rendering/worker-frame-hold.md §3, §4).
 *
 * Each held frame may last until `vsync + limit − after − margin`, where
 * `after` is the page's own work still to come in that frame (measured each
 * frame as the time from the end of this rAF callback to the next task) and
 * `limit` is learned: it creeps up while held frames land and drops a
 * millisecond after a missed one. Two misses in one interaction switch the
 * hold off until input goes quiet. Script cannot see when frames are
 * presented, so a miss is a rAF interval over 1.5 frames; a page Chrome draws
 * a steady frame late is not visible here, which is why the ceiling stays
 * below the measured limit.
 */
export class FrameHold {
  private i32: Int32Array;
  private f64: Float64Array;
  private raf = 0;
  private lastInput = -Infinity;
  private lastVsync = NaN;
  private lastHeld = false;
  /** When the last hold ended (ms after its vsync). */
  private heldUntil = 0;
  private intervals: number[] = [];
  private after: number[] = [];
  private holds: number[] = [];
  private limit: number;
  private interactionMisses = 0;
  private backedOff = false;
  private readonly floor: number;
  private readonly ceiling: number;
  private readonly ceilingFrac: number;
  private readonly startLimit: number;
  /** The frame interval the limit was learned at; a display change starts it over. */
  private limitInterval = 0;
  private readonly always: boolean;
  private readonly adaptive: boolean;
  private counts = { frames: 0, pending: 0, held: 0, released: 0, timedOut: 0, skipped: 0, noRoom: 0, disarmed: 0, backedOff: 0, missed: 0, missedAfterHold: 0, missedBlamed: 0, graceMisses: 0, judged: 0, outOfSync: 0, backoffs: 0, interactionFrames: 0, earlyFrames: 0, interactionMissed: 0, interactions: 0, fallbacks: 0, maxLateRunMs: 0 };
  private readonly channel = new MessageChannel();
  /** The last frames, for the FPS readout's graph (frame_log.ts). */
  readonly log = new FrameLog();
  /** This frame's index in the log, and the worker's sequence when it went unheld (its verdict comes after the frame). */
  private cur = 0;
  private logUnheld: number | null = null;
  /** The graph's drawing per frame (ms), for stats. */
  private graphTimes: number[] = [];
  private readonly source: FrameGraphSource = {
    log: this.log,
    cooldownLeftMs: () => this.mode === 'late' && this.fallbackUntil > 0 ? Math.max(0, this.fallbackUntil - performance.now()) : 0,
    graceLeftMs: () => Math.max(0, this.graceUntil - performance.now()),
    fallbackReason: () => this.fallbackReason,
    numbers: () => {
      const interval = this.interval();
      const ceiling = this.ceilingFrac > 0 ? Math.min(this.ceiling, this.ceilingFrac * interval) : this.ceiling;
      return { estimate: this.f64[ESTIMATE] || 0, after: quantile(this.after, AFTER_Q), limit: Math.min(this.limit, ceiling), interval };
    },
  };
  private readonly onInput = (e: Event) => {
    // Typing in a text field is not input to the canvas.
    if (e.type === 'keydown' && isEditable(e.target)) return;
    const now = performance.now();
    const starting = now - this.lastInput > QUIET_MS;
    this.lastInput = now;
    if (this.auto && starting) this.interactionStart(now);
    this.wake();
  };
  // The mode controller (`auto`, §6g).
  private readonly auto: boolean;
  private interacting = false;
  /** Late until then, after early failed. */
  private fallbackUntil = 0;
  private cooldownMs = COOLDOWN_MIN;
  private fallbackReason = '';
  /** Time in early mode since the last fallback (ms). */
  private earlyMs = 0;
  /** Interaction time in late mode since early mode last ran (stats). */
  private lateRunMs = 0;
  /** Early mode's recent frames: with the worker's frame (true) or without. */
  private outcomes: boolean[] = [];
  /** A frame not held while the worker ticked: the worker's sequence then, judged after the frame. */
  private unheldSeq: number | null = null;
  /** Early-mode frames still to skip before judging (SETTLE). */
  private settling = 0;
  /** Recent mode changes (`auto`), for stats: time (ms), mode, why. */
  private events: string[] = [];
  /** Recent skipped frames' prediction (ms after vsync), for stats. */
  private skips: string[] = [];
  /** Recent held frames that timed out: tick start, estimate, cap (ms after vsync), frames sent meanwhile. */
  private timeouts: string[] = [];
  private seqAtHold = 0;
  /** Frames judged without the worker's frame: ms since the last input event, for stats. */
  private failSinceInput: number[] = [];
  private readonly workFirst: boolean;
  private readonly slack: number;
  /** After a disturbance, early mode is not judged for this long (ms). */
  private readonly grace: number;
  private graceUntil = 0;
  private frameCallback: ((vsync: number) => void) | null = null;
  private running = false;
  /**
   * `auto`, between interactions, with no graph shown: there is nothing to
   * hold or judge, so no frames are asked for and the page can rest.
   */
  private get asleep(): boolean {
    return this.auto && !this.interacting && frameMode.graphs.size === 0;
  }
  private next(): void {
    // The gap before the next frame will say nothing about the display.
    if (this.asleep) this.lastVsync = NaN;
    else this.wake();
  }
  private readonly wake = (): void => {
    if (this.running && !this.raf && this.frameCallback) this.raf = requestAnimationFrame(this.frameCallback);
  };
  /** Work first: between the forced layout and the frame going out (the guard's window). */
  private holdWindow = false;
  /** Work first: this frame's hold forced layout; and the flag for the frame whose `after` is being measured. */
  private laidOut = false;
  private laidOutSent = false;
  private layouts: number[] = [];
  private lateWrites = 0;
  private guard: MutationObserver | null = null;

  constructor(buffer: SharedArrayBuffer, options: FrameHoldOptions = {}) {
    this.i32 = ints(buffer);
    this.f64 = floats(buffer);
    Atomics.store(this.i32, MODE, options.mode === 'late' ? LATE : EARLY);
    this.workFirst = options.workFirst ?? true;
    // The prediction (a high percentile of recent ticks) overstates most
    // ticks: skipping every frame it put just past the cap made early mode
    // fail on a fresh profile, while holding those frames got the worker's
    // frame in 103 of 107 (2026-12-04, frame-modes.ts). Holding costs at most
    // a spin to the cap.
    this.slack = options.slackMs ?? 2;
    this.grace = options.graceMs ?? 3000;
    // Work first leaves only paint and commit after the hold (~0.5 ms
    // measured), so the starting limit can sit nearer Chrome's (~6 ms):
    // 5.5 ms kept the DOM unchanged with no missed frames (2026-11-06, §6g).
    this.limit = this.startLimit = options.limitMs ?? (this.workFirst ? 5.5 : 4.5);
    this.floor = options.floorMs ?? 2.5;
    this.ceiling = options.ceilingMs ?? 5.5;
    // Half the frame interval, at most ceilingMs (5.5 ms, which it is at
    // 60 Hz). At 144 Hz the old scaling from 60 Hz gave 2.3 ms, too little
    // for a ~2.5 ms tick, and early mode fell back; at half a frame (3.5 ms)
    // no miss was the hold's, at 0.7 of a frame (4.9 ms) some were
    // (2026-12-04, frame-modes.ts on a 144 Hz display).
    this.ceilingFrac = options.ceilingFrac ?? 0.5;
    this.always = options.always ?? false;
    this.adaptive = options.adaptive ?? true;
    this.auto = options.auto ?? false;
    if (this.auto) Atomics.store(this.i32, MODE, LATE);
    // The page's work after this callback: from posting at its end to the
    // next task, which runs once the frame's rendering steps are done.
    this.channel.port1.onmessage = (e: MessageEvent<number>) => {
      // Work first: only frames where the hold forced layout leave the same
      // work after it as a held frame does (paint, commit). Other frames also
      // lay out after the callback, and a tab switch's layout then shrank the
      // cap for the next 30 frames until early mode fell back (2026-12-04).
      if (!this.workFirst || this.laidOutSent) {
        this.after.push(performance.now() - e.data);
        if (this.after.length > 30) this.after.shift();
      }
      this.holdWindow = false;
      // Work first: ask for the next frame now, after every other rAF callback
      // of this frame asked for theirs, so the hold runs last in it.
      if (this.workFirst) this.next();
      // A frame the hold did not wait for still carries the worker's frame if
      // that was sent before the page's frame went out (this task runs after).
      this.finishLog();
      if (this.unheldSeq !== null) {
        const sent = Atomics.load(this.i32, SEQ) !== this.unheldSeq;
        this.unheldSeq = null;
        if (this.auto && this.interacting && this.mode === 'early') this.judge(performance.now(), sent);
      }
    };
  }

  start(): void {
    for (const type of ['pointermove', 'pointerdown', 'wheel', 'keydown'] as const) {
      window.addEventListener(type, this.onInput, { capture: true, passive: true });
    }
    window.addEventListener('resize', this.onResize, { passive: true });
    document.addEventListener('visibilitychange', this.onVisibility);
    frameMode.wake = this.wake;
    const frame = (vsync: number) => {
      this.raf = 0;
      this.laidOut = false;
      // The graph draws the frames so far before this frame's work and hold,
      // so its cost is the page's work, not added after the hold.
      if (frameMode.graphs.size) {
        const t0 = performance.now();
        for (const draw of frameMode.graphs) draw(this.source);
        this.graphTimes.push(performance.now() - t0);
        if (this.graphTimes.length > 240) this.graphTimes.shift();
      }
      this.frame(vsync);
      this.laidOutSent = this.laidOut;
      this.channel.port2.postMessage(performance.now());
      if (!this.workFirst) this.next();
    };
    this.running = true;
    this.frameCallback = frame;
    this.raf = requestAnimationFrame(frame);
    // Development: any DOM change after the hold began, before the frame goes
    // out, means a second layout; count it and say where once.
    if (this.workFirst && import.meta.env.DEV) {
      let warned = false;
      this.guard = new MutationObserver((records) => {
        if (!this.holdWindow) return;
        this.lateWrites += records.length;
        if (!warned) {
          warned = true;
          const t = records[0].target;
          const where = (t instanceof Element ? t : t.parentElement)?.closest('[data-panel-id], .dv-groupview, [class]');
          console.warn('frame hold: the DOM changed after the hold began (a second layout this frame):', records[0].type, where ?? t);
        }
      });
      this.guard.observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
    }
    // The readout shows the mode from the start (`auto` updates it as it changes).
    this.publish(this.auto ? '' : 'fixed by ?frameHold');
    (globalThis as any).__frameHold = { stats: () => this.stats(), reset: () => this.reset(), setMode: (m: 'free' | 'early' | 'late') => { this.mode = m; } };
  }

  stop(): void {
    this.running = false;
    this.guard?.disconnect();
    this.guard = null;
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    frameMode.wake = () => {};
    frameMode.set('off', 'frame modes stopped');
    for (const type of ['pointermove', 'pointerdown', 'wheel', 'keydown'] as const) {
      window.removeEventListener(type, this.onInput, true);
    }
    window.removeEventListener('resize', this.onResize);
    document.removeEventListener('visibilitychange', this.onVisibility);
    this.channel.port1.close();
    Atomics.store(this.i32, MODE, FREE);
  }

  /** The current mode. */
  get mode(): 'free' | 'early' | 'late' {
    const m = Atomics.load(this.i32, MODE);
    return m === LATE ? 'late' : m === EARLY ? 'early' : 'free';
  }

  set mode(mode: 'free' | 'early' | 'late') {
    Atomics.store(this.i32, MODE, mode === 'late' ? LATE : mode === 'early' ? EARLY : FREE);
  }

  /** An interaction starts (`auto`): early unless early failed recently. */
  private interactionStart(now: number): void {
    this.interacting = true;
    this.counts.interactions++;
    this.outcomes = [];
    if (now >= this.fallbackUntil) {
      this.settling = SETTLE;
      this.mode = 'early';
      this.events.push(`${now.toFixed(0)} early`);
      this.log.mark('early', 'early');
      this.publish('');
    } else {
      this.publish(`${this.fallbackReason}; early again in ${Math.ceil((this.fallbackUntil - now) / 1000)} s`);
    }
  }

  /** Early failed this interaction (`auto`): late now, early again after the cooldown. */
  private fallBack(now: number, reason: string): void {
    this.log.mark('late', reason);
    this.events.push(`${now.toFixed(0)} late: ${reason}; outcomes ${this.outcomes.map((x) => (x ? '+' : '-')).join('')}`);
    this.mode = 'late';
    this.counts.fallbacks++;
    this.fallbackReason = reason;
    this.fallbackUntil = now + this.cooldownMs;
    this.cooldownMs = Math.min(COOLDOWN_MAX, this.cooldownMs * 2);
    this.earlyMs = 0;
    this.publish(reason);
  }

  /** What the readout shows (§6g): ahead between interactions, half when the worker draws every second vsync. */
  private status(): 'early' | 'late' | 'half' | 'ahead' {
    const half = Atomics.load(this.i32, HALF) === 1;
    if (this.mode === 'early') return 'early';
    if (half) return 'half';
    return this.auto && !this.interacting ? 'ahead' : 'late';
  }

  private publish(reason: string): void {
    const mode = this.status();
    frameMode.set(mode, mode === 'half' ? "the worker's frames take longer than a frame" : mode === 'ahead' ? 'between interactions: frames drawn for the vsync they are shown at' : reason);
    frameMode.numbers = { limit: this.limit, tick: this.f64[ESTIMATE] || 0, after: quantile(this.after, AFTER_Q) };
  }

  /** The frame interval (median of recent rAF intervals; 16.7 ms until known). */
  private interval(): number {
    // The last 11: a display change shows in ~6 frames (30 took ~15, and
    // early mode was judged on a 144 Hz budget at 60 Hz meanwhile).
    return this.intervals.length >= 5 ? quantile(this.intervals.slice(-11), 0.5) : 1000 / 60;
  }

  /**
   * A moment's disturbance (`auto`): the window resized or moved, the page
   * was hidden, the display rate changed. The frames around it say nothing
   * about whether the worker keeps up, so judging starts over. A new display
   * rate (`display`) also clears the cooldown, which was earned elsewhere.
   */
  private disturb(now: number, why: string, display = false): void {
    this.settling = SETTLE;
    this.graceUntil = now + this.grace;
    this.outcomes = [];
    this.unheldSeq = null;
    this.interactionMisses = 0;
    this.backedOff = false;
    // The worker's tick estimate restarts too (resize and display changes
    // change the canvas); until it has new ticks the page holds on every
    // frame rather than skipping on an old estimate.
    Atomics.add(this.i32, EPOCH, 1);
    this.f64[ESTIMATE] = 0;
    if (display) {
      this.fallbackUntil = 0;
      this.cooldownMs = COOLDOWN_MIN;
      // Fallen back on the other display: early again now, not at the next interaction.
      if (this.auto && this.interacting && this.mode === 'late') { this.mode = 'early'; this.events.push(`${now.toFixed(0)} early (display changed)`); this.log.mark('early', 'early (display changed)'); this.publish(''); }
    }
    if (this.events.at(-1)?.endsWith(why)) return;
    this.events.push(`${now.toFixed(0)} disturbed: ${why}`);
    this.log.mark('disturbed', why);
    if (this.events.length > 40) this.events.shift();
  }
  private readonly onResize = () => this.disturb(performance.now(), 'resize');
  private readonly onVisibility = () => this.disturb(performance.now(), 'visibility');

  private frame(vsync: number): void {
    this.counts.frames++;
    const now = performance.now();
    const interval = this.interval();
    // The limits scale with the frame interval (a 120 Hz frame is half as long).
    // A different display rate (the window moved): start the limit over.
    if (this.intervals.length >= 10 && Math.abs(interval - this.limitInterval) > 0.2 * interval) {
      if (this.limitInterval) this.disturb(now, `frame interval ${this.limitInterval.toFixed(1)} → ${interval.toFixed(1)} ms: limit starts over`, true);
      this.limitInterval = interval;
      this.limit = this.startLimit;
    }
    const ceiling = this.ceilingFrac > 0 ? Math.min(this.ceiling, this.ceilingFrac * interval) : Math.min(this.ceiling, this.ceiling * interval / (1000 / 60));
    const floor = Math.min(this.floor, this.floor * interval / (1000 / 60));
    const i = this.cur = this.log.begin(vsync, Number.isNaN(this.lastVsync) ? NaN : vsync - this.lastVsync);
    this.logUnheld = null;
    if (!Number.isNaN(this.lastVsync)) {
      const dt = vsync - this.lastVsync;
      const missed = dt > 1.5 * interval;
      if (missed) this.log.flags[i] |= MISSED;
      // Every interval counts toward the rate (a median shrugs off misses):
      // keeping only unmissed ones froze it at 144 Hz after the window moved
      // to a 60 Hz display, where every frame then counted as missed
      // (2026-12-04). Gaps over 100 ms (a hidden tab) say nothing about it.
      if (dt < 100) { this.intervals.push(dt); if (this.intervals.length > 30) this.intervals.shift(); }
      if (missed) this.counts.missed++;
      if (missed && this.interacting) this.counts.interactionMissed++;
      if (this.lastHeld && this.adaptive) {
        // A miss is the hold's doing only when the hold ran into the last
        // millisecond before the limit; a hold released earlier left the page
        // its usual time, and the miss was the page's own work (typing, a
        // panel's layout). Blaming every miss after a hold took the limit from
        // 5.5 to 3.8 ms over a minute of ordinary use, until held frames timed
        // out and early mode fell back (2026-12-04, frame-modes.ts workout).
        const scale = interval60(interval);
        const nearLimit = this.heldUntil > this.limit - 1 * scale;
        if (missed) {
          this.counts.missedAfterHold++;
          if (nearLimit) {
            this.counts.missedBlamed++;
            this.limit = Math.max(floor, this.limit - 0.5 * scale);
            if (++this.interactionMisses >= 2 && !this.backedOff) { this.backedOff = true; this.counts.backoffs++; }
          }
        } else {
          // A hold near the limit that made its frame is evidence for the limit.
          this.limit = Math.min(ceiling, this.limit + (nearLimit ? 0.1 : 0.02) * scale);
        }
      } else if (this.lastHeld && missed) {
        this.counts.missedAfterHold++;
      }
    }
    this.lastVsync = vsync;
    this.lastHeld = false;
    const quiet = now - this.lastInput > 100;
    // A new interaction starts with a clean slate.
    if (quiet) { this.interactionMisses = 0; this.backedOff = false; }
    if (this.auto) {
      if (quiet && this.interacting) {
        // Between interactions late mode keeps playback and other motion steady.
        this.interacting = false;
        this.mode = 'late';
      }
      // Half rate is the worker's call; follow it (and the first frame's state).
      const shown = this.status();
      if (shown !== frameMode.mode) this.publish(this.mode === 'early' ? '' : this.fallbackReason);
      // The cooldown ran out during an interaction: early again now. Waiting
      // for the next interaction kept a continuous hover or drag late for as
      // long as it lasted (2026-12-04); the switch costs one skipped frame.
      if (this.interacting && this.mode === 'late' && this.fallbackUntil > 0 && now >= this.fallbackUntil) {
        this.fallbackUntil = 0;
        this.settling = SETTLE;
        this.outcomes = [];
        this.mode = 'early';
        this.events.push(`${now.toFixed(0)} early (cooldown over)`);
        this.log.mark('early', 'early (cooldown over)');
        this.publish('');
      }
      if (this.interacting) {
        this.counts.interactionFrames++;
        if (this.mode === 'early') { this.counts.earlyFrames++; this.lateRunMs = 0; }
        else this.counts.maxLateRunMs = Math.max(this.counts.maxLateRunMs, this.lateRunMs += interval);
      }
      if (this.interacting && this.mode === 'early') {
        this.earlyMs += interval;
        if (this.earlyMs > EARLY_RESET) this.cooldownMs = COOLDOWN_MIN;
        // Misses the hold caused lower the limit; only once it is at the
        // floor do they mean early mode cannot work here (a fallback is
        // seconds of late mode for what a lower limit fixes in a frame).
        if (this.backedOff) {
          if (this.limit <= floor + 0.01 && now >= this.graceUntil) this.fallBack(now, 'two late frames in this interaction at the lowest limit');
          else { this.backedOff = false; this.interactionMisses = 0; }
        }
      }
    }

    const shownNow = this.status();
    this.log.mode[i] = shownNow === 'early' ? Mode.Early : shownNow === 'late' ? Mode.Late : shownNow === 'half' ? Mode.Half : Mode.Ahead;
    this.log.limit[i] = Math.min(this.limit, ceiling);
    this.log.flags[i] |= (this.interacting ? INTERACTING : 0) | (now < this.graceUntil ? GRACE : 0) | (this.settling > 0 ? SETTLING : 0);

    if (Atomics.load(this.i32, MODE) === LATE) { this.log.outcome[i] = Outcome.Late; return; }
    if (Atomics.load(this.i32, STATE) !== TICKING) {
      // The worker's frame is already out (or there is none): this frame is fine.
      this.log.outcome[i] = Outcome.Out;
      if (this.auto && this.interacting) this.judge(now, true);
      return;
    }
    this.counts.pending++;
    // Armed while input is recent: hover, drag, wheel, keys (§3).
    if (!this.always && quiet) { this.counts.disarmed++; this.log.outcome[i] = Outcome.Quiet; return; }
    const seq = Atomics.load(this.i32, SEQ);
    if (this.backedOff) { this.counts.backedOff++; this.logUnheld = seq; return; }
    const held = this.hold(now, vsync, ceiling);
    this.log.outcome[i] = held ? Outcome.Held : Outcome.Miss;
    // Not held through (timed out, skipped, no room): it still carried the
    // worker's frame if that went out first; known after the frame.
    if (!held) this.logUnheld = seq;
    if (this.auto && this.interacting) {
      if (held) this.judge(now, true);
      else this.unheldSeq = seq;
    }
  }

  /**
   * After the page's frame went out: the worker tick that frame showed (or
   * was for), and whether an unheld frame still carried the worker's frame.
   */
  private finishLog(): void {
    const i = this.cur, log = this.log;
    const vsync = log.vsync[i];
    const interval = log.interval[i] || this.interval();
    const start = this.f64[START] - performance.timeOrigin - vsync;
    if (start > -interval && start < interval) {
      log.tickStart[i] = start;
      if (Atomics.load(this.i32, STATE) === TICKING) { log.tickMs[i] = performance.now() - vsync - start; log.flags[i] |= TICK_RUNNING; }
      else log.tickMs[i] = this.f64[TICK_MS];
    } else if (log.outcome[i] === Outcome.Out) log.outcome[i] = Outcome.None;
    if (this.logUnheld !== null) {
      log.outcome[i] = Atomics.load(this.i32, SEQ) !== this.logUnheld ? Outcome.Out : Outcome.Miss;
      this.logUnheld = null;
    }
  }

  /** Early mode (`auto`): this frame carried the worker's frame, or not; fall back when too many did not. */
  private judge(now: number, ok: boolean): void {
    this.counts.judged++;
    if (!ok) this.counts.outOfSync++;
    if (this.settling > 0) { this.settling--; return; }
    // Just after a disturbance the worker is still catching up (a maximised
    // window's ticks ran ~3× longer for seconds): its misses then say nothing
    // about whether early mode can keep up.
    if (now < this.graceUntil) { if (!ok) this.counts.graceMisses++; return; }
    if (!ok) { this.failSinceInput.push(Math.round(now - this.lastInput)); if (this.failSinceInput.length > 40) this.failSinceInput.shift(); }
    this.outcomes.push(ok);
    if (this.outcomes.length > WINDOW) this.outcomes.shift();
    const missed = this.outcomes.filter((x) => !x).length;
    if (this.outcomes.length >= WARMUP && missed > MAX_UNHELD * this.outcomes.length) {
      this.fallBack(now, `the worker's frame was not ready for ${missed} of the last ${this.outcomes.length} frames`);
    }
  }

  /** Hold this frame if the worker can finish within the cap; true if it did and the frame was sent. */
  private hold(now: number, vsync: number, ceiling: number): boolean {
    if (this.workFirst) {
      // The page's work first: Svelte's pending updates, then layout now
      // rather than after the hold, so the wait overlaps it and what is left
      // after the hold is only paint and commit (measured by \`after\`).
      const t0 = performance.now();
      flushSync();
      void document.body.offsetWidth;
      now = performance.now();
      this.layouts.push(now - t0);
      if (this.layouts.length > 60) this.layouts.shift();
      this.holdWindow = true;
      this.laidOut = true;
    }
    const cap = this.adaptive
      ? vsync + Math.min(this.limit, ceiling) - quantile(this.after, AFTER_Q) - 0.3
      : vsync + this.limit;
    this.log.cap[this.cur] = cap - vsync;
    if (cap <= now) { this.counts.noRoom++; return false; }
    // Hold only when the worker can finish within the cap (§2, step 3).
    const start = this.f64[START] - performance.timeOrigin;
    const predicted = start + (this.f64[ESTIMATE] || 0) + 0.3;
    if (predicted > cap + this.slack * interval60(this.interval())) {
      this.counts.skipped++;
      this.skips.push(`start ${(start - vsync).toFixed(1)} est ${(this.f64[ESTIMATE] || 0).toFixed(1)} cap ${(cap - vsync).toFixed(1)}`);
      if (this.skips.length > 12) this.skips.shift();
      return false;
    }
    this.counts.held++;
    this.lastHeld = true;
    this.seqAtHold = Atomics.load(this.i32, SEQ);
    let t = now;
    while (Atomics.load(this.i32, STATE) === TICKING && t < cap) t = performance.now();
    this.holds.push(t - now);
    this.log.held[this.cur] = Math.max(0.01, t - now);
    this.heldUntil = t - vsync;
    if (Atomics.load(this.i32, STATE) === TICKING) {
      this.counts.timedOut++;
      const tickStart = this.f64[START] - performance.timeOrigin;
      this.timeouts.push(`start ${(tickStart - vsync).toFixed(1)} est ${(this.f64[ESTIMATE] || 0).toFixed(1)} cap ${(cap - vsync).toFixed(1)} seq ${Atomics.load(this.i32, SEQ) - this.seqAtHold}`);
      if (this.timeouts.length > 12) this.timeouts.shift();
      return false;
    }
    this.counts.released++;
    return true;
  }

  stats(): FrameHoldStats {
    const r = (x: number) => +x.toFixed(2);
    return {
      ...this.counts,
      holdMs: { p50: r(quantile(this.holds, 0.5)), p90: r(quantile(this.holds, 0.9)), max: r(quantile(this.holds, 1)), total: r(this.holds.reduce((a, b) => a + b, 0)) },
      limitMs: r(this.limit),
      afterMs: { p50: r(quantile(this.after, 0.5)), p90: r(quantile(this.after, 0.9)) },
      intervalMs: r(this.interval()),
      adaptive: this.adaptive,
      mode: this.mode,
      events: this.events.slice(-20),
      layoutMs: { p50: r(quantile(this.layouts, 0.5)), p90: r(quantile(this.layouts, 0.9)) },
      lateWrites: this.lateWrites,
      workFirst: this.workFirst,
      skips: this.skips.slice(),
      timeouts: this.timeouts.slice(),
      failSinceInput: this.failSinceInput.slice(),
      cooldownMs: this.cooldownMs,
      tickEstimateMs: r(this.f64[ESTIMATE] || 0),
      graphMs: this.graphTimes.length ? { p50: r(quantile(this.graphTimes, 0.5)), p90: r(quantile(this.graphTimes, 0.9)), max: r(quantile(this.graphTimes, 1)) } : null,
      cooldownLeftMs: Math.max(0, Math.round(this.fallbackUntil - performance.now())),
    };
  }

  reset(): void {
    this.holds = [];
    this.layouts = [];
    this.lateWrites = 0;
    for (const k of Object.keys(this.counts) as (keyof typeof this.counts)[]) this.counts[k] = 0;
  }
}
