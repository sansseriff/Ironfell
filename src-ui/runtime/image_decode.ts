/**
 * Decodes an image file the user picked (PNG, JPEG or WebP) into one RGBA PNG
 * plane, returned as raw base64 (no `data:` prefix), for the engine's `png`
 * decoder.
 *
 * The 3D plane is the whole source at its own size: never cropped, never resized.
 * EXIF orientation is applied, transparency is kept, and an animated image
 * gives its first frame. PNG, JPEG and WebP files are checked before the browser
 * decodes them: the byte size first, then the dimensions read from the file
 * header, so a small file claiming a huge image never reaches a decoder.
 */

export const MAX_IMAGE_FILE_BYTES = 16 * 1024 * 1024;
export const MAX_IMAGE_EDGE = 4096;
export const MAX_IMAGE_PIXELS = 8_000_000;
export const MAX_PLANE_PNG_BYTES = 4 * 1024 * 1024;

export type ImageFormat = 'png' | 'jpeg' | 'webp';

export interface ImageHeader {
  format: ImageFormat;
  /** As stored, before EXIF orientation (which may swap the two). */
  width: number;
  height: number;
}

/** An image the user gave can't become a plane; the message says why. */
export class ImageDecodeError extends Error {
  override name = 'ImageDecodeError';
}

const MIME: Record<ImageFormat, string> = { png: 'image/png', jpeg: 'image/jpeg', webp: 'image/webp' };
const LABEL: Record<ImageFormat, string> = { png: 'PNG', jpeg: 'JPEG', webp: 'WebP' };
const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

