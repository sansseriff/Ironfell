/** One immutable snapshot per answer. XY is the prefix of the same shared
 * packet. Geometry indices travel as u32 bits, including in named outputs. */
type Column = Float32Array | Uint32Array;
type Layout = { xy: number; streams: [number, boolean][] };
type Packed = { pointXY?: Float32Array; __ironColumns?: Layout; data?: unknown };
const tag = '__ironColumn';
const limit = 32_000_000;

export function packAnswer(value: { data: unknown; scene: {geometry?: unknown}[]; [field: string]: unknown }, xy?: Float32Array, binary = true, snapshots = new Map<ArrayLike<number>, Column>()) {
  const offsets = new Map<Column, number>();
  const layout: Layout = { xy: xy?.length ?? 0, streams: [] };
  let size = layout.xy;
  function replace(key: string, value: unknown) {
    if (!value || typeof value !== 'object') return value;
    if (Object.hasOwn(value, tag)) throw Error('reserved column field');
    const snapshot = snapshots.get(value as ArrayLike<number>);
    const v = snapshot ?? value;
    if (!ArrayBuffer.isView(v)) return v;
    if (v instanceof DataView || v instanceof BigInt64Array || v instanceof BigUint64Array)
      throw Error(`unsupported view in ${key}`);
    // Preserve wider or signed named values without narrowing. Only the
    // two GPU formats have packet tags. Geometry has already been narrowed.
    if (v instanceof Float32Array || v instanceof Uint32Array) {
      const existing = offsets.get(v);
      if (existing !== undefined) return { [tag]: existing };
    }
    const numbers = v as unknown as ArrayLike<number>;
    if (!snapshot && (v instanceof Float32Array || v instanceof Float64Array))
      for (let i = 0; i < v.length; i++) if (!Number.isFinite(v[i])) throw Error(`non-finite value in ${key}[${i}]`);
    if (!binary || !(v instanceof Float32Array || v instanceof Uint32Array) || !v.length) return Array.from(numbers);
    size += v.length;
    if (size > limit) throw Error('model columns exceed 32 million values');
    const i = offsets.size;
    offsets.set(v, i);
    layout.streams.push([v.length, v instanceof Uint32Array]);
    return { [tag]: i };
  }
  // Keep JSON's fast path for large rasters and lists of scalar scene
  // fields. Only named outputs and geometry can contain binary columns.
  const { data, scene, ...rest } = value;
  if (!binary) {
    const text = JSON.stringify(value, replace);
    const payload = JSON.parse(text);
    if (xy?.length) payload.pointXY = xy;
    return { payload, bytes: text.length + size * 4 };
  }
  const named = JSON.stringify(data, replace);
  if (named === undefined) throw Error('model data must be JSON or numeric columns');
  const header = JSON.stringify({ ...rest, scene: scene.map(row => row.geometry ?
    { ...row, geometry: JSON.parse(JSON.stringify(row.geometry, replace)) } : row) });
  const payload = JSON.parse(header);
  payload.data = JSON.parse(named);
  if (!offsets.size) {
    if (xy?.length) payload.pointXY = xy;
  } else {
    const packet = new Float32Array(size);
    if (xy) packet.set(xy);
    let at = layout.xy;
    for (const column of offsets.keys()) {
      new Uint8Array(packet.buffer, at * 4, column.byteLength)
        .set(new Uint8Array(column.buffer, column.byteOffset, column.byteLength));
      at += column.length;
    }
    payload.__ironColumns = layout;
    payload.pointXY = packet;
  }
  return { payload, bytes: header.length + named.length + 8 + size * 4 };
}

/** Downstream kernels see ordinary numeric arrays, as on a later graph read.
 * Do not expose packet storage to a kernel. */
export function linkedData(answer: unknown, path: string[] = []) {
  const { pointXY, __ironColumns: layout, data } = (answer ?? {}) as Packed;
  let selected = data;
  for (const k of path) {
    if (!selected || typeof selected !== 'object') return undefined;
    if (Object.hasOwn(selected, tag)) selected = linkedData({ pointXY, __ironColumns: layout, data: selected });
    selected = (selected as Record<string, unknown>)[k];
  }
  if (!layout || !pointXY || !selected || typeof selected !== 'object') return selected;
  let at = layout.xy;
  const columns = layout.streams.map(([length, index]) => {
    const offset = pointXY.byteOffset + at * 4;
    const view = index ? new Uint32Array(pointXY.buffer, offset, length) : new Float32Array(pointXY.buffer, offset, length);
    at += length;
    return view;
  });
  function expand(v: unknown): unknown {
    if (!v || typeof v !== 'object') return v;
    if (Array.isArray(v)) return v.map(expand);
    if (Object.hasOwn(v, tag)) return Array.from(columns[(v as Record<string, number>)[tag]]);
    return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, expand(x)]));
  }
  return expand(selected);
}
