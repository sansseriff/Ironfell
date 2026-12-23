// The first-run page driven for real: the actual agent host, with stand-in
// CLIs in a temporary home (nothing installed, no account touched, no model
// use), and a browser clicking through install, both kinds of sign-in, a
// failed install and Settings.
//   URL=http://localhost:5186/Ironfell/ bun agent-setup-smoke.ts     (~10 s; needs port 4319 free)
import { chromium } from 'playwright-core';
import { chmod, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startHost } from '../../../src-agent/host';

const url = process.env.URL ?? 'http://localhost:5186/Ironfell/';
const home = await mkdtemp(join(tmpdir(), 'iron-setup-smoke-'));
const bin = join(home, '.local', 'bin');
await mkdir(bin, { recursive: true });
const CLAUDE = `#!/bin/sh
case "$*" in
  --version) echo "2.1.400 (Claude Code)";;
  "auth status --json") if [ -f "${home}/claude-in" ]; then echo '{"loggedIn":true,"email":"sam@example.com","subscriptionType":"max"}'; else echo '{"loggedIn":false}'; exit 1; fi;;
  "auth login --claudeai") "$BROWSER" "https://claude.ai/oauth/authorize?x=1"; while [ ! -f "${home}/approved" ]; do sleep 0.1; done; touch "${home}/claude-in";;
esac
`;
const AGY = `#!/bin/sh
case "$*" in
  --version) echo 1.6.1;;
  "login --status") if [ -f "${home}/agy-old" ]; then exit 2; elif [ -f "${home}/agy-in" ]; then echo "Signed in as sam@example.com (Google OAuth)."; else exit 1; fi;;
  "login --no-browser") printf 'Open:\\n\\n  https://accounts.google.com/o/oauth2/auth?state=x\\n\\nPaste: '; read code; [ "$code" = 4/good ] && touch "${home}/agy-in";;
  logout) rm -f "${home}/agy-in";;
esac
`;
const b64 = (text: string) => Buffer.from(text).toString('base64');
const place = (name: string, text: string) => `sleep 0.4; printf %s '${b64(text)}' | base64 -d > '${bin}/${name}' && chmod +x '${bin}/${name}'`;
await writeFile(join(bin, 'agy'), AGY);
await chmod(join(bin, 'agy'), 0o755);
// Named outright, so this can never find, sign out of or replace a real CLI on this computer.
const env = { PATH: `${bin}:/usr/bin:/bin`, HOME: home, IRON_CLAUDE_BIN: join(bin, 'claude'), IRON_CODEX_BIN: join(bin, 'codex'), IRON_AGY_BIN: join(bin, 'agy') };
const host = await startHost({
  token: 't'.repeat(48), origins: [new URL(url).origin], dataDir: join(home, 'data'),
  claude: { executable: null, env }, codex: { executable: null, env }, antigravity: { executable: join(bin, 'agy'), env },
  baseEnv: env, autoProbe: true, port: 4319, allowPairing: true,
  installCommands: { claude: place('claude', CLAUDE), codex: 'curl -fsSL http://127.0.0.1:9/install.sh | sh' },
});

