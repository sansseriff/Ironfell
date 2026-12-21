/** A plain JSON snapshot or an IRON v1 binary container. Preserve document
 * bytes exactly (u64s). Lengths are big-endian u32. Each raw asset follows
 * its 64-byte lowercase hash and byte length. No base64 in either format. */
import { MAX_PLANE_PNG_BYTES } from './image_decode';
import { assertAssetHash, readSnapshotMeta, sha256Hex } from './scope_storage';

const MAGIC = 'IRON0001';
function lengthPrefix(size: number) {
  if (size > 0xffffffff) throw new Error('File entry too large');
  const prefix = new DataView(new ArrayBuffer(4));
  prefix.setUint32(0, size);
  return prefix;
}

export async function packScopeFile(document: string, hashes: string[], read: (hash: string) => Promise<Uint8Array | null>) {
  if (!hashes.length) return document;
  const json = new Blob([document]);
  const parts: BlobPart[] = [MAGIC, lengthPrefix(json.size), json, lengthPrefix(hashes.length)];
  for (const hash of hashes) {
    assertAssetHash(hash);
    const bytes = await read(hash);
    if (!bytes) throw new Error(`Missing image asset ${hash}`);
    if (!bytes.length || bytes.length > MAX_PLANE_PNG_BYTES) throw new Error('Invalid image size');
    const data = new Uint8Array(bytes);
    if (await sha256Hex(data) !== hash) throw new Error('Image hash mismatch');
    parts.push(hash, lengthPrefix(data.length), data);
  }
  return new Blob(parts, {type:'application/octet-stream'});
}

export async function unpackScopeFile(input: string | Blob) {
  const images = new Map<string, Uint8Array>();
  let document: string;
  if (typeof input === 'string') document = input;
  else if (await input.slice(0, MAGIC.length).text() !== MAGIC) document = await input.text();
  else {
    let pos = MAGIC.length;
    const take = (n: number) => {
      if (pos + n > input.size) throw new Error('Truncated Iron file');
      const entry = input.slice(pos, pos + n);
      pos += n;
      return entry;
    };
    const length = async () => new DataView(await take(4).arrayBuffer()).getUint32(0);
    document = await take(await length()).text();
    const count = await length();
    for (let i = 0; i < count; i++) {
      const hash = await take(64).text();
      assertAssetHash(hash);
      if (images.has(hash)) throw new Error('Duplicate image asset');
      const size = await length();
      if (!size || size > MAX_PLANE_PNG_BYTES) throw new Error('Invalid image size');
      const bytes = new Uint8Array(await take(size).arrayBuffer());
      if (await sha256Hex(bytes) !== hash) throw new Error('Image hash mismatch');
      images.set(hash, bytes);
    }
    if (pos !== input.size) throw new Error('Unexpected data after images');
  }
  const { version } = readSnapshotMeta(document);
  return { document, version, images };
}

/** The engine decides membership, including assets in inactive choices. */
export function checkImages(hashes: string[], images: Map<string, Uint8Array>) {
  for (const hash of hashes) if (!images.has(hash)) throw new Error(`Missing image asset ${hash}`);
  if (images.size !== hashes.length) throw new Error('Unexpected image outside the document');
}
