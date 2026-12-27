/**
 * Feeds (plans/specs/shared-memory.md §4): Models that go on giving frames, as
 * a simulation does. Each has a sandboxed worker of its own (`feed_worker.ts`)
 * that runs beside the engine and is never waited for. Here is the newest whole
 * frame of each, until the engine takes it at the start of a tick; then its
 * worker goes on to the next.
 */
import type { QueryRequest } from './model_loader';
import type { FromFeed, ToFeed } from './feed_worker';

/** What `query.model` is for one, its code in `query.source`. */
export const FEED = 'feed:js';
type Feed = { worker: Worker; source: string; came: FromFeed | null };
/** What the engine makes of a frame, or of none when there is nothing new. */
export type Take = (node: string, seq: number, bytes: Uint8Array) => boolean;

export class Feeds {
  private all = new Map<string, Feed>();

  /** `came`: there is a frame for the next tick. `failed`: request `seq` has none. */
  constructor(private came: () => void, private failed: (node: string, seq: number, why: string) => void) {}

  /** The inputs are these from now on; another source begins again. */
  request({ node, seq, source, input }: QueryRequest) {
    let feed = this.all.get(node);
    const begins = feed?.source !== source;
    if (begins) { this.end([node]); feed = this.begin(node, source); }
    feed!.worker.postMessage({ seq, inputs: input, ...(begins ? { source } : {}) } as ToFeed);
  }

  private begin(node: string, source: string): Feed {
    const worker = new Worker(new URL('./feed_worker.ts', import.meta.url), { type: 'module' });
    const feed: Feed = { worker, source, came: null };
    let seq = 0;
    worker.onmessage = ({ data }: MessageEvent<FromFeed>) => {
      seq = data.seq;
      if (data.failed !== undefined) return this.failed(node, data.seq, data.failed);
      feed.came = data;
      this.came();
    };
    worker.onerror = (e) => { e.preventDefault(); this.failed(node, seq, e.message); };
    this.all.set(node, feed);
    return feed;
  }

  /** At the start of a tick. One that nobody sees is not taken, and its worker rests. */
  give(take: Take) {
    for (const [node, feed] of this.all) {
      if (!feed.came || !take(node, feed.came.seq, feed.came.bytes ?? new Uint8Array())) continue;
      const more = feed.came.bytes !== undefined;
      feed.came = null;
      if (more) feed.worker.postMessage({ more: true } as ToFeed);
    }
  }

  /** They were deleted. */
  end(nodes: string[]) {
    for (const n of nodes) { this.all.get(n)?.worker.terminate(); this.all.delete(n); }
  }
  /** The document was replaced, or the engine goes away. */
  reset() { this.end([...this.all.keys()]); }
}
