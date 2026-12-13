import { afterEach, test } from 'bun:test';
import assert from 'node:assert/strict';
import {
  ImageDecodeError,
  MAX_IMAGE_FILE_BYTES,
  MAX_PLANE_PNG_BYTES,
  checkImageDimensions,
  decodeImagePlaneBytes,
  encodeBase64,
  readImageHeader,
} from '../src-ui/runtime/image_decode';

// ---- byte builders ------------------------------------------------------

const enc = (s: string) => Array.from(s, c => c.charCodeAt(0));
const u32be = (n: number) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const u16be = (n: number) => [(n >>> 8) & 255, n & 255];
const u16le = (n: number) => [n & 255, (n >>> 8) & 255];
const u24le = (n: number) => [n & 255, (n >>> 8) & 255, (n >>> 16) & 255];

/** A PNG signature and IHDR chunk (the CRC is not checked by the reader). */
function pngHead(width: number, height: number, depth = 8, colorType = 6, interlace = 0): Uint8Array {
  return new Uint8Array([
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a,
    ...u32be(13), ...enc('IHDR'), ...u32be(width), ...u32be(height), depth, colorType, 0, 0, interlace,
    0, 0, 0, 0,
  ]);
}

/** SOI, an APP0 and an APP1 (EXIF-like filler), then SOF. */
function jpegHead(width: number, height: number, sof = 0xc0): Uint8Array {
  const app0 = [0xff, 0xe0, ...u16be(16), ...enc('JFIF'), 0, 1, 1, 0, 0, 1, 0, 1, 0, 0];
  const exif = [0xff, 0xe1, ...u16be(2 + 20), ...enc('Exif'), 0, 0, ...new Array(14).fill(0)];
  const dht = [0xff, 0xc4, ...u16be(4), 0, 0];
  const frame = [0xff, sof, ...u16be(17), 8, ...u16be(height), ...u16be(width), 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1];
  return new Uint8Array([0xff, 0xd8, ...app0, ...exif, 0xff, 0xff, ...dht, ...frame, 0xff, 0xda, 0, 2]);
}

function riff(chunk: string, data: number[]): Uint8Array {
  return new Uint8Array([...enc('RIFF'), ...u32be(0), ...enc('WEBP'), ...enc(chunk), ...u32be(data.length), ...data]);
}

const webpLossy = (w: number, h: number) => riff('VP8 ', [0, 0, 0, 0x9d, 0x01, 0x2a, ...u16le(w), ...u16le(h)]);
function webpLossless(w: number, h: number): Uint8Array {
  const bits = ((w - 1) & 0x3fff) | (((h - 1) & 0x3fff) << 14);
  return riff('VP8L', [0x2f, bits & 255, (bits >>> 8) & 255, (bits >>> 16) & 255, (bits >>> 24) & 255]);
}
const webpExtended = (w: number, h: number) => riff('VP8X', [0x10, 0, 0, 0, ...u24le(w - 1), ...u24le(h - 1)]);

const fileOf = (bytes: Uint8Array, name = 'image', type = '') => new File([bytes], name, { type });

// ---- browser stubs ------------------------------------------------------

interface Stub {
  decodes: { blob: Blob; options: ImageBitmapOptions | undefined }[];
  canvases: { width: number; height: number }[];
  draws: unknown[][];
  closed: number;
  /** Size the decoder reports; defaults to the size it was given. */
  bitmapSize?: { width: number; height: number };
  decodeError?: Error;
  /** What the canvas encoder returns, given the canvas size. */
  encode: (width: number, height: number) => Blob;
}

const saved = {
  createImageBitmap: (globalThis as any).createImageBitmap,
  OffscreenCanvas: (globalThis as any).OffscreenCanvas,
};

afterEach(() => {
  (globalThis as any).createImageBitmap = saved.createImageBitmap;
  (globalThis as any).OffscreenCanvas = saved.OffscreenCanvas;
});

function installStub(defaultSize: { width: number; height: number }, overrides: Partial<Stub> = {}): Stub {
  const stub: Stub = {
    decodes: [], canvases: [], draws: [], closed: 0,
    encode: (w, h) => new Blob([pngHead(w, h), new Uint8Array([1, 2, 3])], { type: 'image/png' }),
    ...overrides,
  };
  (globalThis as any).createImageBitmap = async (blob: Blob, options?: ImageBitmapOptions) => {
    stub.decodes.push({ blob, options });
    if (stub.decodeError) throw stub.decodeError;
    const size = stub.bitmapSize ?? defaultSize;
    return { width: size.width, height: size.height, close: () => { stub.closed++; } };
  };
  (globalThis as any).OffscreenCanvas = class {
    constructor(public width: number, public height: number) { stub.canvases.push({ width, height }); }
    getContext(kind: string, options: unknown) {
      assert.equal(kind, '2d');
      assert.deepEqual(options, { alpha: true, colorSpace: 'srgb' });
      return { drawImage: (...args: unknown[]) => { stub.draws.push(args); } };
    }
    async convertToBlob(options: { type: string }) {
      assert.equal(options.type, 'image/png');
      return stub.encode(this.width, this.height);
    }
  };
  return stub;
}

