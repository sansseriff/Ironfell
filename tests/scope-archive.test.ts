import { test, expect } from 'bun:test';
import { MemoryScopeStorage, newScopeId } from '../src-ui/runtime/scope_storage';
import { Scopes, ScopeLibrary, type ScopeCommand, type ScopeReply, type ScopeReplyMap } from '../src-ui/runtime/scopes';
import { packScopeFile, unpackScopeFile } from '../src-ui/runtime/scope_archive';

test('a portable copy transfers only declared images and preserves exact document bytes', async () => {
  const text = '{"schema":27,"version":2,"counter":18446744073709551615}';
  const source = new MemoryScopeStorage(), dest = new MemoryScopeStorage();
  const id = newScopeId();
  const hash = await source.putAsset(id, new Uint8Array([1, 2]));
  const deleted = await source.putAsset(id, new Uint8Array([3]));
  const read = (key: string) => source.getAsset(id, key);
  expect(await packScopeFile(text, [], read)).toBe(text);
  const file = await packScopeFile(text, [hash], read);
  let scope: string | null = null;
  const editor = new Scopes({
    async command<C extends ScopeCommand>(cmd: C): Promise<ScopeReply<C>> {
      const reply = ((): ScopeReplyMap[ScopeCommand['op']] => {
        switch (cmd.op) {
          case 'scope_open':
            scope = cmd.id;
            return { version: 2, replayed: 0, skipped: 0, failed: null };
          case 'scope_info':
            return { schema: 27, scope, version: 2, frozen: false, busy: false };
          case 'scope_log':
            return { pending: false, scope, version: 2, gap: false, ndjson: '', count: 0 };
          case 'image_assets':
            return [hash];
          default:
            throw new Error(`unexpected command ${cmd.op}`);
        }
      })();
      return reply as ScopeReply<C>;
    },
    async save() { return text; },
  }, dest, null);
  await expect(editor.importFile(text, 'missing')).rejects.toThrow('Missing image');
  const extra = await packScopeFile(text, [hash, deleted], read);
  await expect(editor.importFile(extra, 'extra')).rejects.toThrow('Unexpected image');
  expect(await dest.list()).toHaveLength(0);
  await editor.importFile(file, 'copy');
  const copy = editor.state().current!.id;
  expect((await dest.read(copy))?.snapshot).toBe(text);
  expect(await dest.getAsset(copy, hash)).toEqual(await read(hash));
  expect(await dest.getAsset(copy, deleted)).toBeNull();
  if (typeof file === 'string') throw new Error('Expected binary archive');
  expect(await file.slice(0, 8).text()).toBe('IRON0001');
  expect(await file.slice(12, 12 + text.length).text()).toBe(text);
  expect([...new Uint8Array(await file.slice(-2).arrayBuffer())]).toEqual([1, 2]);
  await expect(unpackScopeFile(new Blob([file.slice(0,-1), 'x']))).rejects.toThrow('hash mismatch');
  await expect(unpackScopeFile(file.slice(0,-1))).rejects.toThrow('Truncated');
  await expect(unpackScopeFile(new Blob([file, 'x']))).rejects.toThrow('Unexpected data');
  await expect(packScopeFile(text, [hash], async () => null)).rejects.toThrow('Missing image');
});

test('library deletion preserves unconfirmed room edits', async () => {
  const storage = new MemoryScopeStorage(), id = newScopeId();
  const library = new ScopeLibrary(storage, null);
  const record = { scope: id, replica: '1'.repeat(32), schema: 27, after: 0, outbox: '[{"seq":1}]' };
  await storage.writeRoom(record);
  await expect(library.remove(id)).rejects.toThrow('unconfirmed');
  expect(await storage.readRoom(id)).toEqual(record);
});
