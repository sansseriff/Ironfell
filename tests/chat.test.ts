import { test } from 'node:test';
import assert from 'node:assert/strict';
import { appliedEdits, contentParts, failureSummary, safeChatUrl, chatHistory, shouldSubmit, narrativeMode, nearBottom, type ChatTurn } from '../src-ui/chat/conversation';
import { boundedHistory } from '../src-ui/model/conversation';

test('content parts preserve prose and ordered composition visuals', () => {
  const parts = contentParts('## Explanation\n\nThe **beam** is here.\n\n::view{show="optics" focus=#4}\n\nMore prose.\n\n::view{show=main}\n');
  assert.deepEqual(parts.map(part => part.kind), ['markdown', 'view', 'markdown', 'view']);
  assert.deepEqual(parts[1], { kind: 'view', show: 'optics', focus: '#4' });
  assert.deepEqual(parts[3], { kind: 'view', show: 'main', focus: '' });
});

test('visual-looking code and malformed directives are never executed as cards', () => {
  for (const text of ['```text\n::view{show=secret}\n```', '::view{show=main onclick=evil}', '::view{show="unterminated}', '<script>window.evil=true</script>']) {
    const parts = contentParts(text);
    assert.equal(parts.length, 1);
    assert.equal(parts[0].kind, 'markdown');
  }
});

test('links/images reject executable, local, data, relative and credentialed addresses', () => {
  for (const address of ['javascript:alert(1)', 'data:image/svg+xml,<svg/>', 'file:///etc/passwd', '/relative', 'https://user:password@example.com', 'javascript&#58;alert(1)']) assert.equal(safeChatUrl(address), null);
  assert.equal(safeChatUrl('https://example.com/a'), 'https://example.com/a');
  assert.equal(safeChatUrl('mailto:reader@example.com'), 'mailto:reader@example.com');
  assert.equal(safeChatUrl('http://example.com/image.png', true), null);
  assert.equal(safeChatUrl('https://example.com/image.png', true), 'https://example.com/image.png');
});

test('conversation history excludes failures, preserves edit context and is bounded', () => {
  const good: ChatTurn = { id: 'one', instruction: 'make a rectangle', target: 'document', status: 'completed', startedAt: 0, result: { ok: true, note: 'Created it.', edit: '<edit/>', attempts: 1, outcome: null, transport: 'fixture' } };
  assert.deepEqual(chatHistory([good, { ...good, id: 'failed', status: 'failed' }, { ...good, id: 'pending', status: 'running' }]), [{ role: 'user', content: 'make a rectangle' }, { role: 'assistant', content: 'Created it.\n\n<edit/>\n\n[edit not applied]' }]);
  const applied: ChatTurn = { ...good, result: { ...good.result!, trace: [{ attempt: 1, kind: 'edit', ok: true, version: 9 }] } };
  assert.equal(chatHistory([applied])[1].content, 'Created it.\n\n<edit/>\n\n[applied v9]');
  const history = boundedHistory(Array.from({ length: 30 }, () => ({ role: 'user' as const, content: 'a'.repeat(20000) })));
  assert.ok(history.length <= 12);
  assert.ok(history.every(message => message.content.length <= 8000));
  assert.ok(history.reduce((sum, message) => sum + message.content.length, 0) <= 48000);
});

test('history never cuts inside an edit: a long one becomes a marker, then the prose is cut at a line', () => {
  const edit = `<edit expect-version="3">${'<rect name="r" x="1" y="2" w="3" h="4"/>'.repeat(300)}<set id="#A" x="1"/></edit>`;
  const [message] = boundedHistory([{ role: 'assistant', content: `Made 300 rects.\n\n${edit}\n\n[applied v4]` }]);
  assert.equal(message.content, `Made 300 rects.\n\n<edit elided="300 rect, 1 set" chars="${edit.length}"/>\n\n[applied v4]`);
  const prose = Array.from({ length: 400 }, (_, i) => `Line ${i} of a long answer.`).join('\n');
  const [cut] = boundedHistory([{ role: 'assistant', content: prose }]);
  assert.ok(cut.content.length <= 8000);
  assert.match(cut.content, /\nLine \d+ of a long answer\.\n\[… \d+ characters omitted\]$/);
});

