// Sign-in and setup against stand-in CLIs that behave as the real ones do.
import { afterAll, describe, expect, test } from 'bun:test';
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { AuthFlowState } from '../src-ui/agent/protocol';
import { AuthManager } from '../src-agent/setup/auth';
import { probeProvider } from '../src-agent/setup/probe';
import { SetupStore } from '../src-agent/setup/store';

const dir = await mkdtemp(join(tmpdir(), 'iron-signin-'));
afterAll(() => rm(dir, { recursive: true, force: true }));
async function cli(name: string, script: string): Promise<string> {
  const path = join(dir, name);
  await writeFile(path, `#!/bin/sh\n${script}\n`);
  await chmod(path, 0o755);
  return path;
}
const env = { PATH: '/usr/bin:/bin', HOME: dir };
const RECORDED = 'https://claude.ai/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A9';
const PRINTED = 'https://claude.ai/oauth/authorize?code=true';
const GOOGLE = 'https://accounts.google.com/o/oauth2/auth?state=x';

function manager(login: 'signed-in' | 'signed-out' | 'unknown' = 'signed-in') {
  const seen: AuthFlowState[] = [];
  const auth = new AuthManager(state => { if (state) seen.push(state); }, async () => login);
  const until = async (status: AuthFlowState['status']) => {
    for (let i = 0; i < 250 && auth.current?.status !== status; i++) await Bun.sleep(20);
    expect(auth.current?.status).toBe(status);
    return auth.current!;
  };
  return { auth, seen, until };
}

describe('Claude Code sign-in', () => {
  test('uses the link that needs no code, even when the other is printed first', async () => {
    const claude = await cli('claude-both', `echo "${PRINTED}"; sleep 0.3; "$BROWSER" "${RECORDED}"; sleep 0.3`);
    const { auth, seen, until } = manager();
    await auth.start('claude', 'claudeai', claude, env);
    expect(await until('waiting')).toMatchObject({ url: RECORDED, acceptsCode: false });
    await until('completed');
    expect(seen.filter(s => s.status === 'waiting')).toHaveLength(1);
  });
  test('falls back to the printed link and passes the pasted code on', async () => {
    const claude = await cli('claude-code', `echo "${PRINTED}"; read code; test "$code" = abc123`);
    const { auth, until } = manager();
    await auth.start('claude', 'claudeai', claude, env);
    expect(await until('waiting')).toMatchObject({ url: PRINTED, acceptsCode: true });
    await expect(auth.submit('claude', 'two words')).rejects.toThrow('does not look like');
    await auth.submit('claude', ' abc123 ');
    await until('completed');
  });
  test('a CLI that ends well without an account has failed', async () => {
    const claude = await cli('claude-none', `"$BROWSER" "${RECORDED}"; sleep 0.3`);
    const { auth, until } = manager('signed-out');
    await auth.start('claude', 'claudeai', claude, env);
    expect((await until('failed')).error).toContain('did not finish');
  });
  test('cancelling before the CLI starts means it never starts', async () => {
    const mark = join(dir, 'started');
    const claude = await cli('claude-mark', `touch "${mark}"; sleep 1`);
    const { auth } = manager();
    const starting = auth.start('claude', 'claudeai', claude, env);
    void auth.cancel('claude');
    await starting;
    await Bun.sleep(150);
    expect(auth.current?.status).toBe('cancelled');
    expect(await Bun.file(mark).exists()).toBe(false);
  });
  test('signing out reports a CLI that could not', async () => {
    const { auth } = manager('signed-in');
    await expect(auth.logout('claude', await cli('claude-stuck', 'exit 1'), env)).rejects.toThrow('Could not sign out');
  });
});

describe('Antigravity', () => {
  const agy = `case "$*" in
  --version) echo 1.6.1;;
  "login --status") if [ -f "$HOME/in" ]; then echo "Signed in as sam@example.com (Google OAuth)."; else echo "Error: not signed in" >&2; exit 1; fi;;
  "login --no-browser") printf 'Open this URL in a browser to sign in with Google:\\n\\n  ${GOOGLE}\\n\\nPaste the authorization code: '; read code; [ "$code" = 4/abc ] && touch "$HOME/in";;
  logout) rm -f "$HOME/in";;
  *) exit 2;;
esac`;
  test('signs in with Google and a code, reads the account, and signs out', async () => {
    const path = await cli('agy', agy);
    const status = async () => (await probeProvider({ id: 'antigravity', driver: 'antigravity', config: { binaryPath: path } }, env)).auth;
    expect((await status())?.status).toBe('signed-out');
    const auth = new AuthManager(() => {}, async () => (await status())!.status);
    await auth.start('antigravity', 'google', path, env);
    for (let i = 0; i < 100 && auth.current?.status !== 'waiting'; i++) await Bun.sleep(20);
    expect(auth.current).toMatchObject({ status: 'waiting', url: GOOGLE, acceptsCode: true });
    await auth.submit('antigravity', '4/abc');
    for (let i = 0; i < 100 && auth.current?.status !== 'completed'; i++) await Bun.sleep(20);
    expect(auth.current?.status).toBe('completed');
    expect(await status()).toMatchObject({ status: 'signed-in', detail: 'sam@example.com' });
    await auth.logout('antigravity', path, env);
    expect((await status())?.status).toBe('signed-out');
  });
  test('an older CLI without --status is unknown, not signed out', async () => {
    const path = await cli('agy-old', 'case "$*" in --version) echo 1.5.2;; *) exit 2;; esac');
    expect((await probeProvider({ id: 'antigravity', driver: 'antigravity', config: { binaryPath: path } }, env)).auth?.status).toBe('unknown');
  });
});

describe('a chosen program', () => {
  test('that does not run is named, and clearing it is saved', async () => {
    const data = join(dir, 'data');
    await mkdir(data, { recursive: true });
    const store = new SetupStore(data);
    await store.load();
    await store.saveProvider('claude', { binaryPath: '/nowhere/claude' });
    const status = await probeProvider(store.instance('claude')!, env);
    expect(status).toMatchObject({ installed: false, error: 'Nothing runs at /nowhere/claude.' });
    await store.saveProvider('claude', { binaryPath: '' });
    expect(store.providerConfig('claude').binaryPath).toBeUndefined();
  });
  test('writes made together all land, in a whole file', async () => {
    const data = join(dir, 'data2');
    const store = new SetupStore(data);
    await Promise.all([store.setWelcomeDone(true), store.saveProvider('codex', { label: 'A' }), store.saveProvider('claude', { label: 'B' })]);
    expect(JSON.parse(await readFile(join(data, 'setup.json'), 'utf8'))).toEqual({ welcomeDone: true, providers: { codex: { label: 'A' }, claude: { label: 'B' } } });
  });
});
