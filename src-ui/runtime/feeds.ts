/**
 * Feeds (plans/specs/shared-memory.md §4): Models that go on giving frames, as
 * a simulation does. Each has a sandboxed worker of its own (`feed_worker.ts`)
 * that runs beside the engine and is never waited for. Here is the newest whole
 * frame of each, until the engine takes it at the start of a tick; then its
 * worker goes on to the next.
 */
import type { FromFeed, ToFeed } from './feed_runner';

/** What `query.model` is for one, its code in `query.source`. */
export const FEED = 'feed:js';
/** How long a frame may take: one that never ends would keep a processor busy for good. As long as a Model at a URL has. */
const TIMEOUT_MS = 60_000;
type Feed = { worker: Worker; source: string; seq: number; came: FromFeed | null; timer?: ReturnType<typeof setTimeout> };
/** What the engine makes of a frame, or of word that it rests. False: nobody sees it now. */
export type Take = (node: string, seq: number, bytes: Uint8Array) => boolean;

export class Feeds {
  private all = new Map<string, Feed>();

  /** `came`: there is a frame for the next tick. `failed`: request `seq` has none. */
  constructor(private came: () => void, private failed: (node: string, seq: number, why: string) => void) {}

  /** The inputs are these from now on; another source begins again. */
  request(node: string, seq: number, source: string, inputs: Uint8Array) {
    let feed = this.all.get(node);
    const begins = feed?.source !== source;
    if (begins) { this.end(node); feed = this.begin(node, source); }
    feed!.seq = seq;
    this.tell(node, feed!, { seq, inputs, ...(begins ? { source } : {}) });
  }

  private begin(node: string, source: string): Feed {
    const worker = new Worker(new URL('./feed_worker.ts', import.meta.url), { type: 'module' });
    const feed: Feed = { worker, source, seq: 0, came: null };
    worker.onmessage = ({ data }: MessageEvent<FromFeed>) => {
      clearTimeout(feed.timer);
      feed.timer = undefined;
      if (data.failed !== undefined) return this.failed(node, data.seq, data.failed);
      feed.came = data;
      this.came();
    };
    worker.onerror = (e) => { e.preventDefault(); this.stop(node, feed, e.message || 'its worker did not start'); };
    this.all.set(node, feed);
    return feed;
  }

  private tell(node: string, feed: Feed, m: ToFeed) {
    feed.worker.postMessage(m);
    // One whose frame is still here is not at work.
    if (!feed.came?.bytes) feed.timer ??= setTimeout(() => this.stop(node, feed, `it gave no frame for ${TIMEOUT_MS / 1000} s and was stopped`), TIMEOUT_MS);
  }

  /** It begins again when an input changes. */
  private stop(node: string, feed: Feed, why: string) {
    this.end(node);
    this.failed(node, feed.seq, why);
  }

  /** At the start of a tick. One that nobody sees is not taken, and its worker rests. */
  give(take: Take) {
    for (const [node, feed] of this.all) {
      const { came } = feed;
      if (!came || !take(node, came.seq, came.bytes ?? new Uint8Array())) continue;
      feed.came = null;
      if (came.bytes) this.tell(node, feed, {});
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