test('composer submits on Enter, IME safe, non-repeating, with newline modifiers preserved', () => {
  const key = { key: 'Enter', isComposing: false, repeat: false, shiftKey: false, altKey: false, metaKey: false, ctrlKey: false };
  assert.equal(shouldSubmit(key), true);
  assert.equal(shouldSubmit({ ...key, metaKey: true }), true);
  assert.equal(shouldSubmit({ ...key, ctrlKey: true }), true);
  for (const event of [{ isComposing: true }, { keyCode: 229 }, { repeat: true }, { shiftKey: true }, { altKey: true }, { key: 'a' }]) assert.equal(shouldSubmit({ ...key, ...event }), false);
});

test('layout modes validate stored values and scroll follow uses the reader position', () => {
  assert.equal(narrativeMode('exploration'), 'exploration');
  assert.equal(narrativeMode('hybrid'), 'hybrid');
  assert.equal(narrativeMode('corrupt-local-storage'), 'authoring');
  assert.equal(nearBottom(100, 500, 400), true);
  assert.equal(nearBottom(0, 1000, 400), false);
});

test('a rejected edit reads as a sentence, not markup', () => {
  const failure = '<edit-failed applied="none" version="14">\n  <error kind="parse">instance.def: not a valid id: &quot;#$def&quot; at line 1</error>\n</edit-failed>';
  assert.equal(failureSummary({ failure, errors: ['instance.def: not a valid id: "#$def" at line 1'] }, 2), 'The edit was rejected after 2 attempts, so nothing changed: instance.def: not a valid id: "#$def" at line 1');
  assert.equal(failureSummary({ failure: 'plain words' }), 'plain words');
});

test('the edit forming is described verb by verb (the engine reads it, iron_document::reply::stream)', async () => {
  const { describeVerb } = await import('../src-ui/chat/conversation');
  const verb = (name: string, attrs: [string, string][]) => describeVerb({ name, attrs, closed: true });
  assert.deepEqual([
    verb('rect', [['id', '$a'], ['name', 'pump body'], ['x', '1']]),
    verb('set', [['id', '#4'], ['x', '2'], ['fill.color', '#f00']]),
    verb('import-svg', [['in', '#1']]),
    verb('delete', [['id', '#3']]),
    verb('change', [['op', '$a'], ['x', '1']]),
    verb('drop', [['op', '4']]),
  ], ['Create rect "pump body"', 'Set #4 · x, fill.color', 'Import SVG', 'Delete #3', 'Change $a · x', 'Drop 4']);
});

test('progress folds phases, reasoning and text into labelled steps', async () => {
  const { applyAgentEvents, finishProgress, stepLabel } = await import('../src-ui/chat/conversation');
  const progress = { steps: [], text: '' } as any;
  applyAgentEvents(progress, [{ kind: 'phase', phase: 'reading', attempt: 1 }, { kind: 'phase', phase: 'thinking', attempt: 1 }, { kind: 'reasoning', delta: 'Plan: ' }, { kind: 'reasoning', delta: 'a pump.' }], 10);
  assert.equal(stepLabel(progress.steps[1], false), 'Thinking');
  applyAgentEvents(progress, [{ kind: 'text', delta: 'Sure.\n<edit><rect/>' }], 20);
  assert.equal(stepLabel(progress.steps[1], false), 'Writing', 'prose until the engine reads an edit forming');
  const view = { prose: 'Sure.\n', edit: '<edit><rect/>', verbs: [{ name: 'rect', attrs: [], closed: true }] };
  applyAgentEvents(progress, [{ kind: 'stream', view }], 21);
  assert.equal(stepLabel(progress.steps[1], false), 'Writing the edit');
  assert.deepEqual(progress.view, view);
  assert.equal(progress.steps[1].reasoning, 'Plan: a pump.');
  applyAgentEvents(progress, [{ kind: 'phase', phase: 'applying', attempt: 1 }, { kind: 'phase', phase: 'thinking', attempt: 2 }], 30);
  assert.equal(progress.text, '');
  assert.equal(progress.view, undefined);
  assert.equal(stepLabel(progress.steps[3], false), 'Reconsidering the rejected edit');
  finishProgress(progress, 40);
  assert.deepEqual(progress.steps.map((s: any) => [s.startedAt, s.endedAt]), [[10, 10], [10, 30], [30, 30], [30, 40]]);
  assert.equal(stepLabel(progress.steps[1], true), 'Wrote the edit');
});

