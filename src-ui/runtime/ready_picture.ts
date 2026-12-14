import { capturePicture, type DocumentCall } from '../model/api';
import type { CaptureOptions } from '../model/capture-frame';
import type { CaptureFonts } from './capture_fonts';

interface PictureHost {
  call: DocumentCall;
  fonts: CaptureFonts;
  models(): Promise<void>;
  textures(source: string): Promise<void>;
}

/** Read the engine directly. Frame notifications can still describe the previous commit.
 * A live draw crossing a commit must repeat readiness, including texture demand. */
export async function readyPicture(host: PictureHost, source: string, options: CaptureOptions, signal: AbortSignal) {
  // A missing texture or an unresponsive host must not hold a cancelled caller.
  signal.throwIfAborted();
  let cancel!: () => void;
  const stopped = new Promise<never>((_, reject) => {
    cancel = () => reject(signal.reason);
    signal.addEventListener('abort', cancel, { once: true });
  });
  try {
    return await Promise.race([stopped, drawReady(host, source, options, signal)]);
  } finally {
    signal.removeEventListener('abort', cancel);
  }
}

async function drawReady(host: PictureHost, source: string, options: CaptureOptions, signal: AbortSignal) {
  const identity = async () => JSON.parse(await host.call({ op: 'version' })) as { instance: string; version: number };
  signal.throwIfAborted();
  let before = await identity();
  for (let attempt = 0; attempt < 3; attempt++) {
    signal.throwIfAborted();
    await host.models();
    signal.throwIfAborted();
    await host.textures(source);
    const picture = await host.fonts.capture(signal, () => capturePicture(host.call, source, signal, options));
    const after = await identity();
    signal.throwIfAborted();
    if (before.instance !== after.instance) throw new Error('Document replaced during capture');
    if (before.version === after.version) return { ...picture, version: after.version };
    before = after;
  }
  throw new Error('Document kept changing during capture. Retry or preview a snapshot.');
}
