/**
 * What programs are told (plans/specs/crossing.md §6): `tell.rs` writes it. Its
 * values, texts and shapes are those of `pack.ts`, whose head says how.
 *
 *     batch  = run: u32, gone: u32, text *, turns: u32, turn *
 *     turn   = node: text, undo: u8, which of these are there: u8, by bit
 *              1  source: text, owner: u32
 *              2  wants: u32, (output: text, how: u8) *
 *              4  dt: f64
 *              then always: fields: u32, (name: text, value) *, and actions: u32, (name: text, args: text (JSON)) *
 *     value  = also `here`: whose: text, output: text, u32: 0 for all of an output that is held here, else 1 + the place of one of its typed arrays
 *
 * A field named `_ui.x` is `x` of `_ui`.
 */
import { Here, type Batch, type Turn } from './live_models';
import { ARRAYS } from '../model/live';
import { T } from './pack';

const decoder = new TextDecoder('utf-8', { ignoreBOM: true });

/** The number of the batch in `bytes`. */
export const runOf = (bytes: Uint8Array) => new DataView(bytes.buffer, bytes.byteOffset).getUint32(0, true);

type Held = (node: string, output: string, at: number) => unknown;
/** `held`: one of the typed arrays in an output that is held here. Nothing of the result is in `bytes`. */
export const unpack = (bytes: Uint8Array, held: Held): Batch => reader(bytes, held).batch();
/** One value by itself: the inputs of a feed (`tell_value`). */
export const unpackValue = (bytes: Uint8Array) => reader(bytes, () => undefined).value();

function reader(bytes: Uint8Array, held: Held) {
  const view = new DataView(bytes.buffer, bytes.byteOffset), texts: string[] = [], shapes: string[][] = [];
  let at = 0;
  const u8 = () => bytes[at++];
  const int = () => { at += 4; return view.getUint32(at - 4, true); };
  const float = () => { at += 8; return view.getFloat64(at - 8, true); };
  const many = <X>(f: () => X): X[] => Array.from({ length: int() }, f);
  const text = () => {
    const known = int();
    if (known) return texts[known - 1];
    const n = int();
    // Names are short, and quicker read by hand.
    let s = '', i = n < 32 ? 0 : n;
    for (; i < n && bytes[at + i] < 0x80; i++) s += String.fromCharCode(bytes[at + i]);
    if (n >= 32 || i < n) s = decoder.decode(bytes.subarray(at, at + n));
    at += n;
    texts.push(s);
    return s;
  };
  const shape = () => { const known = int(); if (!known) shapes.push(many(text)); return shapes[(known || shapes.length) - 1]; };
  const raw = (size: number) => { const n = int() * size; return bytes.slice(at, (at += n)).buffer; };
  const value = (): unknown => {
    const tag = u8();
    switch (tag) {
      case T.none: return null;
      case T.no: return false;
      case T.yes: return true;
      case T.number: return float();
      case T.text: return text();
      case T.list: return many(value);
      case T.record: { const out: Record<string, unknown> = {}; for (const k of shape()) out[k] = value(); return out; }
      case T.series: return Array.from(new Float64Array(raw(8)));
      case T.array: { const A = ARRAYS[u8()]; return new A(raw(A.BYTES_PER_ELEMENT)); }
      case T.here: { const node = text(), output = text(), i = int(); return i ? held(node, output, i - 1) : new Here(node, output); }
      default: throw new Error(`a batch with the tag ${tag}`);
    }
  };
  const turn = (): Turn => {
    const t: Turn = { node: text() }, undo = u8(), has = u8();
    if (undo) t.undo = undo as 1 | 2;
    if (has & 1) { t.source = text(); t.owner = int(); }
    if (has & 2) t.wants = Object.fromEntries(many(() => [text(), u8() as 1 | 2]));
    if (has & 4) t.dt = float();
    const fields: Record<string, unknown> = (t.fields = {});
    many(() => {
      const name = text(), v = value();
      if (name.startsWith('_ui.')) (fields._ui ??= {} as any)[name.slice(4)] = v; else fields[name] = v;
    });
    t.actions = many(() => ({ name: text(), args: JSON.parse(text()) }));
    return t;
  };
  return { value, batch: (): Batch => ({ run: int(), gone: many(text), turns: many(turn) }) };
}
