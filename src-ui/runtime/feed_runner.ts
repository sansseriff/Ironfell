/**
 * What runs in the worker of a feed (plans/specs/shared-memory.md §4): for
 * each message it hears it says one thing.
 */
import { data } from '../model/live';
import { Packer } from './pack';
import { unpackValue } from './unpack';

/** Give the next frame: of `source` from its beginning, if it is there, and with these `inputs`, if they are others. */
export type ToFeed = { source?: string; inputs?: Uint8Array };
/** The frame; or nothing, it rests until an input changes; or why there is none. */
export type FromFeed = { bytes?: Uint8Array; failed?: string };

type Frame = (dt: number) => unknown;
/** A frame is never told of more time than this: it was hidden, or the computer slept. */
const LONGEST = 0.1;

export class FeedRunner {
  private source = '';
  private frame: Frame | null = null;
  private inputs: Record<string, unknown> = {};
  /** When the last frame was asked for, if there was one just before this. */
  private last: number | null = null;
  private packer = new Packer();

  constructor(private now = () => performance.now()) {}

  hear(m: ToFeed): FromFeed {
    if (m.source !== undefined) { this.source = m.source; this.frame = null; }
    if (m.inputs) this.inputs = unpackValue(m.inputs) as Record<string, unknown>;
    const now = this.now(), dt = Math.min((now - (this.last ?? now)) / 1000, LONGEST);
    this.last = null;
    try {
      // One whose setup failed is set up when it is asked again.
      this.frame ??= this.setup();
      const frame = this.frame(dt);
      if (frame === undefined || frame === null) return {};
      if (typeof frame !== 'object' || Array.isArray(frame) || ArrayBuffer.isView(frame)) throw new Error('a frame is an object of named outputs, as { xy }');
      this.packer.start(0);
      this.packer.value(data(frame, 0, false));
      this.last = now;
      // The value alone, without what begins an answer to a batch. It is given away: the packer's own stays here.
      return { bytes: this.packer.taken().slice(5) };
    } catch (why) {
      return { failed: why instanceof Error ? why.message : String(why) };
    }
  }

  private setup(): Frame {
    let made: unknown;
    new Function('defineFeed', `"use strict"; ${this.source.replace(/^\s*export\s+(default\s+)?/gm, '')}\n`)((f: unknown) => (made = f));
    const frame = typeof made === 'function' ? made(new Proxy({}, { get: (_, name: string) => () => this.inputs[name] })) : null;
    if (typeof frame !== 'function') throw new Error('a feed is defineFeed((inputs) => { …; return (dt) => ({ xy }) })');
    return frame as Frame;
  }
}
