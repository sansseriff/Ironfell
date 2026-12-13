/**
 * How a capture's pixels map to its composition (`document_bridge/capture.rs`,
 * `Frame`). The engine reports the transform the picture was drawn with, so
 * mapping a pixel through it is exact, not an estimate.
 *
 * Pixel convention ("corner"): coordinates are continuous from the PNG's
 * top-left corner, x right and y down. Integer values are pixel edges, so
 * column i, row j covers [i, i+1) × [j, j+1) and its centre is
 * [i + 0.5, j + 0.5]. A 2D composition point p is at pixel
 * (p - origin) × density.
 *
 * `CapturePixels` summarises what the PNG shows, so a blank or single-colour
 * frame is a fact the agent reads, not one it must guess from the image.
 */

import type { CaptureFrame, CaptureFrame2d } from './capture';
export type { Box, CaptureOptions, CaptureFrame, CaptureFrame2d, CaptureFrame3d, CapturePixels } from './capture';

function planar(frame: CaptureFrame, what: string): CaptureFrame2d {
  if (frame?.dims === '2d') return frame;
  throw new Error(`${what}: ${frame?.dims === '3d' ? 'a 3D capture maps pixels to rays, not composition points; use iron.pick' : 'pass the frame a 2D capture returned'}`);
}

/** A capture's pixel (corner convention: [i + 0.5, j + 0.5] is pixel i, j's centre) as composition px. */
export function fromPixel(frame: CaptureFrame, pixel: [number, number]): [number, number] {
  const f = planar(frame, 'fromPixel');
  return [f.origin[0] + pixel[0] / f.density, f.origin[1] + pixel[1] / f.density];
}

/** A composition point as a capture's pixel (corner convention). */
export function toPixel(frame: CaptureFrame, point: [number, number]): [number, number] {
  const f = planar(frame, 'toPixel');
  return [(point[0] - f.origin[0]) * f.density, (point[1] - f.origin[1]) * f.density];
}
