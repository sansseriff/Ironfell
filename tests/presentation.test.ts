/**
 * The presentation frame and the final check after an agent's last edit (`iron.verify`).
 * Modelled on optical trial A: a generated side view reaching y = 1304 on a page the person
 * sees as 1600 × 1000, verified only through a content-framed capture and a custom crop.
 */
import { describe, expect, test } from 'bun:test';
import { makeCodeTools, type CodeHost } from '../src-ui/model/code-tools';
import { PRESENTATION, presentationOf, type Box, type CaptureFrame2d, type CaptureOptions } from '../src-ui/model/capture-frame';
import { PREVIEW_DEFAULT } from '../src-ui/runtime/preview';

const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';
const OFF_PAGE: Box = [15.6, 8, 1444, 1304];
const FIXED: Box = [15.6, 8, 1444, 990];

/** One 2D page "main" (#1) whose code model #22 draws a note (#40) and an axis (#41). `content`
 *  is what paints; each commit applies `next` (when set) and makes a new version. */
function bench(o: { content?: Box; blank?: boolean; empty?: boolean } = {}) {
  const state = { version: 4, content: o.content ?? OFF_PAGE, next: null as Box | null, blank: !!o.blank, bumpDuringPicture: false };
  const pictures: { source: string; options: CaptureOptions }[] = [];
  const reports: unknown[] = [];
  const page = { id: '#1', type: 'composition', name: 'main', parent: null, childCount: o.empty ? 0 : 8, derivedCount: 0, leaves: { 'composition.dims': { resolved: '2d' } } };
  const past = () => state.content[3] > 1000 + 1
    ? [{ side: 'bottom', by: Math.round((state.content[3] - 1000) * 10) / 10, items: 2, examples: ['#40 "As found, L2 sat 0.4 mm high"', '#41'] }]
    : [];
  const host = {
    command: async (c: any) => {
      switch (c.op) {
        case 'version': return { version: state.version, instance: 'A', scope: null };
        case 'doc_find': return { version: state.version, nodes: [page], truncated: false, total: 1 };
        case 'doc_tree': {
          const { scope } = JSON.parse(c.query_json);
          const leaf = { id: scope, owners: [{ kind: 'item', item: '#parent', model: '#22', models: ['#22'], key: scope === '#40' ? 'note2' : 'axis' }] };
          return { version: state.version, nodes: [scope === '#40' || scope === '#41' ? leaf : page], truncated: false, total: 1 };
        }
        case 'tx_apply':
          if (state.next) state.content = state.next;
          return { ok: true, version: ++state.version, layout_pages: {'#1': 'main'}, aliases: {}, models: [] };
        case 'agent_undo': return { ok: true, version: ++state.version, models: [] };
        case 'scene_views': return [{ group: '#27', composition: '#1', model: '#22', models: ['#22'],
          items: [{ id: '#40', key: 'note2', kind: 'text', bounds: [255, 1268, 900, 1304] }, { id: '#41', key: 'axis', kind: 'line', bounds: [255, 1100, 1425, 1101] }] }];
        case 'spatial_query': {
          const q = c.query;
          if (q.report) { reports.push(q); return { view: [0, 0, ...q.report], overlappingTexts: [], overlapCount: 0, clippedTexts: [], clippedCount: 0, pastEdge: past(), largestEmpty: null }; }
          if (q.ids) return Object.fromEntries(q.ids.map((id: string) => [id, id === '#40' ? [255, 1268, 900, 1304] : [255, 1100, 1425, 1101]]));
          return [];
        }
        default: throw new Error(`unexpected ${c.op}`);
      }
    },
    subscribe: (_: unknown, cb: (v: unknown) => void) => { cb({ done: true, seq: state.version, models: [] }); return () => {}; },
    picture: async (source: string, options: CaptureOptions = {}) => {
      pictures.push({ source, options });
      const c = state.content;
      const region = options.region ?? [c[0] - 16, c[1] - 16, c[2] + 16, c[3] + 16] as Box;
      const density = Math.min(1, 1568 / Math.max(region[2] - region[0], region[3] - region[1]));
      const version = state.version;
      if (state.bumpDuringPicture) state.version++;
      const frame: CaptureFrame2d = { dims: '2d', composition: '#1', pixel: 'corner', size: [Math.ceil((region[2] - region[0]) * density), Math.ceil((region[3] - region[1]) * density)],
        density, origin: [region[0], region[1]], bounds: region, region, content: state.blank ? null : c };
      const pixels = state.blank
        ? { uniform: true, corner: [255, 255, 255], transparent: 1, differs: 0, differsBounds: null }
        : { uniform: false, corner: [255, 255, 255], transparent: 0.6, differs: 0.2, differsBounds: [0, 0, 10, 10] };
      return { name: `${source} composition`, mediaType: 'image/png', data: PNG, node: '#1', version, frame, pixels };
    },
    preview: async () => { throw new Error('unused'); },
    selection: () => [],
  } as unknown as CodeHost;
  return { tools: makeCodeTools(host), state, pictures, reports };
}

