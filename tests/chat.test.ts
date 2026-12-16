import { test } from 'node:test';
import assert from 'node:assert/strict';
import { safeChatUrl, shouldSubmit, narrativeMode } from '../src-ui/chat/conversation';

test('links/images reject executable, local, data, relative and credentialed addresses', () => {
  for (const address of ['javascript:alert(1)', 'data:image/svg+xml,<svg/>', 'file:///etc/passwd', '/relative', 'https://user:password@example.com', 'javascript&#58;alert(1)']) assert.equal(safeChatUrl(address), null);
  assert.equal(safeChatUrl('https://example.com/a'), 'https://example.com/a');
  assert.equal(safeChatUrl('mailto:reader@example.com'), 'mailto:reader@example.com');
  assert.equal(safeChatUrl('http://example.com/image.png', true), null);
  assert.equal(safeChatUrl('https://example.com/image.png', true), 'https://example.com/image.png');
});

test('composer submits on Enter, IME safe, non-repeating, with newline modifiers preserved', () => {
  const key = { key: 'Enter', isComposing: false, repeat: false, shiftKey: false, altKey: false, metaKey: false, ctrlKey: false };
  assert.equal(shouldSubmit(key), true);
  assert.equal(shouldSubmit({ ...key, metaKey: true }), true);
  assert.equal(shouldSubmit({ ...key, ctrlKey: true }), true);
  for (const event of [{ isComposing: true }, { keyCode: 229 }, { repeat: true }, { shiftKey: true }, { altKey: true }, { key: 'a' }]) assert.equal(shouldSubmit({ ...key, ...event }), false);
});

test('layout modes validate stored values', () => {
  assert.equal(narrativeMode('exploration'), 'exploration');
  assert.equal(narrativeMode('hybrid'), 'hybrid');
  assert.equal(narrativeMode('corrupt-local-storage'), 'authoring');
});