test('progress batches merge deltas and send a phase change at once', async () => {
  const { eventBatcher } = await import('../src-ui/model/progress');
  const sent: unknown[][] = [];
  const batch = eventBatcher(events => sent.push(events), 20);
  batch.push({ kind: 'text', delta: 'a' });
  batch.push({ kind: 'text', delta: 'b' });
  batch.push({ kind: 'reasoning', delta: 'r' });
  assert.equal(sent.length, 0);
  batch.push({ kind: 'phase', phase: 'applying', attempt: 1 });
  assert.deepEqual(sent, [[{ kind: 'text', delta: 'ab' }, { kind: 'reasoning', delta: 'r' }, { kind: 'phase', phase: 'applying', attempt: 1 }]]);
  batch.push({ kind: 'text', delta: 'c' });
  await new Promise(resolve => setTimeout(resolve, 40));
  assert.deepEqual(sent[1], [{ kind: 'text', delta: 'c' }]);
});

test('token counts: estimates while running, exact once each call reports, with a rate', async () => {
  const { applyAgentEvents, turnTokens, stepTokens, formatTokens } = await import('../src-ui/chat/conversation');
  const { mergeEvents } = await import('../src-ui/model/progress');
  assert.deepEqual(mergeEvents([{ kind: 'thinking-tokens', estimated: 50 }, { kind: 'thinking-tokens', estimated: 150 }]), [{ kind: 'thinking-tokens', estimated: 150 }]);
  const progress = { steps: [], text: '' } as any;
  applyAgentEvents(progress, [{ kind: 'phase', phase: 'thinking', attempt: 1 }], 0);
  applyAgentEvents(progress, [{ kind: 'thinking-tokens', estimated: 300 }], 1000);
  applyAgentEvents(progress, [{ kind: 'text', delta: 'x'.repeat(300) }], 2000);
  // 300 estimated thinking + 300 chars / 3 = 400, over 2 s since the first token.
  assert.deepEqual(turnTokens(progress, 3000, true), { tokens: 400, thinking: 300, exact: false, perSecond: 200 });
  applyAgentEvents(progress, [{ kind: 'usage', output: 420, thinking: 310 }, { kind: 'phase', phase: 'applying', attempt: 1 }], 4000);
  // 300 chars were 110 reply tokens: the next estimate uses about 2.9 characters a token.
  const next = applyAgentEvents({ steps: [], text: '' }, [{ kind: 'phase', phase: 'thinking', attempt: 1 }, { kind: 'text', delta: 'y'.repeat(290) }], 0);
  assert.equal(stepTokens(next.steps[0]).tokens, Math.ceil(290 / (0.5 * 3 + 0.5 * (300 / 110))));
  assert.deepEqual(stepTokens(progress.steps[0]), { tokens: 420, thinking: 310, exact: true });
  // Done: per second of model time (4 s).
  assert.deepEqual(turnTokens(progress, 5000, false), { tokens: 420, thinking: 310, exact: true, perSecond: 105 });
  // Codex shares nothing while it reasons: no count, no rate yet.
  const quiet = applyAgentEvents({ steps: [], text: '' }, [{ kind: 'phase', phase: 'thinking', attempt: 1 }], 0);
  assert.deepEqual(turnTokens(quiet, 5000, true), { tokens: 0, thinking: 0, exact: false, perSecond: null });
  assert.deepEqual([formatTokens(1234), formatTokens(12345)], ['1,234', '12.3k']);
});

