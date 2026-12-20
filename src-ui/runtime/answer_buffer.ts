/**
 * The code worker's answers, written into shared memory (bitter-lesson BL-11
 * step 3) so the engine worker can wait for them inside a frame: a blocked
 * worker cannot receive messages, but it can `Atomics.wait` on this buffer.
 *
 * Layout: Int32 [0] lock (0 free, 1 held), [1] bytes used, [2] a counter
 * bumped and notified on each write; then the records, each two u32 lengths
 * followed by UTF-8 JSON and optional packed XY bytes. The code worker appends; the engine
 * worker drains (reads every record and empties the area). An answer that
 * does not fit goes as a normal message instead.
 */
const LOCK = 0, USED = 1, COUNT = 2;
const HEADER = 16;
export const ANSWER_BYTES = 4 << 20;

export type Answer = { batch: number; result: { node: string; ok: boolean; payload: unknown } };

function lock(h: Int32Array) {
  while (Atomics.compareExchange(h, LOCK, 0, 1) !== 0) { /* the other side holds it for a copy */ }
}
function unlock(h: Int32Array) {
  Atomics.store(h, LOCK, 0);
}

/** Whether this thread may block on the buffer: a worker, cross-origin isolated. */
export function canWait(): boolean {
  return typeof SharedArrayBuffer !== 'undefined'
    && (globalThis as { crossOriginIsolated?: boolean }).crossOriginIsolated === true
    && typeof (globalThis as { WorkerGlobalScope?: unknown }).WorkerGlobalScope !== 'undefined';
}

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/** The code worker's side: append `answer`; false if it does not fit. */
export function write(buffer: SharedArrayBuffer, answer: Answer): boolean {
  const h = new Int32Array(buffer, 0, 3);
  // Encoded apart: `encodeInto` refuses a shared view in some browsers.
  const payload = answer.result.payload as { pointXY?: Float32Array } | null;
  const xy = payload?.pointXY;
  const packed = xy instanceof Float32Array ? xy : null;
  const bytes = encoder.encode(JSON.stringify(packed
    ? { batch: answer.batch, result: { ...answer.result, payload: { ...payload, pointXY: undefined } } }
    : answer));
  const extra = packed?.byteLength ?? 0;
  lock(h);
  const used = h[USED];
  const fits = HEADER + used + 8 + bytes.length + extra <= buffer.byteLength;
  if (fits) {
    new DataView(buffer).setUint32(HEADER + used, bytes.length, true);
    new DataView(buffer).setUint32(HEADER + used + 4, extra, true);
    new Uint8Array(buffer, HEADER + used + 8, bytes.length).set(bytes);
    if (packed) new Uint8Array(buffer, HEADER + used + 8 + bytes.length, extra)
      .set(new Uint8Array(packed.buffer, packed.byteOffset, extra));
    h[USED] = used + 8 + bytes.length + extra;
  }
  unlock(h);
  if (fits) {
    Atomics.add(h, COUNT, 1);
    Atomics.notify(h, COUNT);
  }
  return fits;
}

/** The engine worker's side: every answer written so far, in order. */
export function drain(buffer: SharedArrayBuffer): Answer[] {
  const h = new Int32Array(buffer, 0, 3);
  // A terminated writer may never unlock. A live writer notifies us after
  // publishing, so a busy buffer can wait for the next drain.
  if (Atomics.compareExchange(h, LOCK, 0, 1) !== 0) return [];
  const used = h[USED];
  // Copied out: `TextDecoder` refuses a shared view in some browsers.
  const copy = used ? new Uint8Array(buffer, HEADER, used).slice() : null;
  h[USED] = 0;
  unlock(h);
  const out: Answer[] = [];
  if (!copy) return out;
  const view = new DataView(copy.buffer);
  for (let at = 0; at < copy.length;) {
    const n = view.getUint32(at, true);
    const extra = view.getUint32(at + 4, true);
    at += 8;
    const answer = JSON.parse(decoder.decode(copy.subarray(at, at + n)));
    at += n;
    if (extra) answer.result.payload.pointXY = new Float32Array(copy.slice(at, at + extra).buffer);
    out.push(answer);
    at += extra;
  }
  return out;
}

/** The write counter, to wait on: `Atomics.wait(counter(b), 2, seen, ms)`. */
export function counter(buffer: SharedArrayBuffer): Int32Array {
  return new Int32Array(buffer, 0, 3);
}
export const COUNTER_INDEX = COUNT;
