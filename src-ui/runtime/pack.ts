/**
 * What programs answer to a batch (plans/specs/crossing.md §6), as bytes: for
 * each only the shapes, leaves and outputs that changed. `programs.rs` and
 * `query/live.rs` read it and apply it to what they hold.
 *
 *     packet  = 0, run: u32, turn*  |  1, run: u32, owner: u32 (whose function ran; 0: not known), why: text
 *     turn    = 1, node: text, acted: u32 (how many of its actions are done), refused: text (why the last that failed did, or ''), flags: u8, then by flag
 *               FAILED  why: text   (with FRESH: it could not be made)
 *               WRITES  action: text, set: text (JSON)   (the last of those done; nothing is drawn yet)
 *               ITEMS   u32, item*
 *               ORDER   at: u32, gone: u32, u32, number: u32 *   (those from `at` on went, and these are there)
 *               OUTPUTS a record: what is said of each, a value or a tag alone: `gone`, there is none; `here`, it has another value, which
 *                       stays in the worker; `failed`, why: text
 *               SIZE    f64, f64   (what it was, if it is not said; nothing by nothing: it has none now)
 *               RUNS    nothing: its clock runs, and it is to be given time
 *     item    = number: u32, 0 (gone) | 1 (made), kind: u8, id: text, said | 2, said
 *     said    = the leaves said, a bit for each: u32, and a value for each: the
 *               lowest first, `ABOUT` last (`drawn.json` names a kind's leaves)
 *     value   = a tag and what it needs (`T`): `series`, a list of numbers: u32, f64 *; `array`, a typed one: its kind (`ARRAYS`): u8, u32, its bytes
 *     text    = u32, 0 for a new one: u32 length, UTF-8; else 1 + its place among those before
 *     shape   = the same, for a record's field names: u32 count, text *
 */
import { ABOUT, type Change, type Drawn } from '../model/live';

export const T = { none: 0, no: 1, yes: 2, number: 3, text: 4, list: 5, record: 6, series: 7, array: 8, gone: 10, here: 11, failed: 12 } as const;
export const F = { FRESH: 1, FAILED: 2, WRITES: 4, ITEMS: 8, ORDER: 16, OUTPUTS: 32, SIZE: 64, RUNS: 128 } as const;

/** The kinds of typed array, by the number that follows the tag (`array.rs`). */
export const ARRAYS = [Float32Array, Float64Array, Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array] as const;
type Typed = InstanceType<(typeof ARRAYS)[number]>;
const kinds = new Map<unknown, number>(ARRAYS.map((A, i) => [A, i]));
/** The typed arrays in an output, in the order in which they are sent. */
export function arraysIn(v: unknown, out: Typed[] = []): Typed[] {
  if (ArrayBuffer.isView(v)) out.push(v as Typed);
  else if (typeof v === 'object' && v !== null) for (const x of Array.isArray(v) ? v : Object.values(v)) if (typeof x === 'object') arraysIn(x, out);
  return out;
}

/** What is said of an output that is no value to send. */
export class Said { constructor(readonly tag: 'gone' | 'here' | 'failed', readonly why = '') {} }
export type TurnAnswer = {
  node: string;
  acted?: number;
  refused?: string;
  /** Everything is here: what was held of it is forgotten. */
  fresh?: boolean;
  failed?: string;
  action?: { name: string; set: string };
  change?: Omit<Change, 'outputs'>;
  outputs?: Record<string, unknown>;
  size?: { w: number; h: number };
  runs?: boolean;
};

const encoder = new TextEncoder();
/** `query/live.rs` reads no deeper than this and some. */
const DEEP = 70;
export class Packer {
  private bytes = new Uint8Array(1 << 16);
  private view = new DataView(this.bytes.buffer);
  private at = 0;
  private texts = new Map<string, number>();
  /** By the names joined, and for those whose names hold a line break, as JSON. */
  private shapes = new Map<string, number>();
  private broken = new Map<string, number>();
  private shaped = 0;

  start(run: number) { this.at = 0; this.texts.clear(); this.shapes.clear(); this.broken.clear(); this.shaped = 0; this.u8(0); this.int(run); }
  /** The worker is lost, and with it all it had. */
  lost(run: number, owner: number, why: string) { this.start(run); this.bytes[0] = 1; this.int(owner); this.text(why); return this.taken().slice(); }
  /** What was written since `start`: a view, good until the next. */
  taken(): Uint8Array { return this.bytes.subarray(0, this.at); }

  private room(n: number) {
    if (this.at + n <= this.bytes.length) return;
    const more = new Uint8Array(Math.max(this.bytes.length * 2, this.at + n));
    more.set(this.bytes.subarray(0, this.at));
    this.bytes = more;
    this.view = new DataView(more.buffer);
  }
  private u8(v: number) { this.room(1); this.bytes[this.at++] = v; }
  private int(v: number) { this.room(4); this.view.setUint32(this.at, v, true); this.at += 4; }
  private float(v: number) { this.room(8); this.view.setFloat64(this.at, v, true); this.at += 8; }

  private text(s: string) {
    const known = this.texts.get(s);
    if (known !== undefined) return this.int(known);
    this.texts.set(s, this.texts.size + 1);
    this.int(0);
    this.room(4 + s.length * 3);
    const n = encoder.encodeInto(s, this.bytes.subarray(this.at + 4)).written;
    this.int(n);
    this.at += n;
  }

