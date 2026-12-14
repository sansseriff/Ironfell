import { documentArguments } from '../src-ui/runtime/protocol.generated';
import { describe, expect, test } from 'bun:test';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';
import { capturePicture } from '../src-ui/model/api';
import { fromPixel, toPixel, type CaptureFrame, type CaptureFrame2d, type CapturePixels } from '../src-ui/model/capture-frame';

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

function fakeHost(picture: CodeHost['picture']) {
  const calls: [string, unknown[]][] = [];
  const sources: string[] = [];
  const host: CodeHost = {
    command: async (command) => { const { fn, args } = documentArguments(command); calls.push([fn, args]); throw new Error(`unexpected rpc ${fn}`); },
    subscribe: () => () => {},
    picture: async (source) => { sources.push(source); return picture(source); },
    preview: async () => { throw new Error('unused'); },
    selection: () => [],
    undo: () => {},
  };
  return { tools: makeCodeTools(host), calls, sources };
}

describe('code-tools capture', () => {
  test('delegates 2D compositions (with embeds), 3D compositions, and 3D camera ids directly to host.picture', async () => {
    const { tools, calls, sources } = fakeHost(async (source) => ({
      name: `${source} composition`,
      mediaType: 'image/png',
      data: PNG,
      node: source.startsWith('#') ? source : '#1',
    }));

    for (const source of ['main', 'scene3d', '#42', '#cam1']) {
      const image = await tools.capture(source);
      expect(image).toEqual({ name: `${source} composition`, mediaType: 'image/png', data: PNG, node: source.startsWith('#') ? source : '#1' });
      expect('is3d' in image).toBe(false);
      expect('shows3d' in image).toBe(false);
      expect('image' in image).toBe(false);
    }

    expect(sources).toEqual(['main', 'scene3d', '#42', '#cam1']);
    expect(calls).toEqual([]);
  });

  test('propagates picture errors unchanged', async () => {
    const { tools, calls } = fakeHost(async () => {
      throw new Error('expected a 2D or 3D composition, or a camera in a 3D one');
    });

    await expect(tools.capture('#99')).rejects.toThrow('expected a 2D or 3D composition, or a camera in a 3D one');
    expect(calls).toEqual([]);
  });
});

/** A frame as the engine makes one (capture.rs `Frame::new`): content padded 16 px, shrunk to fit 1568 px. */
function frameFor(content: [number, number, number, number]): CaptureFrame2d {
  const region: [number, number, number, number] = [content[0] - 16, content[1] - 16, content[2] + 16, content[3] + 16];
  const [w, h] = [region[2] - region[0], region[3] - region[1]];
  const density = Math.min(1568 / Math.max(w, h), 1);
  const size: [number, number] = [Math.max(1, Math.ceil(w * density)), Math.max(1, Math.ceil(h * density))];
  return { dims: '2d', composition: '#5', pixel: 'corner', size, density, origin: [region[0], region[1]],
    bounds: [region[0], region[1], region[0] + size[0] / density, region[1] + size[1] / density], region, content };
}

