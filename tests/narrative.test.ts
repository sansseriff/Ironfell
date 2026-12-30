// plans/specs/narrative-panel.md phase 2: stored blocks to editor nodes and
// back, and the block edits that turn the store's list into the editor's.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { schema } from '../src-ui/narrative/schema';
import { blockOf, diff, nodeOf, OBJECT, sameContent, type StoredBlock } from '../src-ui/narrative/convert';

const block = (id: string, text: string, extra: Partial<StoredBlock> = {}): StoredBlock => ({ id, kind: 'paragraph', level: 1, show: '', focus: '', text, marks: [], ...extra });

test('a block survives the editor unchanged', () => {
  const samples: StoredBlock[] = [
    block('#1', `The box is ${OBJECT} wide, and **bold**.`, {
      marks: [
        { type: 'mention', start: 4, end: 7, target: '#4' },
        { type: 'value', start: 11, end: 12, target: '#4.size.w', digits: 0 },
        { type: 'strong', start: 23, end: 31 },
        { type: 'em', start: 0, end: 3 },
      ],
    }),
    block('#2', 'A heading', { kind: 'heading', level: 2 }),
    block('#3', 'The bench', { kind: 'view', show: 'bench', focus: '#9', set: { '#7c.let.value': '1' } }),
    block('#4', 'let x = 1;\nlet y = 2;', { kind: 'code' }),
    block('#6', 'Then the lens slides in.', { marks: [{ type: 'go', start: 5, end: 24, set: { '#7c.let.value': '3', until: 'later' }, focus: '#4 #9' }, { type: 'em', start: 14, end: 20 }] }),
    block('#7', `Width ${OBJECT} now`, { marks: [{ type: 'go', start: 0, end: 11, set: { '#7c.let.value': '4' } }, { type: 'value', start: 6, end: 7, target: '#7c.let.value' }] }),
    block('#8', `${OBJECT}Go on.Go on.`, { marks: [{ type: 'go', start: 0, end: 1, set: { time: '#9' } }, { type: 'value', start: 0, end: 1, target: '#4.size.w' }, ...[1, 7].map((start) => ({ type: 'go', id: `s${start}`, start, end: start + 6, set: { '#7c.let.value': '1' } }))] }),
    block('#5', 'µ😀 overlapping', { marks: [{ type: 'strong', start: 0, end: 7 }, { type: 'link', start: 4, end: 15, href: 'https://x' }] }),
  ];
  for (const b of samples) {
    const node = nodeOf(schema, b);
    assert.equal(node.attrs.id, b.id);
    const back = blockOf(node);
    assert.ok(sameContent(back, b), `${JSON.stringify(b)}\n→ ${JSON.stringify(back)}`);
  }
});

test('the diff: set, insert after a split, delete, move', () => {
  const stored = [block('#a', 'one'), block('#b', 'two'), block('#c', 'three'), block('#d', 'four')];
  const content = (text: string) => ({ ...block('', text) });
  // #b was split (the second half keeps #b's id), #c deleted, #a moved to the end.
  const editor = [
    { id: '#b', content: content('tw') },
    { id: '#b', content: content('o') },
    { id: '#d', content: content('four') },
    { id: '#a', content: content('one') },
  ];
  const { edits, keys } = diff(stored, editor);
  assert.deepEqual(edits.map((e) => [e.op, e.id ?? e.key, e.after ?? null]), [
    ['delete', '#c', null],
    ['set', '#b', null],
    ['insert', 'n1', '#b'],
    ['move', '#a', '#d'],
  ]);
  assert.equal(keys.get(1), 'n1');
  assert.deepEqual(diff(stored, stored.map((b) => ({ id: b.id, content: b }))).edits, [], 'no change, no edits');
});