async function rejects(promise: Promise<unknown>, pattern: RegExp) {
  await assert.rejects(promise, (error: unknown) => {
    assert.ok(error instanceof ImageDecodeError, `expected ImageDecodeError, got ${error}`);
    assert.match(error.message, pattern);
    return true;
  });
}

// ---- header preflight ---------------------------------------------------

test('reads PNG, JPEG and WebP dimensions from their headers', () => {
  assert.deepEqual(readImageHeader(pngHead(640, 480)), { format: 'png', width: 640, height: 480 });
  assert.deepEqual(readImageHeader(jpegHead(1200, 800)), { format: 'jpeg', width: 1200, height: 800 });
  assert.deepEqual(readImageHeader(jpegHead(300, 200, 0xc2)), { format: 'jpeg', width: 300, height: 200 }, 'progressive SOF2');
  assert.deepEqual(readImageHeader(webpLossy(320, 240)), { format: 'webp', width: 320, height: 240 });
  assert.deepEqual(readImageHeader(webpLossless(4096, 1953)), { format: 'webp', width: 4096, height: 1953 });
  assert.deepEqual(readImageHeader(webpExtended(5000, 7)), { format: 'webp', width: 5000, height: 7 });
});

test('sniffs bytes and rejects unsupported or damaged headers clearly', () => {
  const gif = new Uint8Array([...enc('GIF89a'), 1, 0, 1, 0]);
  assert.throws(() => readImageHeader(gif), /Unsupported image format: use a PNG, JPEG or WebP/);
  assert.throws(() => readImageHeader(new Uint8Array()), /Unsupported image format/);
  assert.throws(() => readImageHeader(pngHead(10, 10).subarray(0, 20)), /PNG file looks damaged: its IHDR header is missing/);
  assert.throws(() => readImageHeader(jpegHead(10, 10).subarray(0, 30)), /JPEG file looks damaged/);
  assert.throws(() => readImageHeader(new Uint8Array([0xff, 0xd8, 0xff, 0xda, 0, 2])), /JPEG file looks damaged: it has no frame header/);
  assert.throws(() => readImageHeader(riff('ALPH', [0, 0, 0, 0])), /WebP file looks damaged: it has no VP8/);
  assert.throws(() => readImageHeader(riff('VP8 ', [0, 0, 0, 0, 0, 0, 1, 0, 1, 0])), /lossy frame header is invalid/);
});

test('dimension limits: 4096 per edge and 8,000,000 pixels', () => {
  checkImageDimensions(4096, 1953); // 7,999,488
  checkImageDimensions(1, 4096);
  assert.throws(() => checkImageDimensions(4097, 10), /4097 × 10 pixels; images can be at most 4096 pixels on each side/);
  assert.throws(() => checkImageDimensions(10, 4097), /at most 4096 pixels on each side/);
  assert.throws(() => checkImageDimensions(4096, 1954), /8,003,584\); images can have at most 8,000,000 pixels/);
  assert.throws(() => checkImageDimensions(0, 10), /invalid dimensions/);
});

// ---- decodeImagePlane ---------------------------------------------------

test('decodes the exact bytes it checked, with EXIF orientation, into a full-size PNG', async () => {
  const source = jpegHead(64, 32);
  const stub = installStub({ width: 64, height: 32 });
  const png = await decodeImagePlaneBytes(fileOf(source, 'photo.png', 'image/png'));

  assert.equal(stub.decodes.length, 1);
  const { blob, options } = stub.decodes[0];
  assert.equal(blob.type, 'image/jpeg', 'decodes by sniffed format, not the claimed MIME type');
  assert.deepEqual(new Uint8Array(await blob.arrayBuffer()), source);
  assert.deepEqual(options, { imageOrientation: 'from-image' });
  assert.deepEqual(stub.canvases, [{ width: 64, height: 32 }]);
  assert.equal(stub.draws.length, 1);
  assert.equal(stub.draws[0].length, 3, 'drawn at natural size, no crop or scale arguments');
  assert.deepEqual(stub.draws[0].slice(1), [0, 0]);
  assert.equal(stub.closed, 1);

  assert.deepEqual(png.subarray(0, 33), pngHead(64, 32));
});