const be16 = (b: Uint8Array, i: number) => (b[i] << 8) | b[i + 1];
const be32 = (b: Uint8Array, i: number) => ((b[i] << 24) | (b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3]) >>> 0;
const le16 = (b: Uint8Array, i: number) => b[i] | (b[i + 1] << 8);
const le24 = (b: Uint8Array, i: number) => b[i] | (b[i + 1] << 8) | (b[i + 2] << 16);
const ascii = (b: Uint8Array, i: number, s: string) => {
  if (i + s.length > b.length) return false;
  for (let k = 0; k < s.length; k++) if (b[i + k] !== s.charCodeAt(k)) return false;
  return true;
};
const hasPngSignature = (b: Uint8Array) => b.length >= 8 && PNG_SIGNATURE.every((v, i) => b[i] === v);
const mib = (bytes: number) => `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;

function damaged(format: ImageFormat, why: string): ImageDecodeError {
  return new ImageDecodeError(`This ${LABEL[format]} file looks damaged: ${why}.`);
}

function pngHeader(b: Uint8Array): ImageHeader {
  // Signature, then IHDR must be the first chunk (length 13).
  if (b.length < 33 || be32(b, 8) !== 13 || !ascii(b, 12, 'IHDR')) throw damaged('png', 'its IHDR header is missing');
  return { format: 'png', width: be32(b, 16), height: be32(b, 20) };
}

function jpegHeader(b: Uint8Array): ImageHeader {
  let i = 2; // after SOI
  while (i < b.length) {
    if (b[i] !== 0xff) throw damaged('jpeg', 'a segment marker is missing');
    while (i < b.length && b[i] === 0xff) i++; // fill bytes
    if (i >= b.length) break;
    const marker = b[i++];
    if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue; // no length
    if (marker === 0xd9 || marker === 0xda) break; // EOI or scan data before any frame header
    if (i + 2 > b.length) break;
    const length = be16(b, i);
    if (length < 2) throw damaged('jpeg', 'a segment has an invalid length');
    // SOF0–SOF15, except DHT (C4), JPG (C8) and DAC (CC).
    if (marker >= 0xc0 && marker <= 0xcf && marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc) {
      if (length < 8 || i + 7 > b.length) throw damaged('jpeg', 'its frame header is cut short');
      return { format: 'jpeg', width: be16(b, i + 5), height: be16(b, i + 3) };
    }
    i += length;
  }
  throw damaged('jpeg', 'it has no frame header');
}

function webpHeader(b: Uint8Array): ImageHeader {
  const chunk = 12;
  const data = chunk + 8;
  if (ascii(b, chunk, 'VP8X')) {
    if (b.length < data + 10) throw damaged('webp', 'its VP8X header is cut short');
    return { format: 'webp', width: le24(b, data + 4) + 1, height: le24(b, data + 7) + 1 };
  }
  if (ascii(b, chunk, 'VP8L')) {
    if (b.length < data + 5 || b[data] !== 0x2f) throw damaged('webp', 'its lossless header is invalid');
    const bits = (b[data + 1] | (b[data + 2] << 8) | (b[data + 3] << 16) | (b[data + 4] << 24)) >>> 0;
    return { format: 'webp', width: (bits & 0x3fff) + 1, height: ((bits >>> 14) & 0x3fff) + 1 };
  }
  if (ascii(b, chunk, 'VP8 ')) {
    if (b.length < data + 10 || b[data + 3] !== 0x9d || b[data + 4] !== 0x01 || b[data + 5] !== 0x2a) {
      throw damaged('webp', 'its lossy frame header is invalid');
    }
    return { format: 'webp', width: le16(b, data + 6) & 0x3fff, height: le16(b, data + 8) & 0x3fff };
  }
  throw damaged('webp', 'it has no VP8, VP8L or VP8X image chunk');
}

/**
 * Reads the format and stored dimensions from a file's leading bytes without
 * decoding pixels. Sniffs the bytes; the file's MIME type and name are not
 * trusted.
 */
export function readImageHeader(bytes: Uint8Array): ImageHeader {
  if (hasPngSignature(bytes)) return pngHeader(bytes);
  if (bytes.length >= 3 && bytes[0] === 0xff && bytes[1] === 0xd8 && bytes[2] === 0xff) return jpegHeader(bytes);
  if (ascii(bytes, 0, 'RIFF') && ascii(bytes, 8, 'WEBP')) return webpHeader(bytes);
  throw new ImageDecodeError('Unsupported image format: use a PNG, JPEG or WebP file.');
}

/** Throws unless `width × height` fits the plane limits. */
export function checkImageDimensions(width: number, height: number): void {
  if (!Number.isInteger(width) || !Number.isInteger(height) || width < 1 || height < 1) {
    throw new ImageDecodeError(`This image has invalid dimensions (${width} × ${height}).`);
  }
  if (width > MAX_IMAGE_EDGE || height > MAX_IMAGE_EDGE) {
    throw new ImageDecodeError(
      `This image is ${width} × ${height} pixels; images can be at most ${MAX_IMAGE_EDGE} pixels on each side. Crop or shrink it first.`,
    );
  }
  if (width * height > MAX_IMAGE_PIXELS) {
    throw new ImageDecodeError(
      `This image is ${width} × ${height} pixels (${(width * height).toLocaleString('en-US')}); images can have at most ${MAX_IMAGE_PIXELS.toLocaleString('en-US')} pixels. Crop or shrink it first.`,
    );
  }
}

export function encodeBase64(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 8192) binary += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return btoa(binary);
}

async function encodePng(bitmap: ImageBitmap, width = bitmap.width, height = bitmap.height): Promise<Blob> {
  function draw(ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D) {
    if (width === bitmap.width && height === bitmap.height) ctx.drawImage(bitmap, 0, 0);
    else {
      ctx.imageSmoothingQuality = 'high';
      ctx.drawImage(bitmap, 0, 0, width, height);
    }
  }
  // sRGB keeps the PNG free of a wide-gamut profile the engine would ignore.
  const contextOptions: CanvasRenderingContext2DSettings = { alpha: true, colorSpace: 'srgb' };
  if (typeof OffscreenCanvas !== 'undefined') {
    const canvas = new OffscreenCanvas(width, height);
    const ctx = canvas.getContext('2d', contextOptions);
    if (!ctx) throw new ImageDecodeError('Could not create a canvas to encode this image.');
    draw(ctx);
    return canvas.convertToBlob({ type: 'image/png' });
  }
  if (typeof document === 'undefined') throw new ImageDecodeError('This environment has no canvas to encode images with.');
  const canvas: HTMLCanvasElement = document.createElement('canvas');
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext('2d', contextOptions);
  if (!ctx) throw new ImageDecodeError('Could not create a canvas to encode this image.');
  draw(ctx);
  return new Promise<Blob>((resolve, reject) => canvas.toBlob(
    blob => blob ? resolve(blob) : reject(new ImageDecodeError('The browser could not encode this image as PNG.')),
    'image/png',
  ));
}

/** Checks the encoder gave an 8-bit, non-interlaced RGB(A) PNG of the right size. */
function checkEncodedPng(png: Uint8Array, width: number, height: number): void {
  if (!hasPngSignature(png) || png.length < 33 || !ascii(png, 12, 'IHDR')) {
    throw new ImageDecodeError('The browser did not produce a PNG when encoding this image.');
  }
  const [depth, colorType, , , interlace] = png.subarray(24, 29);
  if (be32(png, 16) !== width || be32(png, 20) !== height) {
    throw new ImageDecodeError(`The encoded PNG is ${be32(png, 16)} × ${be32(png, 20)}, not ${width} × ${height}.`);
  }
  // 6 is RGBA; an encoder may drop alpha (2, RGB) for a fully opaque image.
  if (depth !== 8 || (colorType !== 6 && colorType !== 2) || interlace !== 0) {
    throw new ImageDecodeError(`The browser encoded an unsupported PNG (bit depth ${depth}, colour type ${colorType}, interlace ${interlace}).`);
  }
}

async function readSource(file: File) {
  if (file.size > MAX_IMAGE_FILE_BYTES) {
    throw new ImageDecodeError(`This file is ${mib(file.size)}; images can be at most ${mib(MAX_IMAGE_FILE_BYTES)}.`);
  }
  if (file.size === 0) throw new ImageDecodeError('This file is empty.');
  // Read once, then check and decode these same bytes, so the file can't
  // change between the check and the decode.
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.length > MAX_IMAGE_FILE_BYTES) {
    throw new ImageDecodeError(`This file is ${mib(bytes.length)}; images can be at most ${mib(MAX_IMAGE_FILE_BYTES)}.`);
  }
  return bytes;
}

async function decodeRaster(bytes: Uint8Array<ArrayBuffer>, check: typeof checkImageDimensions): Promise<ImageBitmap> {
  const header = readImageHeader(bytes);
  check(header.width, header.height);

  if (typeof createImageBitmap !== 'function') throw new ImageDecodeError('This environment cannot decode images.');
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(new Blob([bytes], { type: MIME[header.format] }), { imageOrientation: 'from-image' });
  } catch (error) {
    const detail = error instanceof Error && error.message ? ` (${error.message})` : '';
    throw new ImageDecodeError(`Could not decode this ${LABEL[header.format]} image; the file may be damaged${detail}.`);
  }
  try {
    const { width, height } = bitmap;
    // EXIF orientation may swap the edges; anything else means the header lied.
    const matches = (width === header.width && height === header.height) || (width === header.height && height === header.width);
    if (!matches) {
      throw new ImageDecodeError(
        `This ${LABEL[header.format]} decoded to ${width} × ${height}, but its header says ${header.width} × ${header.height}; the file may be damaged.`,
      );
    }
    return bitmap;
  } catch (error) {
    bitmap.close();
    throw error;
  }
}

/**
 * Decodes a PNG, JPEG or WebP file into full-size RGBA PNG bytes. Rejects files
 * over 16 MiB, images over 4096 pixels on a side or 8,000,000 pixels in all,
 * and results whose PNG exceeds 4 MiB, with a message the user can act on.
 * Never resizes.
 */
export async function decodeImagePlaneBytes(file: File): Promise<Uint8Array<ArrayBuffer>> {
  const bitmap = await decodeRaster(await readSource(file), checkImageDimensions);
  try {
    const { width, height } = bitmap;
    checkImageDimensions(width, height);
    const blob = await encodePng(bitmap);
    if (blob.size > MAX_PLANE_PNG_BYTES) {
      throw new ImageDecodeError(
        `This image is ${mib(blob.size)} once encoded as PNG; the limit is ${mib(MAX_PLANE_PNG_BYTES)}. Crop or shrink it first.`,
      );
    }
    const png = new Uint8Array(await blob.arrayBuffer());
    checkEncodedPng(png, width, height);
    return png;
  } finally {
    bitmap.close();
  }
}

// Allow 4032 × 3024 photos, while bounding the working bitmap separately
// from the stored asset. libheif reports oriented dimensions only on decode.
function checkDropSource(width: number, height: number) {
  if (width < 1 || height < 1 || Math.max(width, height) > 8192 || width * height > 16_000_000) {
    throw new ImageDecodeError(`This image is ${width} × ${height}. Drop images up to 8192 pixels per side and 16 million pixels total.`);
  }
}

/** 2D only. Each attempt draws from the original, preserving alpha and aspect. */
export async function decodeDroppedImage(file: File, decodeHeic: (file: File) => Promise<ImageBitmap>) {
  const bytes = await readSource(file);
  const bitmap = ascii(bytes, 4, 'ftyp')
    ? await decodeHeic(new File([bytes], file.name, { type: file.type }))
    : await decodeRaster(bytes, checkDropSource);
  try {
    const { width, height } = bitmap;
    checkDropSource(width, height);
    let scale = Math.min(1, MAX_IMAGE_EDGE / Math.max(width, height), Math.sqrt(MAX_IMAGE_PIXELS / (width * height)));
    for (let attempt = 0; attempt < 4; attempt++) {
      const w = Math.max(1, Math.floor(width * scale));
      const h = Math.max(1, Math.floor(height * scale));
      checkImageDimensions(w, h);
      const blob = await encodePng(bitmap, w, h);
      if (blob.size <= MAX_PLANE_PNG_BYTES) {
        const png = new Uint8Array(await blob.arrayBuffer());
        checkEncodedPng(png, w, h);
        return png;
      }
      // Estimate the next area from the encoded size with room for compression variance.
      scale *= 0.9 * Math.sqrt(MAX_PLANE_PNG_BYTES / blob.size);
    }
    throw new ImageDecodeError(`Could not fit this image within ${mib(MAX_PLANE_PNG_BYTES)} as PNG. Crop or shrink it first.`);
  } finally {
    bitmap.close();
  }
}