const edit = `const tx = await iron.tx(); tx.setParam('#3', 2); await tx.commit('side view');`;

describe('the presentation frame', () => {
  test('is one box: layout reports and previews measure against it', async () => {
    expect(PRESENTATION).toEqual([0, 0, 1600, 1000]);
    expect(PREVIEW_DEFAULT).toEqual([1600, 1000]);
    const b = bench();
    await b.tools.run(edit);
    expect(b.reports).toEqual([{ in: '#1', report: [1600, 1000] }]);
  });

  test('a capture says it is not the presentation frame and what content runs past it', async () => {
    const b = bench();
    const content = await b.tools.run(`return (await iron.capture('main')).frame.presentation;`);
    expect(content.returned).toMatchObject({ frame: [0, 0, 1600, 1000], matches: false, contentPast: [{ side: 'bottom', by: 304 }] });
    expect(content.returned.note).toContain('that part lies outside the standard page');
    expect(content.returned.note).toContain('iron.verify()');

    // Trial A's crop showed the side view whole; the frame still says the page is cut off.
    const crop = await b.tools.run(`return (await iron.capture('main', { region: [200, 880, 1440, 1300], density: 0.8 })).frame.presentation;`);
    expect(crop.returned).toMatchObject({ matches: false, contentPast: [{ side: 'bottom', by: 304 }] });
    expect(crop.returned.note).toContain('[200, 880, 1440, 1300], not the presentation frame');

    // The MCP iron_capture tool forwards only node, frame and pixels: the frame carries it.
    const shot = await b.tools.capture('main') as any;
    expect(shot.frame.presentation.contentPast).toEqual([{ side: 'bottom', by: 304 }]);
  });

  test('a presentation-frame capture of content that fits matches with nothing to say', () => {
    const frame: CaptureFrame2d = { dims: '2d', composition: '#1', pixel: 'corner', size: [1568, 980], density: 0.98, origin: [0, 0], bounds: [0, 0, 1600, 1000], region: [0, 0, 1600, 1000], content: FIXED };
    expect(presentationOf(frame)).toEqual({ frame: [0, 0, 1600, 1000], matches: true, contentPast: [] });
    expect(presentationOf({ ...frame, region: [-50, 0, 1700, 1000], panel: 'viewer' }).note).toContain("panel viewer's view");
  });
});

