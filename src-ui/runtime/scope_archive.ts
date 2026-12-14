/** File transport only. Keep the canonical snapshot opaque (it contains u64s).
 * Image-free files are just the snapshot. PNGs never enter the document log. */
import { encodeBase64, MAX_PLANE_PNG_BYTES } from './image_decode';
import { assertAssetHash, readSnapshotMeta, sha256Hex } from './scope_storage';

export async function packScopeFile(document: string, hashes: string[], read: (hash: string) => Promise<Uint8Array | null>) {
  if (!hashes.length) return document;
  const images: Record<string, string> = {};
  for (const hash of hashes) {
    const bytes = await read(hash);
    if (!bytes) throw new Error(`Missing image asset ${hash}`);
    if (await sha256Hex(new Uint8Array(bytes)) !== hash) throw new Error('Image hash mismatch');
    images[hash] = encodeBase64(bytes);
  }
  return JSON.stringify({ document, images });
}

export async function unpackScopeFile(text: string) {
  const file = JSON.parse(text);
  const images = new Map<string, Uint8Array>();
  const document = typeof file?.document === 'string' ? file.document : text;
  const { version } = readSnapshotMeta(document);
  if (document !== text) {
    if (!file.images || typeof file.images !== 'object' || Array.isArray(file.images)) throw new Error('Invalid image list');
    for (const [hash, data] of Object.entries(file.images)) {
      assertAssetHash(hash);
      if (typeof data !== 'string' || data.length > 4 * Math.ceil(MAX_PLANE_PNG_BYTES / 3)) throw new Error('Invalid image size');
      const bytes = Uint8Array.from(atob(data), c => c.charCodeAt(0));
      if (bytes.length > MAX_PLANE_PNG_BYTES || await sha256Hex(bytes) !== hash) throw new Error('Image hash mismatch');
      images.set(hash, bytes);
    }
  }
  return { document, version, images };
}

/** The engine decides membership, including assets in inactive choices. */
export function checkImages(hashes: string[], images: Map<string, Uint8Array>) {
  for (const hash of hashes) if (!images.has(hash)) throw new Error(`Missing image asset ${hash}`);
  if (images.size !== hashes.length) throw new Error('Unexpected image outside the document');
}
