// Screenshots of the agent chat, the first-run setup and Settings -> Agents in
// every state, light and dark, against a fake agent host (no CLI, no model use):
// the page's `/pair` request and WebSocket are answered here.
//   URL=http://localhost:5186/Ironfell/ OUT=/tmp/agent-ui bun agent-ui-shots.ts [name…]
// `SCHEMES=light,dark`, `DPR=1|2`, `JOBS=4` pages at once. Names filter by substring.
import { chromium, type Page } from 'playwright-core';
import { mkdir } from 'node:fs/promises';

const base = process.env.URL ?? 'http://localhost:5186/Ironfell/';
const out = process.env.OUT ?? '/tmp/agent-ui';
const only = process.argv.slice(2);
const schemes = (process.env.SCHEMES ?? 'light,dark').split(',') as ('light' | 'dark')[];
await mkdir(out, { recursive: true });

const HOME = '/Users/sam';
const now = Date.now();
const methods = {
  claude: [
    { id: 'claudeai', name: 'Claude subscription', description: 'Pro, Max, Team or Enterprise', kind: 'browser' },
    { id: 'console', name: 'Anthropic Console', description: 'API usage billing', kind: 'browser' },
  ],
  codex: [
    { id: 'chatgpt', name: 'ChatGPT account', description: 'Plus, Pro, Business or Enterprise', kind: 'browser' },
    { id: 'chatgptDeviceCode', name: 'Device code', description: 'Sign in from another device', kind: 'deviceCode' },
    { id: 'apiKey', name: 'OpenAI API key', description: 'API usage billing', kind: 'apiKey' },
  ],
  antigravity: [{ id: 'google', name: 'Google account', kind: 'browser' }],
};
type State = 'ready' | 'out' | 'missing';
function provider(id: 'claude' | 'codex' | 'antigravity', state: State) {
  const info = {
    claude: { label: 'Claude Code', version: '2.3.14', bin: 'claude', detail: 'sam@example.com · Max', cmd: 'curl -fsSL https://claude.ai/install.sh | bash', models: [{ slug: 'claude-opus-5-6', name: 'Claude Opus 5.6' }, { slug: 'claude-sonnet-5-6', name: 'Claude Sonnet 5.6' }] },
    codex: { label: 'Codex', version: '0.151.0', bin: 'codex', detail: 'sam@example.com · Plus', cmd: 'curl -fsSL https://chatgpt.com/codex/install.sh | sh', models: [{ slug: 'gpt-6.3-astra', name: 'GPT-6.3 Astra' }] },
    antigravity: { label: 'Antigravity', version: '1.12.0', bin: 'agy', detail: 'sam@example.com', cmd: 'curl -fsSL https://antigravity.google/cli/install.sh | bash', models: [{ slug: 'gemini-4-neon', name: 'Gemini Neon' }] },
  }[id];
  const installed = state !== 'missing';
  return {
    id, driver: id, builtin: true, label: info.label, installed, runtimeSupported: true, installCommand: info.cmd,
    ...(installed ? { version: info.version, path: `${HOME}/.local/bin/${info.bin}`, models: info.models } : { error: `${info.label} is not installed.` }),
    auth: { status: state === 'ready' ? 'signed-in' : 'signed-out', detail: state === 'ready' ? info.detail : installed ? 'Not signed in' : 'CLI not installed', methods: methods[id] },
  };
}
const ready = [provider('claude', 'ready'), provider('codex', 'ready'), provider('antigravity', 'missing')];
const fresh = [provider('claude', 'out'), provider('codex', 'missing'), provider('antigravity', 'missing')];
const mixed = [provider('claude', 'ready'), provider('codex', 'out'), provider('antigravity', 'missing')];

