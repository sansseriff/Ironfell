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

import type { Box, CaptureFrame, CaptureFrame2d, Presentation } from './capture';
export type { Box, CaptureOptions, CaptureFrame, CaptureFrame2d, CaptureFrame3d, CapturePixels, Presentation } from './capture';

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

/** The presentation frame: what the person sees of a 2D page at 1:1, composition px.
 *  The layout report, previews and `iron.verify` all measure against this one box. */
export const PRESENTATION: Box = [0, 0, 1600, 1000];
/** Its width and height, px. */
export const PRESENTATION_SIZE: [number, number] = [PRESENTATION[2] - PRESENTATION[0], PRESENTATION[3] - PRESENTATION[1]];

type Side = Presentation['contentPast'][number]['side'];

/** Content beyond `frame`'s sides by more than a pixel, rounded to 0.1 px. */
export function pastSides(content: Box | null, frame: Box = PRESENTATION): { side: Side; by: number }[] {
  if (!content) return [];
  const r1 = (v: number) => Math.round(v * 10) / 10;
  const sides: [Side, number][] = [['left', frame[0] - content[0]], ['top', frame[1] - content[1]], ['right', content[2] - frame[2]], ['bottom', content[3] - frame[3]]];
  return sides.filter(([, by]) => by > 1).map(([side, by]) => ({ side, by: r1(by) }));
}

/** A 2D capture's relation to the presentation frame, from what the engine reported. */
export function presentationOf(frame: CaptureFrame2d, view: Box = PRESENTATION): Presentation {
  const near = (a: number, b: number) => Math.abs(a - b) <= 1;
  const matches = frame.region.every((v, i) => near(v, view[i]));
  const contentPast = pastSides(frame.content, view);
  const framed = frame.panel ? `panel ${frame.panel}'s view` : matches ? 'the presentation frame' : `[${frame.region.map(Math.round).join(', ')}], not the presentation frame`;
  const past = contentPast.map((p) => `${p.side} by ${p.by} px`).join(', ');
  const note = contentPast.length
    ? `Framed on ${framed}. Content runs past the ${view[2] - view[0]} × ${view[3] - view[1]} presentation frame (${past}); that part lies outside the standard page. Fix it, then check with iron.verify().`
    : matches ? undefined : `Framed on ${framed}: the standard page is [${view.join(', ')}]. Check that with iron.verify().`;
  return { frame: view, matches, contentPast, ...(note ? { note } : {}) };
}