describe('capture frames', () => {
  test('capturePicture keeps the engine frame and pixels beside the image', async () => {
    const frame = frameFor([40, 60, 140, 110]);
    // As capture.rs `Pixels::json` writes them: content inset 16 px on white.
    const pixels: CapturePixels = { uniform: false, corner: [255, 255, 255], transparent: 0.62, differs: 0.38, differsBounds: [16, 16, 116, 66] };
    const commands: unknown[] = [];
    const picture = await capturePicture(async (command) => {
      commands.push(command);
      if (command.op === 'picture') return JSON.stringify({ ok: true, ticket: 9 });
      return JSON.stringify((command as { cancel?: boolean }).cancel ? { ok: false } : { ok: true, node: '#5', frame, pixels, image: { name: '#5 composition', mediaType: 'image/png', data: PNG } });
    }, 'main');
    expect(picture).toEqual({ name: '#5 composition', mediaType: 'image/png', data: PNG, node: '#5', frame, pixels });
    expect(commands[0]).toEqual({ op: 'picture', source: 'main', region: null, density: null, panel: null });
    expect(commands.at(-1)).toEqual({ op: 'picture_poll', ticket: 9, cancel: true });
  });

  test('capturePicture reports a blank 3D picture as uniform and fully transparent, and omits pixels the engine did not send', async () => {
    const frame: CaptureFrame = { dims: '3d', composition: '#8', pixel: 'corner', size: [800, 600], camera: '#9' };
    const blank: CapturePixels = { uniform: true, corner: [255, 255, 255], transparent: 1, differs: 0, differsBounds: null };
    let sent: object = { ok: true, node: '#8', frame, pixels: blank, image: { name: '#8 composition', mediaType: 'image/png', data: PNG } };
    const engine = async (command: any) => JSON.stringify(command.op === 'picture' ? { ok: true, ticket: 4 } : command.cancel ? { ok: false } : sent);
    const picture = await capturePicture(engine, '#9');
    expect(picture.pixels).toEqual(blank);
    expect(picture.pixels!.uniform && picture.pixels!.transparent === 1).toBe(true);
    sent = { ok: true, node: '#8', frame, image: { name: '#8 composition', mediaType: 'image/png', data: PNG } };
    expect('pixels' in await capturePicture(engine, '#9')).toBe(false);
  });

  test('capturePicture sends a region, density or panel, and surfaces the engine refusing one', async () => {
    const commands: any[] = [];
    const engine = async (command: any) => {
      commands.push(command);
      if (command.op === 'picture') return JSON.stringify(command.density > 10 ? { ok: false, error: 'the picture would be 2000×200 px, over 1568 px a side' } : { ok: true, ticket: 3 });
      return JSON.stringify({ ok: true, node: '#5', frame: frameFor([0, 0, 10, 10]), image: { name: 'p', mediaType: 'image/png', data: PNG } });
    };
    await capturePicture(engine, 'main', undefined, { region: [10, 20, 110, 70], density: 2 });
    await capturePicture(engine, '#5', undefined, { panel: 'viewer' });
    expect(commands.filter(c => c.op === 'picture')).toEqual([
      { op: 'picture', source: 'main', region: [10, 20, 110, 70], density: 2, panel: null },
      { op: 'picture', source: '#5', region: null, density: null, panel: 'viewer' },
    ]);
    await expect(capturePicture(engine, 'main', undefined, { region: [0, 0, 100, 10], density: 20 })).rejects.toThrow('over 1568 px');
  });

  test('iron.capture passes crop options through and refuses unknown ones', async () => {
    const asked: unknown[] = [];
    const host: CodeHost = {
      command: async ({ op: fn }) => { if (fn === 'version') return { version: 1, instance: 'A', scope: null }; throw new Error(`unexpected rpc ${fn}`); },
      subscribe: () => () => {},
      picture: async (_source, options) => { asked.push(options); return { name: 'p', mediaType: 'image/png', data: PNG, node: '#5', frame: frameFor([0, 0, 10, 10]) }; },
      preview: async () => { throw new Error('unused'); },
      selection: () => [],
      undo: () => {},
    };
    const tools = makeCodeTools(host);
    const ok = await tools.run(`await iron.capture('main'); await iron.capture('main', { region: [0, 0, 50, 40], density: 3 }); await iron.capture('main', { panel: 'viewer' });`);
    expect(ok.ok).toBe(true);
    expect(asked).toEqual([{}, { region: [0, 0, 50, 40], density: 3 }, { panel: 'viewer' }]);
    const typo = await tools.run(`await iron.capture('main', { regoin: [0, 0, 1, 1] })`);
    expect(typo).toMatchObject({ ok: false, error: 'Error: capture: unknown option regoin; expected region, density or panel' });
    expect(asked.length).toBe(3);
  });

  test('pixel ↔ composition round-trips at 1:1 and shrunk, at any offset', () => {
    const contents: [number, number, number, number][] = [
      [0, 0, 300, 200], [-412.25, 87.5, -12.75, 391], [1234.5, -987.25, 1834.5, -587.25], [-2000, -500, 3000, 700], [10.3, 20.7, 4010.3, 9020.7],
    ];
    for (const content of contents) {
      const frame = frameFor(content);
      expect(frame.size[0] <= 1568 && frame.size[1] <= 1568).toBe(true);
      // The region's corner is pixel [0, 0]; the far corner of bounds is the PNG's.
      expect(fromPixel(frame, [0, 0])).toEqual(frame.origin);
      const far = toPixel(frame, [frame.bounds[2], frame.bounds[3]]);
      expect(far[0]).toBeCloseTo(frame.size[0], 9);
      expect(far[1]).toBeCloseTo(frame.size[1], 9);
      for (const pixel of [[0.5, 0.5], [17, 3.5], [frame.size[0] - 0.5, frame.size[1] - 0.5]] as [number, number][]) {
        const back = toPixel(frame, fromPixel(frame, pixel));
        expect(back[0]).toBeCloseTo(pixel[0], 9);
        expect(back[1]).toBeCloseTo(pixel[1], 9);
      }
      // The content lies inside the picture.
      for (const corner of [[content[0], content[1]], [content[2], content[3]]] as [number, number][]) {
        const [x, y] = toPixel(frame, corner);
        expect(x >= 0 && y >= 0 && x <= frame.size[0] && y <= frame.size[1]).toBe(true);
      }
    }
    // At 1:1, pixel [16, 16] is the content's corner and pixel (0, 0)'s centre is half a px in.
    const one = frameFor([40, 60, 140, 110]);
    expect(one.density).toBe(1);
    expect(fromPixel(one, [16, 16])).toEqual([40, 60]);
    expect(fromPixel(one, [0.5, 0.5])).toEqual([24.5, 44.5]);
    // Shrunk to fit: 5032 px wide at 1568, so 10 picture px span 32.09… composition px.
    const big = frameFor([-2000, -500, 3000, 700]);
    expect(big.density).toBeCloseTo(1568 / 5032, 12);
    expect(fromPixel(big, [10, 0])[0] - big.origin[0]).toBeCloseTo(10 * 5032 / 1568, 9);
  });

  test('a 3D frame refuses composition mapping', () => {
    const frame: CaptureFrame = { dims: '3d', composition: '#8', pixel: 'corner', size: [800, 600], camera: '#9' };
    expect(() => fromPixel(frame, [1, 1])).toThrow('maps pixels to rays');
    expect(() => toPixel(frame, [1, 1])).toThrow('maps pixels to rays');
  });

  test('iron.capture in a script attaches the image and maps a pixel to what is there', async () => {
    const frame = frameFor([-412.25, 87.5, -12.75, 391]);
    const queries: any[] = [];
    const host: CodeHost = {
      command: async (command) => { const { fn, args } = documentArguments(command);
        if (fn === 'version') return { version: 1, instance: 'A', scope: null };
        if (fn !== 'spatial_query') throw new Error(`unexpected rpc ${fn}`);
        const q = JSON.parse(args[0] as string);
        queries.push(q);
        return [{ id: '#21', bounds: [-400, 100, -300, 150] }];
      },
      subscribe: () => () => {},
      picture: async () => ({ name: '#5 composition', mediaType: 'image/png', data: PNG, node: '#5', frame }),
      preview: async () => { throw new Error('unused'); },
      selection: () => [],
      undo: () => {},
    };
    const tools = makeCodeTools(host);
    const r = await tools.run(`
      const shot = await iron.capture('main');
      const point = iron.fromPixel(shot.frame, [40.5, 30.5]);
      return { node: shot.node, dims: shot.frame.dims, point, back: iron.toPixel(shot.frame, point), hits: await iron.atPoint(shot.frame.composition, point) };
    `);
    expect(r.ok).toBe(true);
    const point = [frame.origin[0] + 40.5, frame.origin[1] + 30.5];
    expect(r.returned).toEqual({ node: '#5', dims: '2d', point, back: [40.5, 30.5], hits: [{ id: '#21', bounds: [-400, 100, -300, 150] }] });
    expect(queries).toEqual([{ in: '#5', point }]);
    // The PNG goes out as an attachment, not base64 in the text.
    expect(r.images).toEqual([{ name: '#5 composition', mediaType: 'image/png', data: PNG }]);
  });
});