test('accepts EXIF-rotated edges and an opaque RGB encoding; supports PNG and WebP', async () => {
  let stub = installStub({ width: 32, height: 64 });
  await decodeImagePlaneBytes(fileOf(jpegHead(64, 32)));
  assert.deepEqual(stub.canvases, [{ width: 32, height: 64 }]);

  stub = installStub({ width: 5, height: 5 }, { encode: (w, h) => new Blob([pngHead(w, h, 8, 2)]) });
  await decodeImagePlaneBytes(fileOf(pngHead(5, 5)));
  assert.equal(stub.decodes[0].blob.type, 'image/png');

  stub = installStub({ width: 7, height: 9 });
  await decodeImagePlaneBytes(fileOf(webpExtended(7, 9)));
  assert.equal(stub.decodes[0].blob.type, 'image/webp');
});

test('rejects a file over 16 MiB before reading or decoding it', async () => {
  const stub = installStub({ width: 1, height: 1 });
  const big = new File([new Uint8Array(MAX_IMAGE_FILE_BYTES + 1)], 'big.png');
  let read = false;
  Object.defineProperty(big, 'arrayBuffer', { value: async () => { read = true; return new ArrayBuffer(0); } });
  await rejects(decodeImagePlaneBytes(big), /16\.0 MiB; images can be at most 16\.0 MiB/);
  assert.equal(read, false);
  assert.equal(stub.decodes.length, 0);
  await rejects(decodeImagePlaneBytes(new File([], 'empty.png')), /empty/);
});

test('rejects oversized dimensions from the header without decoding', async () => {
  const stub = installStub({ width: 1, height: 1 });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(5000, 10))), /at most 4096 pixels on each side/);
  await rejects(decodeImagePlaneBytes(fileOf(webpLossless(4000, 2100))), /at most 8,000,000 pixels/);
  await rejects(decodeImagePlaneBytes(fileOf(jpegHead(10, 4100))), /at most 4096 pixels on each side/);
  await rejects(decodeImagePlaneBytes(fileOf(new Uint8Array(enc('GIF89a')))), /Unsupported image format/);
  assert.equal(stub.decodes.length, 0);
});

test('wraps decoder failures and catches a header that disagrees with the pixels', async () => {
  let stub = installStub({ width: 1, height: 1 }, { decodeError: new DOMException('The source image could not be decoded.', 'InvalidStateError') });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(8, 8))), /Could not decode this PNG image; the file may be damaged \(The source image could not be decoded\.\)/);

  stub = installStub({ width: 4096, height: 4096 });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(8, 8))), /decoded to 4096 × 4096, but its header says 8 × 8/);
  assert.equal(stub.canvases.length, 0);
  assert.equal(stub.closed, 1, 'the bitmap is closed on failure');
});

test('rejects a PNG result over 4 MiB without resizing', async () => {
  const stub = installStub({ width: 100, height: 100 }, {
    encode: (w, h) => new Blob([pngHead(w, h), new Uint8Array(MAX_PLANE_PNG_BYTES)], { type: 'image/png' }),
  });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(100, 100))), /4\.0 MiB once encoded as PNG; the limit is 4\.0 MiB\. Crop or shrink it first/);
  assert.deepEqual(stub.canvases, [{ width: 100, height: 100 }], 'one full-size attempt, no retry at a smaller size');
  assert.equal(stub.closed, 1);
});

test('rejects encoder output the engine could not use', async () => {
  installStub({ width: 4, height: 4 }, { encode: () => new Blob([new Uint8Array([0xff, 0xd8, 0xff, 0xe0])], { type: 'image/jpeg' }) });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(4, 4))), /did not produce a PNG/);

  installStub({ width: 4, height: 4 }, { encode: (w, h) => new Blob([pngHead(w, h, 16, 6)]) });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(4, 4))), /unsupported PNG \(bit depth 16, colour type 6, interlace 0\)/);

  installStub({ width: 4, height: 4 }, { encode: (w, h) => new Blob([pngHead(w, h, 8, 3)]) });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(4, 4))), /colour type 3/);

  installStub({ width: 4, height: 4 }, { encode: () => new Blob([pngHead(2, 2)]) });
  await rejects(decodeImagePlaneBytes(fileOf(pngHead(4, 4))), /encoded PNG is 2 × 2, not 4 × 4/);
});

test('decodeImagePlaneBytes returns verified PNG bytes', async () => {
  const source = pngHead(16, 12);
  installStub({ width: 16, height: 12 });
  const bytes = await decodeImagePlaneBytes(fileOf(source, 'photo.png', 'image/png'));
  assert.ok(bytes instanceof Uint8Array);
  assert.deepEqual(bytes.subarray(0, 33), pngHead(16, 12));
  assert.equal(encodeBase64(bytes), Buffer.from(bytes).toString("base64"));
});
