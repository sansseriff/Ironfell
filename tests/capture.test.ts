import { describe, expect, test } from 'bun:test';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

function fakeHost(picture: CodeHost['picture']) {
  const calls: [string, unknown[]][] = [];
  const sources: string[] = [];
  const host: CodeHost = {
    call: async (fn, args) => { calls.push([fn, args]); throw new Error(`unexpected rpc ${fn}`); },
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