const thread = (id: string, title: string, extra = {}) => ({ id, provider: 'claude', cwd: `${HOME}/projects/optics`, mode: 'full-access', title, createdAt: now, updatedAt: now, status: 'idle', ...extra });
const done = { id: 't1', status: 'completed', startedAt: now - 80_000, endedAt: now - 20_000 };
const story = [
  { kind: 'user', id: 'u1', turnId: 't1', text: 'Add a beam expander after the laser and show how the spot size changes with the lens spacing.' },
  { kind: 'reasoning', id: 'r1', turnId: 't1', text: 'The laser output is at x = 80. A Keplerian pair needs f1 + f2 spacing.' },
  { kind: 'tool', id: 'a1', turnId: 't1', name: 'mcp__iron__iron_run', input: { script: 'const idx = await iron.index()' }, status: 'completed', output: '{"compositions": 6}' },
  { kind: 'tool', id: 'a2', turnId: 't1', name: 'Read', input: { file_path: `${HOME}/projects/optics/notes/beam.md` }, status: 'completed', output: '# Beam' },
  { kind: 'tool', id: 'a3', turnId: 't1', name: 'Bash', input: { command: 'python3 trace.py --expander 3x', description: 'Trace the expander at 3x' }, status: 'failed', output: 'ModuleNotFoundError: numpy' },
  { kind: 'tool', id: 'a4', turnId: 't1', name: 'mcp__iron__iron_capture', input: { composition: 'Beam expander' }, status: 'completed', output: 'PNG 1600x1000' },
  { kind: 'assistant', id: 's1', turnId: 't1', text: 'I added a **3× Keplerian expander** after the laser. The spacing slider drives both lenses, so dragging either lens updates the plot in the same frame.\n\n- `L1` has a 50 mm focal length\n- `L2` has a 150 mm focal length\n- Collimated output at **200 mm** spacing\n\n```ts\nconst spacing = f1 + f2; // 200 mm\n```\n\n| Spacing | Spot at 1 m |\n|---|---|\n| 190 mm | 4.1 mm |\n| 200 mm | 3.0 mm |' },
];
const chat = (items: any[], turns: any[] = [done], extra = {}) => ({ thread: thread('c1', 'Beam expander', extra), turns, items });
const run = { id: 't2', status: 'running', startedAt: now - 12_000 };
const ask = { kind: 'user', id: 'u2', turnId: 't2', text: 'Now make it a reusable component.' };

