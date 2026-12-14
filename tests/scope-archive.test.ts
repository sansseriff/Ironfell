import { test, expect } from 'bun:test';
import { MemoryScopeStorage, newScopeId } from '../src-ui/runtime/scope_storage';
import { ScopeLibrary } from '../src-ui/runtime/scopes';
import { packScopeFile, unpackScopeFile } from '../src-ui/runtime/scope_archive';

test('a portable copy transfers only evaluated images and preserves exact document bytes', async () => {
  const text = '{"schema":26,"version":2,"counter":18446744073709551615}';
  const source = new MemoryScopeStorage(), dest = new MemoryScopeStorage();
  const id = newScopeId();
  const hash = await source.putAsset(id, new Uint8Array([1, 2]));
  const deleted = await source.putAsset(id, new Uint8Array([3]));
  const read = (key: string) => source.getAsset(id, key);
  expect(await packScopeFile(text, [], read)).toBe(text);
  const file = await packScopeFile(text, [hash], read);
  const library = new ScopeLibrary(dest, null);
  const copy = await library.importText(file, 'copy');
  expect((await dest.read(copy))?.snapshot).toBe(text);
  expect(await dest.getAsset(copy, hash)).toEqual(await read(hash));
  expect(await dest.getAsset(copy, deleted)).toBeNull();
  await expect(unpackScopeFile(file.replace(hash, deleted))).rejects.toThrow('hash mismatch');
  await expect(packScopeFile(text, [hash], async () => null)).rejects.toThrow('Missing image');
});

test('library deletion preserves unconfirmed room edits', async () => {
  const storage = new MemoryScopeStorage(), id = newScopeId();
  const library = new ScopeLibrary(storage, null);
  const record = { scope: id, replica: '1'.repeat(32), schema: 26, after: 0, outbox: '[{"seq":1}]' };
  await storage.writeRoom(record);
  await expect(library.remove(id)).rejects.toThrow('unconfirmed');
  expect(await storage.readRoom(id)).toEqual(record);
});
