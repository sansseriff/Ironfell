/**
 * What live models answer (plans/specs/one-graph.md §3.3), as bytes: for each
 * model only the shapes, leaves and outputs that changed. `query/live.rs`
 * reads it and applies it to what it holds.
 *
 *     packet  = model*
 *     model   = 1, id: text, seq: u32, flags: u8, then by flag
 *               FAILED  why: text
 *               WRITES  action: text, set: text (JSON)
 *               ITEMS   u32, item*
 *               ORDER   at: u32, gone: u32, u32, number: u32 *   (those from `at` on went, and these are there)
 *               OUTPUTS value (a record, the fields that changed; a tag alone, `gone`, for one there is no more)
 *               SIZE    f64, f64   (what it was, if it is not said; nothing by nothing: it has none now)
 *               RUNS    nothing: its clock runs, and it is to be given time
 *     item    = number: u32, 0 (gone) | 1 (made), kind: u8, id: text, said | 2, said
 *     said    = the leaves said, a bit for each: u32, and a value for each: the
 *               lowest first, `ABOUT` last (`drawn.json` names a kind's leaves)
 *     value   = a tag and what it needs (`T`)
 *     text    = u32, 0 for a new one: u32 length, UTF-8; else 1 + its place among those before
 *     shape   = the same, for a record's field names: u32 count, text *
 */
import { ABOUT, type Change, type Drawn } from '../model/live';

export const T = { none: 0, no: 1, yes: 2, number: 3, text: 4, list: 5, record: 6, series: 7, f32: 8, u32: 9, gone: 10 } as const;
export const F = { FRESH: 1, FAILED: 2, WRITES: 4, ITEMS: 8, ORDER: 16, OUTPUTS: 32, SIZE: 64, RUNS: 128 } as const;

export type ModelAnswer = {
  node: string;
  /** The ask it answers; 0 for one nobody asked, whose upstream changed. */
  seq: number;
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
/** Nor of more fields. */
const WIDE = 0xffff;

export class Packer {
  private bytes = new Uint8Array(1 << 16);
  private view = new DataView(this.bytes.buffer);
  private at = 0;
  private texts = new Map<string, number>();
  /** By the names joined, and for those whose names hold a line break, as JSON. */
  private shapes = new Map<string, number>();
  private broken = new Map<string, number>();
  private shaped = 0;

  start() { this.at = 0; this.texts.clear(); this.shapes.clear(); this.broken.clear(); this.shaped = 0; }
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
    if (keys.length > WIDE) throw new Error(`a record of ${keys.length} fields is too wide to send: use a list`);
    let name = keys.join('\n'), all = this.shapes;
    if (!keys.length || name.split('\n').length !== keys.length) { name = JSON.stringify(keys); all = this.broken; }
    const known = all.get(name);
    if (known !== undefined) return this.int(known);
    all.set(name, ++this.shaped);
    this.int(0);
    this.int(keys.length);
    for (const k of keys) this.text(k);
  }

  private numbers(tag: number, v: ArrayLike<number>) {
    this.u8(tag);
    this.int(v.length);
    if (ArrayBuffer.isView(v)) {
      const raw = new Uint8Array(v.buffer, v.byteOffset, v.byteLength);
      this.room(raw.length);
      this.bytes.set(raw, this.at);
      this.at += raw.length;
      return;
    }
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
      if (numbers > 0) return this.numbers(T.series, numbers === v.length ? v : v.map((x) => x ?? NaN));
      this.u8(T.list);
      this.int(v.length);
      for (const x of v) this.value(x, deep + 1);
      return;
    }
    if (v instanceof Float32Array) return this.numbers(T.f32, v);
    if (v instanceof Uint32Array) return this.numbers(T.u32, v);
    if (v instanceof Float64Array) return this.numbers(T.series, v);
    if (ArrayBuffer.isView(v)) {
      if (v instanceof DataView || v instanceof BigInt64Array || v instanceof BigUint64Array) throw new Error('unsupported view in an output');
      return this.numbers(T.series, Array.from(v as unknown as ArrayLike<number>));
    }
    const of = v as Record<string, unknown>;
    this.fields(of, Object.keys(of).filter((k) => of[k] !== undefined), deep + 1);
  }

  private said(it: Drawn, mask: number) {
    this.int(mask);
    for (let i = 0; i < it.values.length; i++) if (mask & (1 << i)) this.value(it.values[i]);
    if (mask & ABOUT) this.value(it.about);
  }

  /** All of an answer, or, when it holds what cannot be sent, nothing of it and why. */
  model(m: ModelAnswer) {
    const at = this.at, texts = this.texts.size, shaped = this.shaped;
    try { this.answer(m); } catch (e) {
      this.at = at;
      this.shaped = shaped;
      for (const [all, had] of [[this.texts, texts], [this.shapes, shaped], [this.broken, shaped]] as const) for (const [k, n] of all) if (n > had) all.delete(k);
      throw e;
    }
  }

  private answer(m: ModelAnswer) {
    const { made = [], gone = [], said = [], order } = m.change ?? {}, items = made.length + gone.length + said.length;
    const flags = (m.fresh ? F.FRESH : 0) | (m.failed !== undefined ? F.FAILED : 0) | (m.action ? F.WRITES : 0) | (items ? F.ITEMS : 0)
      | (order ? F.ORDER : 0) | (m.outputs ? F.OUTPUTS : 0) | (m.size ? F.SIZE : 0) | (m.runs ? F.RUNS : 0);
    this.u8(1);
    this.text(m.node);
    this.int(m.seq);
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
      for (const k of keys) if (m.outputs[k] === undefined) this.u8(T.gone); else this.value(m.outputs[k]);
    }
    if (m.size) { this.float(m.size.w); this.float(m.size.h); }
  }
}
