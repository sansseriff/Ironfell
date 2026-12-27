/**
 * Feeds (plans/specs/shared-memory.md §4): Models that go on giving frames, as
 * a simulation does. Each has a sandboxed worker of its own (`feed_worker.ts`)
 * that runs beside the engine and is never waited for. It is asked for one
 * frame at a time: the next once the engine has taken the last, or, if it had
 * none to give, once an input changes. What changes meanwhile goes with that,
 * so nothing it says is ever about an older question than the last it heard.
 */
import type { FromFeed, ToFeed } from './feed_runner';

/** What `query.model` is for one, its code in `query.source`. */
export const FEED = 'feed:js';
/** How long a frame may take: one that never ends would keep a processor busy for good. As long as a Model at a URL has. */
const TIMEOUT_MS = 60_000;
type Feed = {
  worker: Worker;
  source: string;
  /** The inputs it was asked with last, by the number of that request. */
  seq: number;
  /** Those that are newer: they go with the next question. */
  next: { seq: number; inputs: Uint8Array } | null;
  /** While it is at work. */
  timer?: ReturnType<typeof setTimeout>;
  /** Its frame, or word that it rests, until the engine takes it. */
  came: Uint8Array | null;
};
/** What the engine makes of a frame, or of nothing, for it rests. False: nobody sees it now. */
export type Take = (node: string, seq: number, bytes: Uint8Array) => boolean;

export class Feeds {
  private all = new Map<string, Feed>();

  /** `came`: there is a frame for the next tick. `failed`: request `seq` has none. */
  constructor(private came: () => void, private failed: (node: string, seq: number, why: string) => void) {}

  /** The inputs are these from now on; another source begins again. */
  request(node: string, seq: number, source: string, inputs: Uint8Array) {
    let feed = this.all.get(node);
    if (feed?.source !== source) {
      this.end(node);
      feed = { worker: new Worker(new URL('./feed_worker.ts', import.meta.url), { type: 'module' }), source, seq, next: { seq, inputs }, came: null };
      this.all.set(node, feed);
      const { worker } = feed, of = feed;
      worker.onmessage = ({ data }: MessageEvent<FromFeed>) => this.hear(node, of, data);
      worker.onerror = (e) => { e.preventDefault(); this.stop(node, of, e.message || 'its worker did not start'); };
      return this.ask(node, feed, { source });
    }
    feed.next = { seq, inputs };
    // A frame that waits, since nobody saw it, goes first: it is taken now that someone asks.
    if (feed.came?.length) this.came(); else if (feed.timer === undefined) this.ask(node, feed);
  }

  private ask(node: string, feed: Feed, m: ToFeed = {}) {
    feed.came = null;
    if (feed.next) ({ seq: feed.seq, inputs: m.inputs } = feed.next);
    feed.next = null;
    feed.worker.postMessage(m);
    feed.timer = setTimeout(() => this.stop(node, feed, `it gave no frame for ${TIMEOUT_MS / 1000} s and was stopped`), TIMEOUT_MS);
  }

  private hear(node: string, feed: Feed, { bytes, failed }: FromFeed) {
    clearTimeout(feed.timer);
    feed.timer = undefined;
    // Said at once, for inputs may never rest. The next frame ends it.
    if (failed !== undefined) this.failed(node, feed.seq, failed);
    // That it has nothing to say to what is no more so is no news.
    if (!bytes && feed.next) return this.ask(node, feed);
    if (failed !== undefined) return;
    feed.came = bytes ?? new Uint8Array();
    this.came();
  }

  /** It begins again when an input changes. */
  private stop(node: string, feed: Feed, why: string) {
    this.end(node);
    this.failed(node, feed.next?.seq ?? feed.seq, why);
  }

  /** At the start of a tick. One that nobody sees is not taken, and its worker rests. */
  give(take: Take) {
    for (const [node, feed] of this.all) {
      const { came } = feed;
      if (!came || !take(node, feed.seq, came)) continue;
      feed.came = null;
      if (came.length) this.ask(node, feed);
    }
  }

  /** It was deleted, or is a feed no more. */
  end(node: string) {
    const feed = this.all.get(node);
    clearTimeout(feed?.timer);
    feed?.worker.terminate();
    this.all.delete(node);
  }
  /** The document was replaced, or the engine goes away. */
  reset() { for (const node of [...this.all.keys()]) this.end(node); }
}
