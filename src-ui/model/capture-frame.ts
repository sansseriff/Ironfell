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

export type Box = [number, number, number, number];

/** What a 2D capture frames (capture.rs `Crop`); a 3D capture takes none of these.
 *  Without region or panel it frames the content, padded 16 px. Any picture over
 *  1568 px a side is refused, except a default density, which shrinks to fit. */
export interface CaptureOptions {
  /** A fixed region, composition px: [x0, y0, x1, y1], finite, x0 < x1, y0 < y1. */
  region?: Box;
  /** PNG px per composition px, > 0. Default 1 (a region or content, shrunk to fit)
   *  or the panel's window px per composition px (one PNG px per screen px). */
  density?: number;
  /** A workspace panel showing this composition in 2D: frame what it shows now. Not with region. */
  panel?: string;
}

/** A 2D capture: pixel ↔ composition px. */
export interface CaptureFrame2d {
  dims: '2d';
  /** The composition captured, `#id`. */
  composition: string;
  pixel: 'corner';
  /** The PNG's width and height, px. */
  size: [number, number];
  /** PNG px per composition px: as requested, else 1 or less to fit 1568 px. */
  density: number;
  /** The composition point at pixel [0, 0], the PNG's top-left corner. */
  origin: [number, number];
  /** What the whole PNG covers, composition px: origin + size / density. */
  bounds: Box;
  /** What it is framed on: the requested region (a panel's visible one), else the
   *  content padded by 16 px. bounds is this, rounded up to whole pixels. */
  region: Box;
  /** The painted content's bounds, composition px, inside the region or not; null when nothing paints. */
  content: Box | null;
  /** The panel whose visible region was framed, when one was asked for. */
  panel?: string;
}

/** A 3D capture: its size and camera. Its pixels are rays, not composition points. */
export interface CaptureFrame3d {
  dims: '3d';
  composition: string;
  pixel: 'corner';
  size: [number, number];
  /** The camera node pictured through; null for the derived default view. */
  camera: string | null;
}

export type CaptureFrame = CaptureFrame2d | CaptureFrame3d;

/** What a capture's pixels hold (capture.rs `Pixels`), measured on the PNG as
 *  flattened onto white: what was drawn, not why. A uniform picture may be blank
 *  or one fill; `transparent` tells them apart. Shares are 0..1 of all pixels. */
export interface CapturePixels {
  /** Every pixel shows the same colour as the top-left one. */
  uniform: boolean;
  /** The top-left pixel's colour as encoded, sRGB 0..255. */
  corner: [number, number, number];
  /** The share the renderer left fully transparent (white in the PNG). 1 with
   *  uniform: nothing was drawn. */
  transparent: number;
  /** The share whose colour differs from `corner`. */
  differs: number;
  /** The box those cover, PNG px in the corner convention ([x0, y0, x1, y1], x1 and y1
   *  exclusive); null when uniform. Map a 2D one with fromPixel. */
  differsBounds: Box | null;
}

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