describe('the final check after the last edit', () => {
  test('trial A: edits, a content capture and a crop never verify; verify finds and locates the clipping; the correction passes', async () => {
    const b = bench();

    // Call 7: the fix and the side view, committed. No capture is forced; the run says it is unverified
    // and carries the commit's own layout report.
    const committed = await b.tools.run(edit) as any;
    expect(b.pictures).toEqual([]);
    expect(committed.presentation).toMatchObject({ verified: false, version: 5 });
    expect(committed.presentation.next).toContain('await iron.verify()');
    expect(committed.presentation.layout['main (#1)'].pastEdge[0]).toMatchObject({ side: 'bottom', by: 304 });

    // Calls 8–9: a crop and a content capture do not count as a final check.
    const looked = await b.tools.run(`await iron.capture('main', { region: [200, 880, 1440, 1300] }); await iron.capture('main');`) as any;
    expect(looked.presentation).toBeUndefined();
    const again = await b.tools.run(`${edit} await iron.capture('main');`) as any;
    expect(again.presentation.verified).toBe(false);

    // The final check: exactly the presentation frame, failing, with the generated items located.
    const failed = await b.tools.run(`return await iron.verify();`) as any;
    expect(b.pictures.at(-1)).toEqual({ source: '#1', options: { region: [0, 0, 1600, 1000] } });
    expect(failed.images).toHaveLength(1);
    expect(failed.returned).toMatchObject({ ok: false, version: 6, frame: [0, 0, 1600, 1000] });
    const main = failed.returned.pages[0];
    expect(main).toMatchObject({ page: 'main', id: '#1', ok: false, problems: ['past the frame'] });
    expect(main.frame.presentation.matches).toBe(true);
    expect(main.image).toBe('[#1 composition: image 1, attached]');
    expect(main.outside[0]).toMatchObject({ side: 'bottom', by: 304, items: 2 });
    expect(main.outside[0].fix).toContain('y ≤ 1000');
    expect(main.outside[0].examples).toEqual([
      { id: '#40', text: 'As found, L2 sat 0.4 mm high', bounds: [255, 1268, 900, 1304], model: '#22', key: 'note2' },
      { id: '#41', bounds: [255, 1100, 1425, 1101], model: '#22', key: 'axis' },
    ]);
    expect(failed.presentation).toEqual({ verified: true, version: 6, ok: false, failing: ['main'], next: 'Fix what iron.verify() reported, then verify again.' });

    // The correction is an edit: the earlier check no longer stands.
    b.state.next = FIXED;
    const corrected = await b.tools.run(edit) as any;
    expect(corrected.presentation).toMatchObject({ verified: false, version: 7 });
    expect(corrected.presentation.layout).toBeUndefined();

    const passed = await b.tools.run(`return await iron.verify('main');`) as any;
    expect(passed.returned.ok).toBe(true);
    expect(passed.returned.pages[0]).toMatchObject({ page: 'main', ok: true });
    expect(passed.returned.pages[0].outside).toBeUndefined();
    expect(passed.returned.pages[0].frame.presentation).toEqual({ frame: [0, 0, 1600, 1000], matches: true, contentPast: [] });
    expect(passed.presentation).toEqual({ verified: true, version: 7, ok: true });

    // An undo is an edit too.
    const undone = await b.tools.run(`await iron.undo();`) as any;
    expect(undone.presentation).toMatchObject({ verified: false, version: 8 });
  });

  test('verifying in the same run after the last edit counts', async () => {
    const b = bench({ content: FIXED });
    const r = await b.tools.run(`${edit} const v = await iron.verify(); return v.ok;`) as any;
    expect(r.returned).toBe(true);
    expect(r.presentation).toEqual({ verified: true, version: 5, ok: true });
  });

  test('an edit landing while verifying makes the check stale, not a success', async () => {
    const b = bench({ content: FIXED });
    await b.tools.run(edit);
    b.state.bumpDuringPicture = true;
    const r = await b.tools.run(`return await iron.verify();`) as any;
    expect(r.returned).toMatchObject({ ok: false, stale: true });
    expect(r.returned.next).toContain('again');
    expect(r.presentation).toMatchObject({ verified: false, version: 5 });
  });

  test('no eligible pages never counts as a pass', async () => {
    const r = await bench({ empty: true }).tools.run('return await iron.verify();') as any;
    expect(r.returned).toMatchObject({ ok: false, pages: [] });
    expect(r.presentation.verified).toBe(false);
  });

  test('a stale recheck cannot reuse an earlier success', async () => {
    const b = bench({ content: FIXED });
    await b.tools.run('await iron.verify();');
    b.state.bumpDuringPicture = true;
    const r = await b.tools.run('return await iron.verify();') as any;
    expect(r.returned.stale).toBe(true);
    expect(r.presentation.verified).toBe(false);
  });

  test('a blank page fails the check', async () => {
    const b = bench({ blank: true, content: FIXED });
    const r = await b.tools.run(`return await iron.verify();`) as any;
    expect(r.returned.pages[0]).toMatchObject({ ok: false, problems: ['blank'] });
  });

  test('read-only runs carry no presentation status', async () => {
    const b = bench();
    const r = await b.tools.run(`return 1;`) as any;
    expect(r.presentation).toBeUndefined();
  });
});
