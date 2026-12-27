/** What a browser gives the model code and a bare JavaScriptCore does not. Imported before the rest. */
declare const cssColour: (text: string) => string | undefined;

/** UTF-8; half a surrogate pair is U+FFFD. */
class Utf8 {
  encodeInto(s: string, to: Uint8Array) {
    let at = 0;
    for (let i = 0; i < s.length; i++) {
      let c = s.charCodeAt(i);
      if (c < 0x80) { to[at++] = c; continue; }
      if (c < 0x800) { to[at++] = 0xc0 | c >> 6; to[at++] = 0x80 | c & 63; continue; }
      if ((c & 0xf800) === 0xd800) {
        const low = c < 0xdc00 ? s.charCodeAt(i + 1) : 0;
        if ((low & 0xfc00) === 0xdc00) {
          c = 0x10000 + ((c & 0x3ff) << 10) + (low & 0x3ff);
          i++;
          to[at++] = 0xf0 | c >> 18; to[at++] = 0x80 | c >> 12 & 63; to[at++] = 0x80 | c >> 6 & 63; to[at++] = 0x80 | c & 63;
          continue;
        }
        c = 0xfffd;
      }
      to[at++] = 0xe0 | c >> 12; to[at++] = 0x80 | c >> 6 & 63; to[at++] = 0x80 | c & 63;
    }
    return { read: s.length, written: at };
  }
  /** What `encodeInto` wrote, or Rust: nothing in it is malformed. */
  decode(from: Uint8Array) {
    let out = '', units: number[] = [];
    for (let i = 0; i < from.length;) {
      const c = from[i++];
      if (c < 0x80) units.push(c);
      else if (c < 0xe0) units.push((c & 31) << 6 | from[i++] & 63);
      else if (c < 0xf0) units.push((c & 15) << 12 | (from[i++] & 63) << 6 | from[i++] & 63);
      else {
        const all = ((c & 7) << 18 | (from[i++] & 63) << 12 | (from[i++] & 63) << 6 | from[i++] & 63) - 0x10000;
        units.push(0xd800 | all >> 10, 0xdc00 | all & 0x3ff);
      }
      if (units.length > 4000) { out += String.fromCharCode(...units); units = []; }
    }
    return out + String.fromCharCode(...units);
  }
  encode(s: string) {
    const out = new Uint8Array(s.length * 3);
    return out.slice(0, this.encodeInto(s, out).written);
  }
}

/** Plain data, as `structuredClone` copies it: what cannot be copied throws. */
function copy<T>(v: T, seen = new Map<unknown, unknown>()): T {
  if (typeof v === 'function' || typeof v === 'symbol') throw new Error(`${String(v).slice(0, 60)} could not be cloned.`);
  if (typeof v !== 'object' || v === null) return v;
  const known = seen.get(v);
  if (known) return known as T;
  const keep = <U,>(made: U) => { seen.set(v, made); return made as unknown as T; };
  if (ArrayBuffer.isView(v)) {
    const { buffer, byteOffset, byteLength } = v, own = buffer.slice(byteOffset, byteOffset + byteLength);
    return keep(new (v.constructor as new (b: ArrayBufferLike) => unknown)(own));
  }
  if (v instanceof ArrayBuffer) return keep(v.slice(0));
  if (v instanceof Date) return keep(new Date(v));
  if (v instanceof Map) { const m = new Map(); keep(m); for (const [k, x] of v) m.set(copy(k, seen), copy(x, seen)); return m as T; }
  if (v instanceof Set) { const s = new Set(); keep(s); for (const x of v) s.add(copy(x, seen)); return s as T; }
  if (v instanceof Error) return keep(Object.assign(new Error(v.message), { name: v.name }));
  const out = (Array.isArray(v) ? new Array(v.length) : {}) as Record<string, unknown>;
  keep(out);
  for (const k of Object.keys(v)) out[k] = copy((v as Record<string, unknown>)[k], seen);
  return out as T;
}

/** A canvas is only asked how it reads a colour (`scene.ts`). */
class Canvas {
  getContext() {
    let colour = '#000000';
    return { get fillStyle() { return colour; }, set fillStyle(c: string) { colour = cssColour(c) ?? colour; } };
  }
}

const began = Date.now();
const absent = { TextEncoder: Utf8, TextDecoder: Utf8, structuredClone: (v: unknown) => copy(v), OffscreenCanvas: Canvas, performance: { now: () => Date.now() - began } };
for (const [name, value] of Object.entries(absent)) if (!(name in globalThis)) (globalThis as any)[name] = value;
