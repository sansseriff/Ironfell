/**
 * What live models answer (plans/specs/one-graph.md §3.3), as bytes: for each
 * model only the items, fields and outputs that changed. `query/live.rs`
 * reads it and applies it to what it holds.
 *
 *     packet  = model*
 *     model   = 1, id: text, seq: u32, flags: u8, then by flag
 *               FAILED  why: text
 *               WRITES  action: text, set: text (JSON)
 *               ITEMS   u32, item*
 *               ORDER   u32, id: text *
 *               OUTPUTS value (a record, the fields that changed)
 *               SIZE    f64, f64
 *               RUNS    nothing: its clock runs, and it is to be given time
 *     item    = id: text, 0 (gone) | 1 + list, value (a whole item) | 4, value (some fields)
 *     value   = a tag and what it needs (`T`)
 *     text    = u32, 0 for a new one: u32 length, UTF-8; else 1 + its place among those before
 *     shape   = the same, for a record's field names: u32 count, text *
 */
import type { Change, Rec } from '../model/live';

export const T = { none: 0, no: 1, yes: 2, number: 3, text: 4, list: 5, record: 6, series: 7, f32: 8, u32: 9 } as const;
export const F = { FRESH: 1, FAILED: 2, WRITES: 4, ITEMS: 8, ORDER: 16, OUTPUTS: 32, SIZE: 64, RUNS: 128 } as const;

export type ModelAnswer = {
  node: string;
  /** The ask it answers; 0 for one nobody asked, whose upstream changed. */
  seq: number;
  /** Everything is here: what was held of it is forgotten. */
  fresh?: boolean;
  failed?: string;
  action?: { name: string; set: object };
  change?: Pick<Change, 'items' | 'order'>;
  outputs?: Record<string, unknown>;
  size?: { w: number; h: number };
  runs?: boolean;
};

const encoder = new TextEncoder();

export class Packer {
  private bytes = new Uint8Array(1 << 16);
  private view = new DataView(this.bytes.buffer);
  private at = 0;
  private texts = new Map<string, number>();
  private shapes = new Map<string, number>();

  start() { this.at = 0; this.texts.clear(); this.shapes.clear(); }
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
    const name = keys.join('\n'), known = this.shapes.get(name);
    if (known !== undefined) return this.int(known);
    this.shapes.set(name, this.shapes.size + 1);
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

  private fields(of: Record<string, unknown>, keys: string[]) {
    this.u8(T.record);
    this.shape(keys);
    for (const k of keys) this.value(of[k]);
  }

  value(v: unknown): void {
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
      for (const x of v) this.value(x);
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
    this.fields(of, Object.keys(of).filter((k) => of[k] !== undefined));
  }

  private item(rec: Rec, only: Set<string> | null) {
    const xy = rec.pointXY as Float32Array | null | undefined;
    // A batch of points is drawn as a series of dots: with none left, as nothing.
    if (only?.has('pointXY')) only = new Set(only).add('d');
    if (xy?.length && (!only || only.has('pointXY'))) {
      const column = (i: number) => Float32Array.from({ length: xy.length / 2 }, (_, p) => xy[2 * p + i]);
      rec = { ...rec, d: { series: { xs: column(0), ys: column(1), dots: true } } };
    }
    const keys: string[] = [];
    for (const k in rec) if (rec[k] !== undefined && k !== 'pointXY' && (!only || only.has(k))) keys.push(k);
    this.fields(rec, keys);
  }

  model(m: ModelAnswer) {
    const { items, order } = m.change ?? {};
    const flags = (m.fresh ? F.FRESH : 0) | (m.failed !== undefined ? F.FAILED : 0) | (m.action ? F.WRITES : 0) | (items?.size ? F.ITEMS : 0)
      | (order ? F.ORDER : 0) | (m.outputs ? F.OUTPUTS : 0) | (m.size ? F.SIZE : 0) | (m.runs ? F.RUNS : 0);
    this.u8(1);
    this.text(m.node);
    this.int(m.seq);
    this.u8(flags);
    if (m.failed !== undefined) this.text(m.failed);
    if (m.action) { this.text(m.action.name); this.text(JSON.stringify(m.action.set)); }
    if (items?.size) {
      this.int(items.size);
      for (const [id, change] of items) {
        this.text(id);
        if (!change) { this.u8(0); continue; }
        // The list it is in: rasters hold values, 3D lines points.
        this.u8(change.fields ? 4 : 'values' in change.rec ? 2 : 'points' in change.rec ? 3 : 1);
        this.item(change.rec, change.fields);
      }
    }
    if (order) { this.int(order.length); for (const id of order) this.text(id); }
    if (m.outputs) this.value(m.outputs);
    if (m.size) { this.float(m.size.w); this.float(m.size.h); }
  }
}
