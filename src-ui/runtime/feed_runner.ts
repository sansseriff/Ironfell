/**
 * What runs in the worker of a feed (plans/specs/shared-memory.md §4). It works
 * out the next frame once the engine has taken the last, so one that nobody
 * sees rests, and a slow one holds up nothing but itself.
 */
import { data } from '../model/live';
import { Packer } from './pack';
import { unpackValue } from './unpack';

/** `source` with the first, `inputs` when they change, and nothing when its last frame was taken. */
export type ToFeed = { source?: string; seq?: number; inputs?: Uint8Array };
/** The frame that answers inputs `seq`, or nothing: it rests until they change; or why there is none. */
export type FromFeed = { seq: number; bytes?: Uint8Array; failed?: string };

type Frame = (dt: number) => unknown;
/** A frame is never told of more time than this: it was hidden, or the computer slept. */
const LONGEST = 0.1;

export class FeedRunner {
  private source = '';
  private frame: Frame | null = null;
  private seq = 0;
  private inputs: Record<string, unknown> = {};
  private awake = false;
  /** Its last frame was taken. */
  private free = true;
  private last = 0;
  private packer = new Packer();

  constructor(private send: (m: FromFeed) => void, private now = () => performance.now()) {}

  hear(m: ToFeed) {
    try {
      if (m.source !== undefined) this.source = m.source;
      if (m.inputs) {
        this.seq = m.seq!;
        this.inputs = unpackValue(m.inputs) as Record<string, unknown>;
        if (!this.awake) this.last = this.now();
        this.awake = true;
      } else this.free = true;
      if (this.awake && this.free) this.next();
    } catch (why) {
      // It is asked again when an input changes. One whose setup failed is then set up.
      this.awake = false;
      this.send({ seq: this.seq, failed: why instanceof Error ? why.message : String(why) });
    }
  }

  private setup(): Frame {
    let made: unknown;
    new Function('defineFeed', `"use strict"; ${this.source.replace(/^\s*export\s+(default\s+)?/gm, '')}\n`)((f: unknown) => (made = f));
    const frame = typeof made === 'function' ? made(new Proxy({}, { get: (_, name: string) => () => this.inputs[name] })) : null;
    if (typeof frame !== 'function') throw new Error('a feed is defineFeed((inputs) => { …; return (dt) => ({ xy }) })');
    return frame as Frame;
  }

  private next() {
    this.frame ??= this.setup();
    const now = this.now(), dt = Math.min((now - this.last) / 1000, LONGEST);
    this.last = now;
    const frame = this.frame(dt);
    if (frame === undefined || frame === null) { this.awake = false; return this.send({ seq: this.seq }); }
    if (typeof frame !== 'object' || Array.isArray(frame) || ArrayBuffer.isView(frame)) throw new Error('a frame is an object of named outputs, as { xy }');
    this.packer.start(this.seq);
    this.packer.value(data(frame));
    // The value alone, without what begins an answer to a batch.
    const bytes = this.packer.taken().slice(5);
    this.free = false;
    this.send({ seq: this.seq, bytes });
  }
}