  private shape(keys: string[]) {
    let name = keys.join('\n'), all = this.shapes;
    if (!keys.length || name.split('\n').length !== keys.length) { name = JSON.stringify(keys); all = this.broken; }
    const known = all.get(name);
    if (known !== undefined) return this.int(known);
    all.set(name, ++this.shaped);
    this.int(0);
    this.int(keys.length);
    for (const k of keys) this.text(k);
  }

  private array(v: ArrayBufferView & ArrayLike<number>) {
    const kind = kinds.get(v.constructor);
    if (kind === undefined) throw new Error('unsupported view in an output');
    this.u8(T.array);
    this.u8(kind);
    this.int(v.length);
    this.room(v.byteLength);
    this.bytes.set(new Uint8Array(v.buffer, v.byteOffset, v.byteLength), this.at);
    this.at += v.byteLength;
  }
  private numbers(v: number[]) {
    this.u8(T.series);
    this.int(v.length);
    this.room(v.length * 8);
    for (let i = 0; i < v.length; i++, this.at += 8) this.view.setFloat64(this.at, v[i], true);
  }

  private fields(of: Record<string, unknown>, keys: string[], deep: number) {
    this.u8(T.record);
    this.shape(keys);
    for (const k of keys) this.value(of[k], deep);
  }

  value(v: unknown, deep = 0): void {
    if (deep > DEEP) throw new Error('data nested too deeply to send, or that holds itself');
    switch (typeof v) {
      case 'number': this.u8(T.number); return this.float(v);
      case 'string': this.u8(T.text); return this.text(v);
      case 'boolean': return this.u8(v ? T.yes : T.no);
      case 'undefined': return this.u8(T.none);
      case 'object': break;
      default: throw new Error(`a ${typeof v} is not data: outputs hold numbers, text, booleans, arrays and plain objects`);
    }
    if (v === null) return this.u8(T.none);
    if (Array.isArray(v)) {
      let numbers = 0;
      for (const x of v) if (typeof x === 'number') numbers++; else if (x !== null && x !== undefined) { numbers = -1; break; }
      if (numbers > 0) return this.numbers(numbers === v.length ? v : v.map((x) => x ?? NaN));
      this.u8(T.list);
      this.int(v.length);
      for (const x of v) this.value(x, deep + 1);
      return;
    }
    if (ArrayBuffer.isView(v)) return this.array(v as Typed);
    const of = v as Record<string, unknown>;
    this.fields(of, Object.keys(of).filter((k) => of[k] !== undefined), deep + 1);
  }

  private said(it: Drawn, mask: number) {
    this.int(mask);
    for (let i = 0; i < it.values.length; i++) if (mask & (1 << i)) this.value(it.values[i]);
    if (mask & ABOUT) this.value(it.about);
  }

  /** All of an answer, or, when it holds what cannot be sent, nothing of it and why. */
  turn(m: TurnAnswer) {
    const at = this.at, texts = this.texts.size, shaped = this.shaped;
    try { this.answer(m); } catch (e) {
      this.at = at;
      this.shaped = shaped;
      for (const [all, had] of [[this.texts, texts], [this.shapes, shaped], [this.broken, shaped]] as const) for (const [k, n] of all) if (n > had) all.delete(k);
      throw e;
    }
  }

  private answer(m: TurnAnswer) {
    const { made = [], gone = [], said = [], order } = m.change ?? {}, items = made.length + gone.length + said.length;
    const flags = (m.fresh ? F.FRESH : 0) | (m.failed !== undefined ? F.FAILED : 0) | (m.action ? F.WRITES : 0) | (items ? F.ITEMS : 0)
      | (order ? F.ORDER : 0) | (m.outputs ? F.OUTPUTS : 0) | (m.size ? F.SIZE : 0) | (m.runs ? F.RUNS : 0);
    this.u8(1);
    this.text(m.node);
    this.int(m.acted ?? 0);
    this.text(m.refused ?? '');
    this.u8(flags);
    if (m.failed !== undefined) this.text(m.failed);
    if (m.action) { this.text(m.action.name); this.text(m.action.set); }
    if (items) {
      this.int(items);
      for (const n of gone) { this.int(n); this.u8(0); }
      for (const it of made) {
        this.int(it.n);
        this.u8(1);
        this.u8(it.kind.at);
        this.text(it.id);
        this.said(it, it.values.reduce((mask: number, v, i) => (v === undefined ? mask : mask | (1 << i)), ABOUT));
      }
      for (const { it, mask } of said) { this.int(it.n); this.u8(2); this.said(it, mask); }
    }
    if (order) { this.int(order.at); this.int(order.gone); this.int(order.came.length); for (const n of order.came) this.int(n); }
    if (m.outputs) {
      const keys = Object.keys(m.outputs);
      this.u8(T.record);
      this.shape(keys);
      for (const k of keys) {
        const v = m.outputs[k];
        if (v instanceof Said || v === undefined) { const { tag, why } = v ?? new Said('gone'); this.u8(T[tag]); if (tag === 'failed') this.text(why); } else this.value(v);
      }
    }
    if (m.size) { this.float(m.size.w); this.float(m.size.h); }
  }
}