type Case = { name: string; path: string; providers?: any[]; threads?: any[]; setup?: any; size?: [number, number]; act?: (page: Page) => Promise<void>; full?: boolean };
const setup = (extra = {}) => ({ welcomeDone: false, authFlow: null, installJob: null, ...extra });
const APP = '?demo=gallery&agents&layout=default';
const WELCOME = '?agents&welcome';
const composer = (page: Page) => page.getByRole('textbox', { name: 'Message the agent' }).first();
const clickIf = async (page: Page, name: RegExp) => { const b = page.getByRole('button', { name }).first(); if (await b.count()) await b.click(); };
const CASES: Case[] = [
  { name: 'welcome-fresh', path: WELCOME, providers: fresh },
  { name: 'welcome-ready', path: WELCOME, providers: ready },
  { name: 'welcome-signin', path: WELCOME, providers: fresh, setup: setup({ authFlow: { provider: 'claude', methodId: 'claudeai', status: 'waiting', url: 'https://claude.ai/oauth', acceptsCode: true, message: 'Sign in at claude.ai, then paste the code.' } }), act: p => clickIf(p, /^Open claude/) },
  { name: 'welcome-device', path: WELCOME, providers: [provider('claude', 'ready'), provider('codex', 'out'), provider('antigravity', 'missing')], setup: setup({ authFlow: { provider: 'codex', methodId: 'chatgptDeviceCode', status: 'waiting', url: 'https://auth.openai.com/codex/device', userCode: 'WXYZ-1234' } }) },
  { name: 'welcome-install', path: WELCOME, providers: fresh, setup: setup({ installJob: { provider: 'codex', command: 'x', status: 'running', output: 'Downloading Codex 0.151.0…\nVerifying checksum…' } }) },
  { name: 'welcome-failed', path: WELCOME, providers: fresh, setup: setup({ installJob: { provider: 'codex', command: 'x', status: 'failed', output: 'curl: (6) Could not resolve host', error: 'Could not download the installer. Check your internet connection and try again.' } }) },
  { name: 'welcome-checking', path: WELCOME, providers: [{ ...provider('claude', 'ready'), checking: true }, { ...provider('codex', 'ready'), checking: true }, provider('antigravity', 'missing')] },
  { name: 'welcome-narrow', path: WELCOME, providers: fresh, size: [560, 760] },
  { name: 'chat-empty', path: APP, providers: ready },
  { name: 'chat-setup', path: APP, providers: fresh.map(p => ({ ...p, installed: false, error: `${p.label} is not installed.` })) },
  { name: 'chat-done', path: APP, providers: ready, threads: [chat(story), { thread: thread('c2', 'Label the detector', { updatedAt: now - 9e6 }), turns: [], items: [] }] },
  { name: 'chat-typing', path: APP, providers: ready, threads: [chat(story)], act: p => composer(p).fill('Give the expander two inputs, magnification and wavelength.\nKeep the spacing slider.\nThen place it on the bench twice.') },
  { name: 'chat-running', path: APP, providers: ready, threads: [chat([...story, ask, { kind: 'tool', id: 'b1', turnId: 't2', name: 'Bash', input: { description: 'Check the component contract' }, status: 'running' }], [done, run], { status: 'running' })] },
  { name: 'chat-approval', path: APP, providers: ready, threads: [chat([ask, { kind: 'request', id: 'q1', turnId: 't2', status: 'pending', body: { type: 'approval', tool: 'Bash', input: { command: 'python3 -m pip install numpy', cwd: `${HOME}/projects/optics` }, reason: 'Installs a package on this computer.', canRemember: true } }], [run], { status: 'running', mode: 'supervised' })] },
  { name: 'chat-question', path: APP, providers: ready, threads: [chat([ask, { kind: 'request', id: 'q1', turnId: 't2', status: 'pending', body: { type: 'question', questions: [{ header: 'Lens', question: 'Which lens layout should the component use?', options: [{ label: 'Keplerian', description: 'Two positive lenses with an internal focus' }, { label: 'Galilean', description: 'Shorter, with no internal focus' }] }] } }], [run], { status: 'running' })] },
  { name: 'chat-error', path: APP, providers: ready, threads: [chat([ask], [{ id: 't2', status: 'failed', startedAt: now, endedAt: now, reason: 'usage_limit', error: 'Your limit resets at 3 pm.' }])] },
  { name: 'chat-provider-menu', path: APP, providers: ready, threads: [chat(story)], act: p => p.getByRole('button', { name: /^Agent and model/ }).click() },
  { name: 'chat-mode-menu', path: APP, providers: ready, threads: [chat(story)], act: p => p.getByRole('button', { name: /^Permission mode/ }).last().click() },
  { name: 'chat-native-size', path: APP, providers: ready, size: [1280, 850], threads: [chat(story)] },
  { name: 'chat-prose', path: APP, providers: ready, threads: [chat([{ ...ask, turnId: 't1', text: 'Why does the spot shrink?' }, { kind: 'assistant', id: 's3', turnId: 't1', text: 'A collimated beam spreads less when it starts wider, so expanding it first makes a smaller spot far away.\n\nAt **1 m** the two effects trade places. A 1 mm beam has already doubled by diffraction, while a 3 mm beam has barely changed.\n\n### What to try\n\nMove `L2` by a few millimetres. The output stops being collimated and the plot shows a focus instead.\n\n1. Set the spacing to 200 mm\n2. Lower it slowly to 190 mm\n3. Watch the spot grow' }])] },
  { name: 'chat-wide', path: APP, providers: ready, size: [2200, 1200], threads: [chat(story)] },
  { name: 'settings-agents', path: APP, providers: mixed, act: async p => { await p.getByRole('button', { name: 'Chat options' }).first().click(); await p.getByRole('menuitem', { name: 'Agent settings' }).click(); await p.waitForTimeout(300); } },
  { name: 'settings-options', path: APP, providers: mixed, act: async p => { await p.getByRole('button', { name: 'Chat options' }).first().click(); await p.getByRole('menuitem', { name: 'Agent settings' }).click(); await p.getByRole('button', { name: 'More for Claude Code' }).click(); await p.getByRole('menuitem', { name: 'Options' }).click(); } },
  { name: 'chat-steps', path: APP, providers: ready, threads: [chat(story)], act: async p => { await p.getByRole('button', { name: /Worked for/ }).click(); await p.getByRole('button', { name: /Trace the expander/ }).click(); } },
  { name: 'chat-scrolled', path: APP, providers: ready, size: [1440, 640], threads: [chat([...story, ask, { kind: 'assistant', id: 's2', turnId: 't2', text: 'It is a component now, with **magnification** and **wavelength** as inputs.\n\nBoth copies on the bench keep their own spacing.' }], [done, { ...done, id: 't2' }])], act: async p => { await p.locator('.transcript').first().evaluate(el => { el.scrollTop = 40; }); await p.mouse.move(700, 300); } },
  { name: 'settings-appearance', path: APP, providers: mixed, act: async p => { await p.getByRole('button', { name: 'Chat options' }).first().click(); await p.getByRole('menuitem', { name: 'Agent settings' }).click(); await p.getByRole('tab', { name: 'Appearance' }).click(); } },
  { name: 'scopes-list', path: '', setup: { welcomeDone: true, authFlow: null, installJob: null }, act: async p => {
    for (const [kind, name] of [['demo', 'Beam expander'], ['empty', 'Cryostat wiring'], ['empty', 'Pendulum lesson']]) {
      await p.goto(`${base}?new=${kind}`);
      await p.waitForFunction(() => /scope=/.test(location.search) && !document.querySelector('.loading') && !!(globalThis as any).__documentOpened, null, { timeout: 30_000 });
      await p.evaluate(async n => { await (window as any).__iron.scopes.rename(n); await (window as any).__iron.flush(); }, name);
    }
    await p.goto(base); await p.getByText('Pendulum lesson').waitFor(); await p.waitForTimeout(300);
  } },
  { name: 'scopes', path: '', providers: ready, setup: { welcomeDone: true, authFlow: null, installJob: null }, act: p => p.getByText('No scopes yet').waitFor() },
];

