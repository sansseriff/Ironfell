/**
 * What the code models answered, in shared memory (bitter-lesson `BL-11`
 * step 3), so the engine worker can wait for it inside a frame: a blocked
 * worker cannot receive messages, but it can `Atomics.wait` on this buffer.
 *
 * Layout: Int32 [0] lock (0 free, 1 held), [1] bytes used, [2] a counter
 * bumped and notified on each write, [3] the model whose function runs
 * and [4] how many have begun, by which the engine worker sees one that never
 * ends; then the records: the run's number, its length (both u32) and its
 * bytes (`pack.ts`). The model worker appends; the engine worker drains (reads
 * every record and empties the area). An answer that does not fit goes as a
 * normal message instead.
 */
const LOCK = 0, USED = 1, COUNT = 2, OWNER = 3, TURNS = 4;
const HEADER = 32;
export const ANSWER_BYTES = 16 << 20;

export type LiveAnswer = { run: number; bytes: Uint8Array };

const header = (buffer: SharedArrayBuffer) => new Int32Array(buffer, 0, 5);

/** The model worker's side: tells whose function runs. */
export function heard(buffer: SharedArrayBuffer) {
  const h = header(buffer);
  return (owner: number) => { h[OWNER] = owner; h[TURNS]++; };
}
/** The engine worker's: whose runs, and a number that moves while functions come and go. */
export function running(buffer: SharedArrayBuffer): { owner: number; turns: number } {
  const h = header(buffer);
  return { owner: Atomics.load(h, OWNER), turns: Atomics.load(h, TURNS) };
}

/** Whether this thread may block on the buffer: a worker, cross-origin isolated. */
export function canWait(): boolean {
  return typeof SharedArrayBuffer !== 'undefined'
    && (globalThis as { crossOriginIsolated?: boolean }).crossOriginIsolated === true
    && typeof (globalThis as { WorkerGlobalScope?: unknown }).WorkerGlobalScope !== 'undefined';
}

/** The model worker's side: append an answer; false if it does not fit. */
export function write(buffer: SharedArrayBuffer, run: number, bytes: Uint8Array): boolean {
  const h = header(buffer);
  while (Atomics.compareExchange(h, LOCK, 0, 1) !== 0) { /* the other side holds it for a copy */ }
  const at = HEADER + h[USED], fits = at + 8 + bytes.length <= buffer.byteLength;
  if (fits) {
    const view = new DataView(buffer);
    view.setUint32(at, run, true);
    view.setUint32(at + 4, bytes.length, true);
    new Uint8Array(buffer, at + 8, bytes.length).set(bytes);
    h[USED] += 8 + bytes.length;
  }
  Atomics.store(h, LOCK, 0);
  if (fits) {
    Atomics.add(h, COUNT, 1);
    Atomics.notify(h, COUNT);
  }
  return fits;
}

/** The engine worker's side: every answer written so far, in order. */
export function drain(buffer: SharedArrayBuffer): LiveAnswer[] {
  const h = header(buffer);
  // A terminated writer may never unlock. A live writer notifies us after
  // publishing, so a busy buffer can wait for the next drain.
  if (Atomics.compareExchange(h, LOCK, 0, 1) !== 0) return [];
  const copy = new Uint8Array(buffer, HEADER, h[USED]).slice();
  h[USED] = 0;
  Atomics.store(h, LOCK, 0);
  const out: LiveAnswer[] = [], view = new DataView(copy.buffer);
  for (let at = 0; at < copy.length;) {
    const n = view.getUint32(at + 4, true);
    out.push({ run: view.getUint32(at, true), bytes: copy.subarray(at + 8, at + 8 + n) });
    at += 8 + n;
  }
  return out;
}

/** How many answers have been written. */
export const written = (buffer: SharedArrayBuffer): number => Atomics.load(header(buffer), COUNT);
/** Wait until there are more than `seen`, for at most `ms`. */
export const waitPast = (buffer: SharedArrayBuffer, seen: number, ms: number) => { Atomics.wait(header(buffer), COUNT, seen, ms); };