const browser = await chromium.launch({ executablePath: process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', headless: true, args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
let ok = false;
try {
  const context = await browser.newContext({ viewport: { width: 1200, height: 860 }, permissions: ['clipboard-read', 'clipboard-write'] });
  context.setDefaultTimeout(8000);
  // The vendors' pages open in tabs that go nowhere.
  await context.route(/claude\.ai|accounts\.google\.com/, r => r.fulfill({ body: 'sign in' }));
  const page = await context.newPage();
  const errors: string[] = [];
  page.on('pageerror', e => errors.push(String(e)));
  // A slow host: the page under setup never shows first, on a computer not set up before.
  const slow = await (await browser.newContext()).newPage();
  await slow.routeWebSocket(/:4319/, ws => { const server = ws.connectToServer(); server.onMessage(m => { setTimeout(() => ws.send(m), 800); }); });
  await slow.goto(`${url}?agents`);
  await slow.locator('.scopes-page').waitFor();
  const top = () => slow.evaluate(() => document.elementFromPoint(innerWidth / 2, 200)?.closest('.welcome, .welcome-wait, .scopes-page')?.className.split(' ')[0]);
  const seen = new Set<string | undefined>();
  while (!seen.has('welcome')) { seen.add(await top()); await slow.waitForTimeout(20); }
  if (!seen.has('welcome-wait') || seen.has('scopes-page')) throw new Error(`first launch showed ${[...seen].join(', ')}`);
  await slow.context().close();

  // A host that never answers: Iron opens without setup, and stays open.
  const silent = await (await browser.newContext()).newPage();
  await silent.routeWebSocket(/:4319/, () => { /* says nothing */ });
  await silent.goto(`${url}?agents`);
  await silent.locator('.welcome-wait').waitFor();
  await silent.locator('.welcome-wait').waitFor({ state: 'detached' });
  await silent.getByText('No scopes yet').click({ trial: true });
  await silent.context().close();

  await page.goto(`${url}?agents`);
  const row = (id: string) => page.locator(`.agent[data-provider=${id}]`);
  const button = (id: string, name: string | RegExp) => row(id).getByRole('button', { name });

  // Install, and the sign-in that follows by itself; the vendor's page returns on its own.
  await button('claude', 'Install').click();
  const opened = context.waitForEvent('page');
  await button('claude', 'Open claude.ai').click();
  await (await opened).close();
  await row('claude').getByText('Waiting for you to finish at claude.ai').waitFor();
  await writeFile(join(home, 'approved'), '');
  await row('claude').getByText('Ready').waitFor();
  await row('claude').getByText('sam@example.com · Max').waitFor();
  await page.getByText('Claude Code is ready.').waitFor();

  // A code to paste: a wrong one fails and can be tried again.
  await button('antigravity', 'Sign in').click();
  await button('antigravity', 'Open accounts.google.com').click();
  const code = row('antigravity').getByLabel('One-time sign-in code');
  await code.fill('4/bad');
  await button('antigravity', 'Finish').click();
  await row('antigravity').getByRole('alert').waitFor();
  await button('antigravity', 'Try again').click();
  await button('antigravity', 'Open accounts.google.com').click();
  await code.fill('4/good');
  await button('antigravity', 'Finish').click();
  await row('antigravity').getByText('Ready').waitFor();

  // An installer that fails says so, and can be stopped.
  await button('codex', 'Install').click();
  await row('codex').getByText('Could not download the installer').waitFor();
  await button('codex', 'Show details').click();
  await row('codex').getByText('curl: (').first().waitFor();
  await button('codex', 'Cancel').click();
  await button('codex', 'Install').waitFor();

  await page.getByRole('button', { name: 'Start creating' }).click();
  await page.locator('.welcome').waitFor({ state: 'detached' });
  await page.reload();
  await page.waitForTimeout(600);
  if (await page.locator('.welcome').count()) throw new Error('the first-run page came back');

  // Settings: choose a program that does not run, put it back, sign out.
  await page.goto(`${url}?demo=gallery&agents&layout=default`);
  await page.waitForFunction(() => !!(globalThis as any).__documentOpened && !document.querySelector('.loading'), null, { timeout: 30_000 });
  await page.getByRole('button', { name: 'Settings', exact: true }).click();
  await page.getByRole('tab', { name: 'Agents' }).click();
  const more = async (label: string, item: string) => { await page.getByRole('button', { name: `More for ${label}` }).click(); await page.getByRole('menuitem', { name: item }).click(); };
  await more('Claude Code', 'Options');
  await page.getByLabel('Program').fill('/nowhere/claude');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await row('claude').getByText('Nothing runs at /nowhere/claude.').waitFor();
  await button('claude', 'Use default').click();
  await row('claude').getByText('Ready').waitFor();
  await more('Antigravity', 'Sign out');
  await button('antigravity', 'Sign in').waitFor();

  // A login that cannot be read: its sign-in stays open, and a browser that
  // will not open leaves the link to copy instead of a false tick.
  await writeFile(join(home, 'agy-old'), '');
  await page.getByRole('button', { name: 'Check agents again' }).click();
  await row('antigravity').getByText('Could not check its sign-in').waitFor();
  await button('antigravity', 'Sign in').click();
  await page.evaluate(() => { (window as any).realOpen = window.open; window.open = () => { throw new Error('blocked'); }; });
  await button('antigravity', 'Open accounts.google.com').click();
  await row('antigravity').getByText('Could not open your browser').waitFor();
  if (await row('antigravity').getByRole('button', { name: 'Open again' }).count()) throw new Error('a page that did not open is ticked');
  await button('antigravity', 'Copy link').click();
  await row('antigravity').getByLabel('One-time sign-in code').fill('4/good');
  await button('antigravity', 'Finish').click();
  await row('antigravity').getByText('Could not check its sign-in').waitFor();
  const saved = JSON.parse(await readFile(join(home, 'data', 'setup.json'), 'utf8'));
  if (!saved.welcomeDone || saved.providers.claude.binaryPath) throw new Error(`bad setup.json ${JSON.stringify(saved)}`);
  if (errors.length) throw new Error(errors.join('\n'));
  ok = true;
  console.log('PASS agent setup: slow and silent hosts at first launch, install then sign-in, pasted code with a retry, failed install, first run once, bad program put back, sign out, unreadable login, browser that will not open; no page errors');
} catch (error) {
  console.error(error);
  const page = browser.contexts()[0]?.pages().at(-1);
  await page?.screenshot({ path: '/tmp/agent-setup-smoke.png' }).catch(() => {});
} finally {
  await browser.close();
  await host.stop();
  await rm(home, { recursive: true, force: true });
}
process.exit(ok ? 0 : 1);