const browser = await chromium.launch({ executablePath: process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', headless: true, args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist'] });
let failures = 0;
try {
  const jobs = schemes.flatMap(scheme => CASES.filter(c => !only.length || only.some(n => c.name.includes(n))).map(c => ({ scheme, c })));
  const worker = async () => { for (let job = jobs.shift(); job; job = jobs.shift()) {
    const { scheme, c } = job;
    const [width, height] = c.size ?? [1440, 900];
    const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: Number(process.env.DPR ?? 2), colorScheme: scheme });
    const page = await context.newPage();
    page.on('pageerror', e => { failures++; console.error(`${c.name} ${scheme} pageerror ${e}`); });
    await page.route('**/pair', r => r.fulfill({ json: { token: 'x'.repeat(40) }, headers: { 'access-control-allow-origin': '*' } }));
    await page.routeWebSocket(/127\.0\.0\.1:4319/, ws => {
      ws.send(JSON.stringify({ type: 'hello', threads: c.threads ?? [], providers: c.providers ?? ready, home: HOME, setup: c.setup ?? (c.path === APP ? { welcomeDone: true, authFlow: null, installJob: null } : setup()) }));
      ws.onMessage(raw => {
        const m = JSON.parse(String(raw));
        if (m.requestId) ws.send(JSON.stringify({ type: 'providers', providers: c.providers ?? ready, requestId: m.requestId }));
      });
    });
    try {
      await page.goto(base + c.path);
      if (c.path === APP) {
        await page.waitForFunction(() => !!(globalThis as any).__documentOpened && !document.querySelector('.loading'), null, { timeout: 40_000 });
        await page.getByRole('button', { name: 'Model (the agent)', exact: true }).first().click({ timeout: 20_000 });
        await page.locator('.agent-panel[data-connection=connected]').first().waitFor({ timeout: 10_000 });
      } else {
        if (c.path === WELCOME) await page.locator('.welcome .agent').nth(2).waitFor({ timeout: 10_000 });
        await page.waitForTimeout(900);
      }
      await c.act?.(page);
      await page.waitForTimeout(500);
      await page.screenshot({ path: `${out}/${c.name}-${scheme}.png` });
      console.log(`${c.name}-${scheme}`);
    } catch (error) { failures++; console.error(`${c.name} ${scheme} FAILED ${String(error).split('\n')[0]}`); }
    await context.close();
  } };
  // Each app page holds its own engine, so a few at a time.
  await Promise.all(Array.from({ length: Number(process.env.JOBS ?? 4) }, worker));
} finally { await browser.close(); }
console.log(failures ? `${failures} failure(s)` : '(no page errors)');
process.exit(failures ? 1 : 0);
