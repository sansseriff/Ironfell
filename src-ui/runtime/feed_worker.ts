/**
 * The sandbox one feed runs in: a module worker of its own, with no page,
 * network or storage (plans/specs/shared-memory.md §4). It works out the next
 * frame once the engine has taken the last, so one that nobody sees rests, and
 * a slow one holds up nothing but itself.
 */
import { data } from '../model/live';
import { Packer } from './pack';
import { seal } from './sandbox';

/** `source` once, `inputs` as they change, `more` when its last frame was taken. */
export type ToFeed = { source?: string; seq?: number; inputs?: Record<string, unknown>; more?: true };
/** The frame that answers inputs `seq`, or nothing: it rests until they change; or why there is none. */
export type FromFeed = { seq: number; bytes?: Uint8Array; failed?: string };

type Feed = (dt: number) => unknown;
/** A frame is never told of more time than this: it was hidden, or the computer slept. */
const LONGEST = 0.1;
const send = postMessage.bind(globalThis) as (m: FromFeed, transfer?: Transferable[]) => void;
seal();

let feed: Feed | null = null;
let seq = 0, inputs: Record<string, unknown> = {}, awake = false, free = true, last = 0;
const packer = new Packer();

function made(text: string): Feed {
  let setup: unknown;
  new Function('defineFeed', `"use strict"; ${text.replace(/^\s*export\s+(default\s+)?/gm, '')}\n`)((f: unknown) => (setup = f));
  const frame = typeof setup === 'function' ? setup(new Proxy({}, { get: (_, name: string) => () => inputs[name] })) : null;
  if (typeof frame !== 'function') throw new Error('a feed is defineFeed((inputs) => { …; return (dt) => ({ xy }) })');
  return frame as Feed;
}

function next() {
  if (!feed || !awake || !free) return;
  const now = performance.now(), dt = Math.min((now - last) / 1000, LONGEST);
  last = now;
  const frame = feed(dt);
  if (frame === undefined || frame === null) { awake = false; send({ seq }); return; }
  if (typeof frame !== 'object' || Array.isArray(frame) || ArrayBuffer.isView(frame)) throw new Error('a frame is an object of named outputs, as { xy }');
  packer.start(seq);
  packer.value(data(frame));
  // The value alone, without what begins an answer to a batch.
  const bytes = packer.taken().slice(5);
  free = false;
  send({ seq, bytes }, [bytes.buffer]);
}

self.onmessage = (e: MessageEvent<ToFeed>) => {
  const m = e.data;
  try {
    if (m.inputs) { ({ seq = 0, inputs } = m as Required<ToFeed>); if (!awake) last = performance.now(); awake = true; }
    if (m.source !== undefined) feed = made(m.source);
    if (m.more) free = true;
    next();
  } catch (why) {
    // It is asked again when an input changes.
    awake = false;
    send({ seq, failed: why instanceof Error ? why.message : String(why) });
  }
};