test('a turn log carries the turn as the chat saw it, and where its calls are logged', async () => {
  const { turnLog } = await import('../src-ui/chat/conversation');
  const turn: any = {
    id: 'turn-9', instruction: 'make a pump', target: 'Document', status: 'failed', startedAt: Date.UTC(2026, 10, 6, 12), completedAt: Date.UTC(2026, 10, 6, 12) + 4200,
    error: 'The edit was rejected', progress: { text: '', steps: [{ phase: 'thinking', attempt: 1, startedAt: Date.UTC(2026, 10, 6, 12), endedAt: Date.UTC(2026, 10, 6, 12) + 4000, reasoning: 'hm', usage: { output: 50, thinking: 20 }, wrote: 'edit' }] },
    result: { ok: false, note: '', edit: '<edit/>', attempts: 2, transport: 'codex:local', outcome: { ok: false, failure: '<edit-failed/>' }, trace: [{ attempt: 1, kind: 'edit', ok: false }] },
  };
  const log = turnLog(turn);
  assert.equal(log.turn, 'turn-9');
  assert.match(log.agentLog, /^\.agents\/agent-logs\/2026-11-0\d\.jsonl/);
  assert.equal(log.seconds, 4.2);
  assert.deepEqual(log.steps, [{ step: 'Wrote the edit', attempt: 1, seconds: 4, tokens: { tokens: 50, thinking: 20, exact: true }, reasoning: 'hm' }]);
  assert.deepEqual([log.failure, log.trace.length, 'streamed' in log], ['<edit-failed/>', 1, false]);
});

/** A valid PNG header padded to `chars` base64 characters. */
const bigPng = (chars: number) => ({ name: 'reference.png', mediaType: 'image/png' as const, data: 'iVBORw0KGgoAAAAN' + 'A'.repeat(chars - 16) });

test('history keeps recent image bytes intact under a separate budget, and says what it left out', () => {
  const image = bigPng(2_400_000);
  const history = boundedHistory([
    { role: 'user', content: 'Older reference', images: [image] },
    { role: 'assistant', content: 'Older reply' },
    { role: 'user', content: 'New reference', images: [image] },
  ]);
  assert.equal(history[0].images, undefined);
  assert.match(history[0].content, /\[1 image attached here is not resent\]/);
  assert.deepEqual(history[2].images, [image]);
  assert.equal(history[2].content, 'New reference');
});

test('history keeps what fits of one message\'s images rather than dropping them all', () => {
  const image = bigPng(2_400_000);
  const [message] = boundedHistory([{ role: 'user', content: 'Two references', images: [image, image] }]);
  assert.equal(message.images?.length, 1);
  assert.match(message.content, /\[1 image attached here is not resent\]/);
});

test('saved previews and thumbnails never reach a model', () => {
  const preview = { name: 'old.png', mediaType: 'image/jpeg' as const, data: '/9j/4AAQSkZJRgABAQAAAQABAAD/', preview: true as const };
  const full = { name: 'new.png', mediaType: 'image/png' as const, data: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLttAAAAABJRU5ErkJggg==', thumb: '/9j/4AAQSkZJRgABAQAAAQABAAD/' };
  const [message] = boundedHistory([{ role: 'user', content: 'refs', images: [preview, full] }]);
  assert.deepEqual(message.images, [{ name: 'new.png', mediaType: 'image/png', data: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVQIHWP4z8DwHwAFgAI/ScLttAAAAABJRU5ErkJggg==' }]);
  assert.match(message.content, /1 image attached here is not resent/);
});

test('a turn stopped or failed after applying edits stays in history and says so', () => {
  const base = { target: 'Document', startedAt: 0 };
  const stopped: ChatTurn = { ...base, id: 's', instruction: 'Match the reference', status: 'stopped',
    result: { ok: false, note: '', edit: null, outcome: null, attempts: 2, transport: 't', error: 'stopped', trace: [{ attempt: 1, kind: 'edit', ok: true, summary: 'created rect #9' }] } };
  const nothing: ChatTurn = { ...base, id: 'n', instruction: 'never mind', status: 'stopped',
    result: { ok: false, note: '', edit: null, outcome: null, attempts: 1, transport: 't', error: 'stopped', trace: [] } };
  assert.equal(appliedEdits(stopped).length, 1);
  const history = chatHistory([stopped, nothing]);
  assert.deepEqual(history.map(m => m.role), ['user', 'assistant']);
  assert.match(history[1].content, /was stopped after 1 applied edit, which remain in the document: created rect #9/);
  const failure = '<edit-failed applied="none"><error kind="x">bad op</error></edit-failed>';
  assert.match(failureSummary({ failure, errors: ['bad op'] }, 1, true), /^Earlier edits in this turn remain applied; the next edit was rejected, so that edit was not applied: bad op$/);
});
