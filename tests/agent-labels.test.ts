import { expect, test } from 'bun:test';
import { ago, duration, toolInput, toolLabel } from '../src-ui/agent/labels';

test('tool calls read as short sentences', () => {
  expect(toolLabel('Read', { file_path: '/a/b/beam.md' }, false)).toEqual({ verb: 'Read', subject: 'beam.md', code: true });
  expect(toolLabel('Edit', { file_path: '/a/b/beam.ts' }, true).verb).toBe('Editing');
  expect(toolLabel('Bash', { command: 'ls -la\npwd' }, false)).toEqual({ verb: 'Ran', subject: 'ls -la', code: true });
  expect(toolLabel('Bash', { command: 'ls', description: 'List files' }, false).verb).toBe('List files');
  expect(toolLabel('mcp__iron__iron_capture', { composition: 'Beam' }, false)).toMatchObject({ verb: 'Looked at', subject: 'Beam' });
  expect(toolLabel('mcp__github__list_issues', {}, false).verb).toBe('github · list issues');
});

test('a call shows its command or script, else its arguments', () => {
  expect(toolInput({ command: 'npm test', description: 'Test' })).toBe('npm test');
  expect(toolInput({ file_path: 'a' })).toBe('{\n  "file_path": "a"\n}');
  expect(toolInput(undefined)).toBe('');
});

test('durations and ages are short', () => {
  expect([800, 65_000, 120_000, 3_600_000, 7_380_000].map(duration)).toEqual(['1s', '1m 5s', '2m', '1h', '2h 3m']);
  expect([0, 5 * 60_000, 3 * 3_600_000, 50 * 3_600_000].map(ms => ago(1e12 - ms, 1e12))).toEqual(['now', '5m', '3h', '2d']);
});
