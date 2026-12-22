# Native agents: CLI agents with full computer access, chat and control surface in Iron

**Status:** drafted 2026-12-14 from a read of T3 Code (`pingdotgg/t3code` at `6592bfc5`,
MIT, cloned at `~/Documents/PROGRAM_LOCAL/t3code`). Nothing built yet. Keys `NA-*`.
Supersedes [`agent-runtimes.md`](agent-runtimes.md) and, once NA-5 lands, the markup
agent described in [`agent-streaming.md`](agent-streaming.md) and `manifest.ts`.

## 1. The flip

**Today** Iron encloses the agent. The chat calls a model (browser Anthropic SDK, or the
loopback `scripts/agent-bridge` running `claude -p --tools ''` / `codex app-server`),
receives `<edit>`/`<look>` markup as plain text and applies it. The model has no tools,
no shell, no files. The code-mode SDK (`iron.tx()`, `iron_run`, `iron_capture`) reaches a
model only through the benchmark's stdio MCP server and a headless Chrome page.

**Target** (T3's shape): the user picks Claude Code, Codex or an ACP agent (Antigravity,
Gemini CLI, Kiro, …) in Iron's chat. Iron runs that CLI natively as a normal agent with
its own login, its own tools and full access to the machine in the chosen permission
mode. Iron gives it one more MCP server, `iron`, bound to the chat thread: the document
SDK, captures, dialogs, cards. The chat UI, approvals and questions render in Iron.

This is the bitter-lesson split applied to the harness: the agent owns its loop, shell,
files and algorithms; Iron owns the boundary (identity, undo, ports, the document, what
the person sees and approves).

Web stays deprioritized (§7).

## 2. How T3 does it (what we copy)

Three pieces, all inside T3's server process (`apps/server`, Effect 4, ~400k lines):

1. **Provider adapters** turn each CLI's native protocol into one event model.
   - Claude Code: `@anthropic-ai/claude-agent-sdk` `query()` in streaming-input mode,
     `pathToClaudeCodeExecutable` = the user's installed `claude`. `canUseTool` turns
     permission prompts, `AskUserQuestion` and `ExitPlanMode` into cards.
     (`apps/server/src/orchestration-v2/Adapters/ClaudeAdapter.ts`, 18k lines of edge cases.)
   - Codex: `codex app-server` JSON-RPC over stdio: `thread/start`, `turn/start` with
     approval and sandbox policy, server requests for approvals and `requestUserInput`.
     (`CodexAdapter.ts`, 11k lines; generated protocol in `packages/effect-codex-app-server`.)
   - Everyone else: ACP (`initialize`, `session/new`, `session/prompt`,
     `session/request_permission`), with the ACP Registry
     (`cdn.agentclientprotocol.com/registry/v1/latest/registry.json`) for discovery and
     pinned installs. Antigravity is `agy acp`; Gemini CLI comes through the registry.
2. **An MCP server for the app's own tools**, streamable HTTP on loopback at `/mcp`.
   Each provider session gets a random bearer token whose SHA-256 maps to
   `{thread, session, capabilities}`; handlers read the caller from the token, never
   from arguments. `tools/list` is filtered per token, and every handler re-checks the
   capability. Injection: Claude SDK `mcpServers: {type:"http", url, headers}` plus
   `allowedTools: ["mcp__t3-code__*"]`; Codex `-c mcp_servers.t3-code={url,http_headers,tool_timeout_sec}`;
   ACP `session/new.mcpServers`, through a tiny stdio→HTTP relay for agents without HTTP
   MCP. (`apps/server/src/mcp/McpSessionRegistry.ts`, `McpHttpServer.ts:388-470`,
   `AcpMcpStdioBridge.ts`.)
   - Blocking user tools (`request_secret`, questions) write a pending card, keep the
     HTTP call open until the card resolves, and cancel the card if the call drops.
     Tool timeouts are ~65 min for this.
   - Chat-rendered results (`html_render`) return `{attachmentId}` in structured output;
     the UI reads it off the tool item.
3. **Instructions** appended only when the server is attached: Claude
   `systemPrompt: {type:"preset", preset:"claude_code", append}`; Codex `turn/start`
   `additionalContext` entries (≤1,000 tokens each).
   (`packages/provider-core/src/server/orchestrationInstructions.ts`.)

**Setup flow** (the part to replicate nearly identically): detect the binary on PATH
(including volta/mise shims) → read its version against a manifest of supported and
broken ranges → passive auth probe (`claude auth status --json`, Codex
`account/read`) → sign in when needed (`claude auth login`, Codex `account/login/start`,
ACP auth methods), relaying URL or one-time code into a card → list models (Claude:
`initializationResult()` from a never-yielding `query()`, no API call; Codex `model/list`;
ACP lazily advertised options) → offer the vendor's own installer when missing. The UI is
a wizard (`apps/web/src/components/settings/AddProviderInstanceDialog.tsx`: Provider →
Identity → Config → Sign in) plus a status card per instance.

## 3. What can be copied, and what can't

T3's code is MIT, but **its name, logo and branding are not** (`TRADEMARK.md`). Copied
files keep their MIT notice in a header and a `third-party-licenses/t3code.txt`; no T3
naming in UI.

Every T3 package is built on Effect 4 (a patched 4.2.0) and the orchestration-v2 event
store. Adopting Effect to lift code verbatim would import a framework, a patch and a
second architecture; the liftable packages are mostly generated protocol schemas that
upstream SDKs already provide. So: **copy logic and wire formats, not the framework.**

| T3 source | Lines | Iron use |
|---|---|---|
| `effect-acp`, `effect-codex-app-server` | 25k / 60k (mostly generated) | **Don't lift.** Use `@agentclientprotocol/sdk` and `codex app-server generate-ts` types |
| `apps/server/src/mcp/McpSessionRegistry.ts` | 249 | Port: token issue/hash/idle-expiry/revoke, `Map` + `crypto` instead of Effect refs |
| `apps/server/src/mcp/AcpMcpStdioBridge.ts` | 473 | Port as a ~100-line fetch relay (sidecar subcommand) |
| `provider-core/src/server/mcpSession.ts` | 98 | Copy shapes (config, header names) |
| `provider-core/src/server/orchestrationInstructions.ts`, `runtimeInstructions.ts` | 184 / 107 | Template for Iron's instructions; rewrite the text |
| `provider-acp/src/server/clientPolicy.ts` | 369 | Port: runtime mode → allow/ask/deny with symlink-safe path containment |
| `apps/server/src/provider/localBinaryProbe.ts`, `provider-core/src/server/snapshotProbe.ts` | 162 / 347 | Port: PATH + shim resolution, fingerprint, passive probe under deadline |
| `apps/server/src/provider/ClaudeAuth.ts`, `CodexCliAuth.ts` | 327 / 227 | Port: auth status and sign-in flows |
| `packages/shared/src/vendorCliInstall.ts` | 81 | Copy: vendor install scripts |
| `apps/server/src/provider/model-manifest.json` | 1,000 | Copy the `compatibility` + model structure; trim to our three drivers |
| `provider-acp-registry/.../AcpRegistrySupport.ts` | 2,431 | Port the registry schema and npx/uvx/binary + sha256 install, later (NA-7) |
| Claude/Codex/ACP adapters | 18k / 11k / 14.5k | **Don't copy.** Read as the catalogue of traps (§6) |
| `AddProviderInstanceDialog.tsx`, `ProviderInstanceCard.tsx` | 825 / 1,612 | Re-implement the same flow in Svelte with Bits UI |
| orchestration-v2, SQLite, checkpoints | 116k | **Skip.** Transcripts in Iron's scope storage; providers resume natively |

## 4. Architecture

```
Svelte chat (webview)  ──WS, loopback, token──▶  iron-agent-host (Bun sidecar, Tauri externalBin)
   ▲  renders events, cards                          ├─ providers/claude.ts  (claude-agent-sdk → user's `claude`)
   │  answers approvals/questions                    ├─ providers/codex.ts   (`codex app-server`, JSON-RPC)
   │  runs SDK calls (code-tools) ◀── tool relay ──  ├─ providers/acp.ts     (`@agentclientprotocol/sdk`)
   ▼                                                 ├─ setup/  probe, auth, install, manifest
Iron engine (native, in-process)                     └─ mcp/   streamable HTTP /mcp, per-thread tokens
```

- **Sidecar, not Rust.** The CLIs' first-class integrations are TypeScript SDKs, and
  `scripts/agent-bridge` already proves the loopback-plus-token shape. Ship it as
  `bun build --compile` under `src-native` `externalBin`; Tauri starts it, passes port and
  token to the main window only (as `agent.rs` does today), and kills it on exit.
  `scripts/agent-bridge` is deleted, not kept alongside.
- **Tool calls run in the webview.** The SDK (`src-ui/model/code-tools.ts`,
  `makeCodeTools` over `DocumentClient`) already runs against the native engine through
  `native_adapter.ts`. The sidecar's MCP handlers forward `{threadId, tool, args}` over
  the WebSocket; the webview runs it on that thread's document and replies. One SDK
  implementation, and every write stays a transaction through `iron_document` with undo
  and provenance.
- **Background documents.** Agents keep working on documents that are not on screen.
  `iron_run({document?, script})` defaults to the thread's open document; with
  `document` it calls `runInDocument(id, script)` (`src-ui/runtime/document_agent.ts`,
  `8b5e3907`), which runs the script against the stored scope in its own detached
  engine worker and borrows no editor state. Native check (NA-2): that path needs a
  wasm worker and OPFS inside the Tauri webview, and native scopes were reported
  ephemeral, so verify it there before relying on it.
- **One event model**, trimmed from T3's: session `{status, startupPhase}`; turn
  `{id, status}`; items upserted by id (`user_message`, `assistant_message`, `reasoning`,
  `command`, `file_change`, `tool_call`, `subagent`, `todo_list`, `plan`, `error`);
  runtime requests `{id, kind, options (native ids), status}`; and `turn.terminal`
  `{completed|interrupted|failed|usage_limit}` that settles every open item and request.
- **Permission modes** default to **full access** (decided 2026-12-14), matching how
  people run Claude Code and Codex; supervised and auto-edit stay selectable per
  thread. Modes are the provider's native ones (supervised → Claude `default` / Codex
  `untrusted` with a workspace-write sandbox; auto-edit → `acceptEdits` /
  `on-request`+workspace-write; full access → `bypassPermissions` / Codex's granular
  policy + `danger-full-access`). Never emulate a mode by auto-answering, with two
  exceptions:
  - **ACP agents, Antigravity included** (the user, 2026-12-15). `agy` rejects its own
    full-access modes, so Iron answers ACP permission requests itself by mode
    (`acp/policy.ts`, T3's `clientPolicy`): full access allows, auto-edit allows edits
    inside the workspace, supervised asks.
  - **Codex MCP approvals.** In full access Iron accepts Codex's MCP tool-call
    elicitations, as T3 does. For Iron's own `iron` server it accepts them in every
    mode, because the host gates `iron_run`/`iron_undo` itself and is the one place
    that asks.
- **Working directory.** A thread's cwd is the document's project folder (a native
  scope on disk) or a folder the person picks. Attachments go to an app-data folder,
  never into the project.

### The `iron` MCP tools (first cut)

Thin wrappers over what exists; no new floor functions.

| Tool | Backs onto |
|---|---|
| `iron_run({document?, script})` | `code.run` on the open document, or `runInDocument` on a stored one: the TS SDK (`iron.*`, `iron.tx()` → `tx_apply`) |
| `iron_capture(target?)` | `code.capture` → image content |
| `iron_help(query?)` | `iron.help/describe/examples` from `discovery.generated.ts` |
| `iron_undo()` | `agent_undo` |
| `send_to_user(markdown)` | chat card |
| `ask_user(questions)` | blocking card, T3's request-secret pattern |
| `show_html(html)` | chat iframe from structured `{attachmentId}` |

## 5. Work order

Each item deletes what it replaces. Budgets are net lines.

- **NA-1 Sidecar skeleton and Claude.** *Done 2026-12-14* (see "NA-1 evidence" below).
  Scope: `iron-agent-host` with WS protocol, the event
  model, and the Claude driver (streaming input, interrupt, resume, `canUseTool` →
  approval and question cards). Tauri spawns it. Chat panel renders items and cards.
  *Exit:* native app, Claude Code edits a file in a test folder after an in-app approval,
  and Stop works mid-turn. Budget +2,000.
- **NA-2 `iron` MCP server.** *Done 2026-12-15* (see "NA-2 evidence" below). Per-thread tokens (port of `McpSessionRegistry`), the
  table above, webview tool relay, instruction append. *Exit:* Claude in the native app
  builds a small composition with `iron_run`, the person undoes it in one step, and
  `iron_capture` returns pixels. Budget +1,200.
- **NA-3 Codex driver.** *Harness done 2026-12-15; live Codex inference pending quota reset* (see "NA-3 evidence" below). app-server thread/turn, approvals, `mcp_servers.iron`
  overrides, `additionalContext` instructions. *Exit:* same as NA-2 with Codex. Budget +900.
- **NA-4 Setup and providers settings.** *Done 2026-12-15* (see "NA-4 evidence" below). First, a **welcome on first launch** (asked
  2026-12-14): one page with two choices side by side, *Start creating* (set up AI
  later) and *Integrate your agents*. The second walks through adding a provider
  (Claude Code, Codex or Antigravity) with T3's wizard flow below; the first goes
  straight to the editor, and the agent panel offers the same setup later. Then:
  probe, version manifest, auth status and
  sign-in, model lists, vendor install; Svelte wizard and status cards, styled per
  AGENTS.md. *Exit:* a machine without `codex` installs and signs it in from Iron.
  Budget +1,800.
- **NA-5 Delete the enclosed agent.** *Done 2026-12-15* (see "NA-5 evidence" below). Remove markup `ask` (`model/agent.ts`,
  `manifest.ts`, `edit.ts`, `merge.ts`, `transport.ts`, `runtime-options.ts`,
  pairing files, `reply` parsing in Rust), the browser API-key path and
  `scripts/agent-bridge`. The benchmark's MCP server shares the `iron` tool definitions.
  Expected net negative.
- **NA-6 ACP.** *Done 2026-12-15* (see "NA-6 evidence" below). `agy acp` (Antigravity) first, then the registry list, stdio relay for
  agents without HTTP MCP, `clientPolicy` port. Budget +1,200.
- **NA-7 Registry installs and multiple instances** (two accounts on one driver). *Done 2026-12-15* (see "NA-7 evidence" below).

## 6. Traps T3 learned (from `docs/internals/03_providers.md` and the adapters)

Honest capabilities (declare only what the provider enforces; every request declinable).
Passive health probes (never start a session, MCP or login to check status). Wait for
lazily advertised options; `"Default"` is not a model id. Gate Stop on the turn-started
signal. Subagents and background work report after a turn ends: route by subagent and
don't idle-kill. Settle everything on every terminal path. Classify quota errors as
`usage_limit` with reset time. Canonicalize cwd (macOS `/tmp`). Claude `query()` boot can
take a minute: time-box MCP registration. Codex hangs on a lone surrogate in prompt text.
Update a CLI only through the installer that provably owns its path.

## 7. Web (deferred)

The browser has no local agent. Later: a cloud agent on API credits, talking to the same
`iron` MCP surface over an authenticated tunnel, possibly working in a cloud VM. Nothing
in NA-1–NA-7 blocks that: the tool surface and event model are transport-independent.

## 8. Decisions (2026-12-14)

1. **Sidecar runtime:** a compiled Bun binary (`bun build --compile`), shipped as a
   Tauri `externalBin`.
2. **Background work:** threads are not tied to a window. A tool call names a document
   or uses the thread's; documents off screen run through `runInDocument`.
3. **Default permission mode:** full access. Supervised modes remain per thread.
4. **Setup UI:** follow T3's provider flow as closely as possible (the
   `AddProviderInstanceDialog` wizard, per-provider status cards, probe → version →
   auth → models → install), rebuilt in Svelte with Bits UI and Iron's styling, with no
   T3 naming.

Side research: [`../notes/t3-provider-traps.md`](../notes/t3-provider-traps.md) (the
trap catalogue mined from T3's adapters, fix history and replay fixtures) and
[`../notes/bun-compute.md`](../notes/bun-compute.md) (whether native code models
should run in Bun; a side plan, not scheduled).

## NA-1 evidence (2026-12-14)

**Built.**
- `src-agent/`: `main.ts`, `host.ts`, `claude.ts`, `instructions.ts`, `resolve.ts` (moved
  from the bridge). Threads persist in the app data folder, `agent-host/threads/*.json`.
- `src-ui/agent/`: `protocol.ts`, `client.svelte.ts`, `AgentPanel.svelte`,
  `AgentItem.svelte`, `RequestCard.svelte`. On native the Model view is this panel;
  `?agents` shows it on a dev page beside `bun run agent:dev`.
- `src-native/src/agent_host.rs`: starts the sidecar with a fresh token, serves
  `agent_host` to the main window only, and stops it on exit; the host also exits when
  its stdin closes. `agent:build` compiles it (`bun build --compile`, ~72 MB) and the
  bundle carries it as an `externalBin`. CSP allows `ws://127.0.0.1:*`.
- Traps applied from [`../notes/t3-provider-traps.md`](../notes/t3-provider-traps.md):
  TR-CL-4/5 (turn status from `is_error`/`terminal_reason`), TR-CL-38 (strip parent
  Claude session variables), Stop gated on the turn starting, and every terminal path
  settles open tools and requests.

**Checks.**
- `tests/agent-host.live.test.ts` (real Claude Code, Haiku): a supervised Write waits for
  approval and lands; Stop interrupts a running `sleep 60`. 2 pass.
- The compiled binary detected Claude Code 2.1.347, replied, and saved the thread.
- Chrome (`&agents`): AskUserQuestion rendered as a card, the answer reached Claude,
  and it replied "You chose Blue."; no page errors. The default smoke passed.
- Packaged app (`IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_AGENT_HOST_TEST=1`,
  `src-native/test/agent-host.js`): host started, panel connected, Claude replied;
  5 checks, 3 runs out of 3.

**Found.**
- The native UI build had been broken since `8b5e3907`: `document_agent.ts` pulled the
  browser engine into the native bundle. Native builds now alias it to
  `document_agent_native.ts`, which refuses clearly. So **background documents do not run
  natively yet**: `runInDocument` needs the wasm engine, which native builds exclude.
  NA-2 must give the native engine a second, detached document (or a native
  `runInDocument`) before `iron_run({document})` works there.
- Open: in the packaged demo layout the Lesson tab sometimes comes back in front of the
  Model view during a turn, unmounting the panel (the turn itself completes). The self-test
  brings the Model tab forward again; the cause is not yet found.

## NA-2 evidence (2026-12-15)

**Built.**
- `src-agent/mcp/registry.ts` (ported from T3's `McpSessionRegistry.ts`, MIT, license in `third-party-licenses/t3code.txt`): per-session random bearer tokens hashed with SHA-256, wall+monotonic idle expiry, `touch` refresh on turns, session/thread revocation.
- `src-agent/mcp/server.ts`: Streamable HTTP `/mcp` endpoint refusing `Origin` headers (403) and unauthenticated requests (401), serving `iron_run` (TS→JS via `Bun.Transpiler`), `iron_capture`, `iron_help`, `iron_undo`, `send_to_user` (chat card), `ask_user` (blocking question card cancelled on turn end or HTTP abort), and `show_html` (sandboxed iframe + `attachments/<id>.html` + `{attachmentId}` structured output).
- `src-agent/host.ts` + `src-ui/agent/client.svelte.ts`: WebSocket `tool_call`/`tool_result` relay; `App.svelte` connects `agentClient()` eagerly on native/`?agents` so tools run even when the Model tab is hidden. `claude.ts` injects `iron` over `mcpServersDelivery: 'initialize'` with `allowedTools: ['mcp__iron__*']`, 65 min tool timeout (TR-CL-37), `alwaysLoad: true`, and `MCP_CONNECTION_NONBLOCKING=0` on resume (TR-CL-36). `instructions.ts` appends the `iron` tool guide (<4 KB, TR-CX-35) only when MCP is attached.
- `src-native/tauri.conf.json`: added `'unsafe-eval'` to `script-src` so `iron_run` (`new AsyncFunction`) and `code_model_worker.ts` execute inside native WKWebView.

**Checks.**
- `tests/agent-mcp.test.ts`: 5 pass (35 assertions: registry expiry/touch/revoke, 4 KB instruction budget, Origin/auth checks, all 7 MCP tools, WS relay, HTML attachment persistence, blocking `ask_user` answer + abort cancellation).
- `IRON_LIVE_AGENT=1 IRON_CLAUDE_CONFIG_DIR=~/.claude_2nd bun test tests/agent-host.live.test.ts -t "iron MCP server"`: real Claude Code connected to `/mcp` and called `iron_run` + `iron_capture` (1.82 s).
- Packaged native app (`IRON_NATIVE_SELF_TEST=1 IRON_NATIVE_AGENT_HOST_TEST=1`): 9/9 checks passed, 0 errors — Claude built `NA2Box` with a 200×120 red rect via `iron_run`, `iron_capture` returned non-uniform PNG pixels (`differsBounds [16,16,216,136]`), and one `undo()` removed it; no stray host left.
- Full JS suite (`bun test tests/`): 343 pass, 0 fail. `bun run check`: 0 errors. Default `smoke.txt`: 6 assertions passed, no page errors.

**Found.**
- Native WKWebView CSP had blocked `new AsyncFunction` (`iron_run`); fixed in `tauri.conf.json`.
- Cause of NA-1's "Lesson tab jumps in front of Model view" identified: `src-ui/views/workspace.ts` inserts the first narrative asynchronously at `index: 0` with `inactive: false`.
- Native background documents (`runInDocument` for an offscreen scope) remain stubbed in `document_agent_native.ts`; `iron_run({document})` routes to the open document when `document` matches or is omitted, and uses `runInDocument` in browser mode.

## NA-3 evidence (2026-12-15)

**Built.**
- `src-agent/codex.ts`: `CodexAppServerClient` + `codexSession` driving `codex app-server --listen stdio:// -c thread_unload_delay_secs=0` with chunked UTF-8 line framing (128 MiB cap, stray non-JSON line tolerance, stderr error extraction, exit-code race, RPC timeouts, SIGTERM→SIGKILL), `initialize` (`experimentalApi: true`, `optOutNotificationMethods: ['turn/diff/updated']`), `thread/start` and `thread/resume` (`excludeTurns: true`, per-thread `mcp_servers.iron` overrides with 65 min timeout and 10 s startup grace), `turn/start` (`additionalContext.iron`, lone-surrogate sanitization, granular full-access policy), approvals (`item/commandExecution/requestApproval`, `item/fileChange/requestApproval`, `mcpServer/elicitation/request`, per-thread session allowances), `item/tool/requestUserInput`, `serverRequest/resolved`, `willRetry` tolerance, quota classification (`usage_limit`), and `turn/interrupt` + background terminal cleanup.
- Wired `codex` into `protocol.ts`, `host.ts`, `main.ts` (`resolveCodex`), `client.svelte.ts`, and `AgentPanel.svelte` (provider picker in composer footer).
- Updated Tauri in `Cargo.lock` to the latest 2.x release (`tauri 2.13.1`, `tauri-build 2.8.1`, `tauri-runtime-wry 2.14.0`, `wry 0.58.2`, `tao 0.38.0`).

**Checks.**
- `tests/agent-codex.test.ts` (4 pass, 21 assertions):
  - Full mock `codex app-server` end-to-end against the real `iron` HTTP `/mcp` server and WebSocket relay (`iron_run` + `iron_capture`, lone surrogate stripping, `additionalContext`, stray stdout warning line, `willRetry`, supervised approval with `allow-session` memory, `requestUserInput`, `usageLimitExceeded` classification + open tool settlement, and mid-turn `interrupt`).
  - Real installed `codex-cli 0.178.0-alpha.5` `app-server` zero-quota handshake (`initialize`, `initialized`, `account/read`, `model/list`).
- `cargo check -p iron-native --bin iron-native --profile dev-opt --target aarch64-apple-darwin` passed against Tauri 2.13.1.
- `bun run check`, `bun run agent:build`, and full JS suite (`bun test tests/`) passed.

**Pending.**
- Live Codex inference exit check (`iron_run` + `iron_capture` + undo with real Codex) is deferred because the machine's Codex account is currently out of usage.

## NA-4 evidence (2026-12-15)

**Built.**
- `src-agent/setup/`:
  - `manifest.ts` (ported from T3 Code's `model-manifest.json`, `providerCompatibility.ts`, `vendorCliInstall.ts`, MIT): version compatibility ranges (`supported`, `graceful`, `unsupported`, `broken`, `unknown`), curated model lists, vendor CLI install commands and install directories for Claude Code, Codex, and Antigravity.
  - `store.ts`: persists `<dataDir>/setup.json` (`welcomeDone` + per-provider `label`, `binaryPath`, `configDir`, `defaultModel`).
  - `probe.ts`: passive PATH + vendor-dir discovery, launcher/shim detection, `--version` compatibility check, passive auth status (`claude auth status --json`, short-lived Codex `account/read` + `model/list`, passive `agy --version`).
  - `auth.ts` (ported from T3 Code's `ClaudeAuth.ts` and `CodexCliAuth.ts`, MIT): interactive sign-in and sign-out for Claude (`claude auth login --claudeai|--console|--sso`, browser URL capture + code paste) and Codex (`account/login/start` for ChatGPT browser OAuth, device code, and API key).
  - `install.ts`: streaming vendor installer runner with cancellation and automatic re-probe on completion.
- `src-ui/agent/`:
  - *Redesigned 2026-12-22 (see "First-run and chat redesign" below); the four-step wizard is gone.*

**Checks.**
- `tests/agent-setup.test.ts` (5 pass, 27 assertions): semver compatibility matrix, vendor install scripts, Claude URL validation, `SetupStore` persistence, and the full NA-4 exit flow (an isolated environment with no `codex` installs it via the installer runner, re-probes `0.178.0` + models, signs in via API key, confirms `signed-in`, and dismisses welcome).
- Chrome visual verification at `1×` and `2×` (`na4-welcome-1x.png`, `na4-welcome-2x.png`, `na4-wizard-step1.png`, `na4-wizard-config.png`, `na4-wizard-signin.png`, `na4-settings-agents-1x.png`): zero page errors; all three local CLIs detected (`Claude Code v2.1.347`, `Codex v0.178.0-alpha.5`, `Antigravity v1.5.30`) with live account status.
- Full JS suite (`bun test tests/`): 352 pass, 0 fail. `bun run check`: 0 errors. Default `smoke.txt`: 6 assertions passed, no page errors.
- Packaged native app rebuilt cleanly on Tauri 2.13.1 (`bun run native:build`, `wry 0.58.2`, `tao 0.38.0`). Startup, `on_page_load` reload, `agent_host` IPC, and `editor-loaded` passed; full display-ticked self-test awaits an awake display (`CVDisplayLink unavailable (no active display)` while the Mac screen is asleep; the 9/9 NA-2 self-test passed immediately prior while the display was awake).

**Next unmet check:** see "Still open" at the end.

## NA-5 evidence (2026-12-15)

**Deleted & shared.**
- Removed the enclosed markup agent, browser API-key path, local pairing/bridge scripts, and legacy chat UI (`src-ui/model/{agent,manifest,edit,merge,transport,runtime-options,local-pairing,native-pairing,progress,conversation}.ts`, `scripts/agent-bridge/`, `scripts/{dev,native}-agent.ts`, `src-native/src/agent.rs`, `src-native/test/agent.js`, `src-ui/lib/AgentSettings.svelte`, `src-ui/chat/{ChatComposer,ChatMessage,ChatPanel,ChatProgress,ChatThreads,ChatTranscript,ChatVisual,ModelEffortPicker}.svelte`, `src-ui/chat/{history,sessions.svelte}.ts`, `@anthropic-ai/sdk`).
- Deleted Rust `iron_document::reply` (`src/iron_document/src/reply.rs`, `tests/reply.rs`) and its `reply_read`, `reply_stream`, `edit_revise` FFI commands, and regenerated `src-ui/runtime/protocol.generated.ts` and `src/reply_checks.generated.rs`.
- Rewired `ModelView.svelte` and `NarrativeView.svelte` onto `AgentPanel.svelte` (with `compact` and `contextPrefix` props for Authoring/Hybrid/Exploration modes), stripped enclosed-agent state/methods from `document_client.svelte.ts`, and extracted shared `iron` MCP tool definitions/transpiler into `src-agent/mcp/iron-tools.ts` used by both `src-agent/mcp/server.ts` and `.claude/skills/run-iron/code-bench/{mcp-server,mcp-content}.ts`.
- Net diff: **~-7,290 lines** (well below NA-5's net-negative budget). Also restored `wasm-bindgen 0.2.129` in `Cargo.lock` while keeping `tauri 2.13.1`.

**Checks.**
- `bun run check`: 0 errors.
- `bun test tests/`: 286 pass, 3 live skip, 0 fail.
- `bun test ./.claude/skills/run-iron/code-bench/mcp-content.test.ts`: 15 pass, 0 fail.
- `cargo test -p iron_document --target aarch64-apple-darwin`: 828 pass, 0 fail.
- `cargo check -p iron-native --bin iron-native --profile dev-opt --target aarch64-apple-darwin`: passed.
- `BACKENDS=webgl2 zsh .claude/skills/run-iron/build.sh` + `smoke.txt` on port 5185: 6/6 assertions passed, no page errors.
- `bun run agent:build`: compiled `iron-agent-host-aarch64-apple-darwin`.

## NA-6 evidence (2026-12-15)

**Built.**
- `src-agent/rpc-stdio.ts`: extracted shared NDJSON JSON-RPC 2.0 stdio transport (chunked UTF-8 line framing, 128 MiB cap, stray/blank line tolerance, int32 request IDs, notifications without `id`, synchronous `onServerRequest` dispatch, 250 ms exit-code race, POSIX process-group SIGTERM→SIGKILL) shared by both `codex.ts` (`-242` lines removed) and `acp/driver.ts`.
- `src-agent/mcp/stdio-bridge.ts` (ported from T3 Code's `AcpMcpStdioBridge.ts`, MIT): stdio-to-HTTP JSON-RPC relay handling `Mcp-Session-Id`, `Mcp-Protocol-Version`, handshake barrier, SSE & JSON responses, manual `\n` framing (preserving U+2028/U+2029), and `DELETE` on EOF; exposed as `iron-agent-host --mcp-stdio-bridge` fast-path subcommand in `src-agent/main.ts`.
- `src-agent/acp/policy.ts` (ported from T3 Code's `clientPolicy.ts`, MIT): symlink-safe `canonicalPathForContainment`, `acpChangedPathsOfToolCall` (locations, diffs, rawInput), and `acpPermissionDisposition` for `full-access` / `auto-edit` / `supervised`.
- `src-agent/acp/driver.ts`: ACP driver (`AcpStdioClient` + `acpSession`) supporting Antigravity (`agy acp`: `AGY_CLI_DISABLE_AUTO_UPDATE=true`, `fs.writeTextFile: false`, eager `authenticate`, `_meta.antigravity` `systemPrompt.append` + `eagerMcpServers`, unadvertised HTTP MCP override, numerically sorted `interaction_` questions, `exit_code` failure check, `QUOTA_EXHAUSTED` classification) and generic ACP agents (falling back to `--mcp-stdio-bridge` when `mcpCapabilities.http` is false).
- Wired Antigravity (`runtimeSupported: true`, `GEMINI_HOME`, `resolveAgy`) across `host.ts`, `main.ts`, `resolve.ts`, `manifest.ts`, `probe.ts`, `AgentPanel.svelte`, and `ProviderSetupWizard.svelte`.

**Checks.**
- `tests/agent-acp.test.ts` (6 pass, 37 assertions): `clientPolicy` workspace containment & symlink-escape blocking, `parseAcpVersion`, `runMcpStdioBridge` end-to-end (including U+2028/U+2029 & EOF `DELETE`), full Antigravity ACP flow (HTTP `/mcp` relay, tool merge & `exit_code`, numeric questions, `allow-session` fallback to `allow_once`, quota refusal, `session/cancel` without `id`), generic ACP agent spawning `iron-agent-host --mcp-stdio-bridge` end-to-end, and real installed `agy acp` (v1.5.30) zero-quota `initialize` handshake.
- All 5 agent suites (`25 pass, 0 fail`), `bun run check` (`0 errors`), `bun run agent:build`, and `smoke.txt` (`6/6 assertions, no page errors`).

## NA-7 evidence (2026-12-15)

**Built.**
- A provider is now an **instance** `{id, driver, config}` (`src-agent/setup/store.ts`). The
  three CLIs are always there; extra instances carry their driver: another account on
  Claude Code, Codex or Antigravity with its own config folder (`CLAUDE_CONFIG_DIR`,
  `CODEX_HOME`, `GEMINI_HOME`), or an `acp-registry` agent. The host routes sessions,
  sign-in, install and the `iron` tool gate by driver, never by instance name; sign-in
  and install of an extra account use its CLI's flow. Instance ids are lowercase slugs;
  built-ins cannot be removed; a chat must name an instance that exists.
- `src-agent/setup/registry.ts` (ported from T3's `AcpRegistrySupport.ts`, MIT): the ACP
  Registry catalogue (2 MiB cap, 5-minute cache, disk fallback) and installer. Binaries
  are downloaded, SHA-256-checked, listed before extraction (no absolute or `..`
  entries) and installed under `<dataDir>/acp-agents/<id>/<version>/<target>/`;
  `npx`/`uvx` distributions must pin an exact version. The registry's `args` and `env`
  are kept with the instance and reach the agent; agents without HTTP MCP get Iron's
  tools through the stdio bridge (NA-6).
- Settings → Agents: **Add account** on each CLI's card (name + config folder),
  **Remove** on extra instances, and **More agents**: browse and search the ACP Registry
  and install with live progress. The wizard lists CLI instances; registry agents sign in
  through the agent itself.

**Checks.**
- `tests/agent-registry.test.ts` (7 pass, no network): a loopback registry; the parser
  drops floating versions and unsafe ids; a tampered checksum is refused and adds
  nothing; the verified mock ACP agent installs byte-identical, is marked installed in the
  catalogue, and completes a chat turn that calls Iron's tools through the stdio bridge
  with the registry's env; a second Claude account runs with its own `CLAUDE_CONFIG_DIR`
  (a fake `claude` reports it) while the built-in does not; removal and id validation.
- The mock ACP agent moved to `tests/fixtures/mock-acp.ts`, shared with `agent-acp.test.ts`.
- Full suite 299 pass (3 live skip), `bun run check` 0 errors, `agent:build`.
- Chrome: Settings → Agents loaded the real ACP Registry (46 agents) and the Add-account
  form, no page errors (`na7-agents.png`, `na7-registry.png`).

## Still open (2026-12-15)

All seven items are built. Not yet verified or decided:
1. ~~Live Codex turn~~ **Passed 2026-12-15** (see "Live harness checks" below).
2. ~~Native self-test after NA-4–NA-7~~ **Passed 2026-12-15:** 9/9 checks in 3 of 3 runs
   on Tauri 2.13.1 (host, panel, Claude builds NA2Box through `iron_run`, non-uniform
   `iron_capture` pixels, one undo removes it), after the Lesson-tab fix below.
3. **Background documents on native: out of scope (the user, 2026-12-15).** The native app
   assumes a single open document. Agents work on any page of it, including hidden ones,
   in the live engine. `iron_run({document})` on another saved file works in the browser
   only; native refuses it clearly (`document_agent_native.ts`). Undo by actor and the
   multi-document questions are in
   [`../notes/agent-concurrency-and-multi-document.md`](../notes/agent-concurrency-and-multi-document.md).
4. ~~Lesson tab in front of the Model view~~ **Fixed 2026-12-15.** Cause: the workspace
   lays out the document's tabs only once the document is open (`addDocumentViews`,
   after the engine settles and `narrative_list` answers), seconds after the base
   layout is on screen, and it put the first narrative in front of the left group
   unconditionally. Bringing the Model view forward in that window (a person, or the
   self-test, which started before `__documentOpened`) was undone and unmounted the agent
   panel. Reproduced in Chrome with the showcase. Now the narrative goes in front only if
   the group still shows the base layout's front tab (Layers); otherwise it joins
   behind. The native self-test also waits for `__documentOpened`.
5. ~~Antigravity full access~~ **Decided 2026-12-15:** the exception in §4. Iron answers
   ACP permissions by mode.
6. **A real registry install** of a third-party agent (for example Gemini CLI) has not been
   run; the installer is verified against the loopback fixture only.
7. **Codex trusts some of the person's own MCP servers.** In supervised mode Codex wrote a
   file through the ChatGPT app's bundled `node_repl` server without asking. That is
   Codex's trust decision for a server in `~/.codex/config.toml`, and Iron does not
   override the person's config, so supervised Codex asks before shell commands and edits
   but not before tools Codex already trusts.
8. ~~The engine's last frame showing through the scopes page~~ **Fixed 2026-12-15.** The
   native engine and its surface outlive page loads, and every native page was
   transparent, so going back to the scopes page (a reload) showed the scope's last frame.
   Now the surface is shown only while a page holds an engine session that has drawn
   (two rendered frames with its views); a page load, or `close_session`, ends the
   session, removes its views, hides the surface by alpha (the display link is the
   view's and stops while it is hidden) and pauses the frame loop. Pages are opaque on
   native unless the host's `surfaceShown` marks them `data-surface` (app.css), so a page
   added later (accounts, projects) needs nothing. Self-test: `IRON_NATIVE_SURFACE_TEST`
   (run-iron skill).
9. **The native workspace self-test had been stale since 2026-11-16.** It stopped at its
   third check (`next_ids` was removed), so nothing after it ran. With that fixed it found
   that NA-5 broke `__iron.edit` (actor `agent`, no `ts`; fixed: `model`, `ts`). It now
   passes 10 of 11; **keyboard undo** (Cmd+Z dispatched to the window after focusing the
   canvas) did not remove the edit. **Cause (2026-12-15): the test, not the app.** Since
   `857dccef` (2026-11-12) chords are read from the physical key (`event.code`,
   `chords.ts`), and the test's synthetic event had only `key: 'z'`, so no chord was made.
   With `code: 'KeyZ'` keyboard undo and redo pass and the test reaches all 23 checks
   (2 of 3 runs; the third: "idle submits no GPU frames", likely the real cursor over
   the window).
10. ~~A bar-less window~~ **Done 2026-12-15** (the user's request; native shell, recorded
   here for want of a native-shell spec). No title bar: Tauri's overlay style with the
   traffic lights centred in the app's 36 px top row (`trafficLightPosition` 14, 20;
   tao grows the title-bar container to button height + y). `runtime/window_chrome.ts`
   owns the window's top row: the corners the platform's controls take (macOS top left
   80 px; Windows and Linux top right 138 px, where `WindowControls.svelte` draws
   Iron's buttons, the window undecorated), drag from empty top-row space and double-click
   zoom (`capabilities/default.json`). `Workspace.svelte` `fitCorners` makes room in any
   layout: a header row at a corner group's top pads by how far the corner reaches, the
   view strip starts a row lower, a group with no header row there starts its content a
   row lower. The native surface uses the whole webview under a transparent title bar
   (`content_frame`). Not built or run on Windows or Linux; previewed with `?chrome=`.
   A page without a dock (the scopes page) drags from its whole top row: the page's own
   background is a drag surface. Forcing light or dark in Settings sets the window's
   appearance too (`theme.svelte.ts`, `setTheme`); "system" follows macOS, through
   `prefers-color-scheme`, which the web view takes from the window's appearance.
11. ~~The canvas lagging the HTML while the window is resized~~ **Fixed 2026-12-15** (the
   user: "jerky", worse than the web). `panel_manager.ts` throttled window resizes to one
   per 100 ms, and suppressed the views' own updates meanwhile: right for the web, where a
   resize reconfigures the worker's canvas, but on native the host resizes its surface
   every frame by itself, so the canvas views were drawn at stale places for most of a
   drag. Native now re-measures once per animation frame, identical rects are not resent,
   the surface view autoresizes with the window at once, and its layer keeps the last
   frame pinned top left (`kCAGravityTopLeft`) until the next is drawn at the new size,
   instead of stretching it. Resize sweep (90 sizes, 1.5 s): view positions received 32 →
   176 (both views every frame); captures mid-sweep show canvas and HTML aligned.

## Live harness checks (2026-12-15)

`tests/agent-providers.live.test.ts` (paid; `IRON_LIVE_AGENT=1`) runs the same two checks
on each harness. In full access the agent writes a file with its own tools and calls
Iron's `iron_run`. In supervised mode a shell command waits for an approval card and runs
after Allow. Together with `agent-host.live.test.ts` (Claude: supervised Write, Stop, MCP
`iron_run` and `iron_capture`): **9 pass**.
- **Claude Code** 2.1.347 (Haiku).
- **Codex** 0.178.0-alpha.5 (the ChatGPT app's CLI). Fixed by this run:
  - In full access Codex asked "Allow the iron MCP server to run tool iron_run?" on every
    Iron tool call. It now accepts these as described in §4.
  - Supervised mode's read-only sandbox made the model refuse ("the directory is
    read-only") instead of asking. Supervised is now `untrusted` with a workspace-write
    sandbox, so it asks before edits and commands.
- **Antigravity** 1.5.30 with `claude-opus-5-5` (Gemini quota was used up; a passing turn
  shows the model switch took effect), with Iron answering permissions by mode.

## First-run and chat redesign (2026-12-22)

After T3 Code's Welcome page and composer. `WelcomeOverlay.svelte` is one page with a
row per agent, and `AgentSetupRow.svelte` is that row: pressing its button installs or
signs in, each step starts the next, and only what needs the person is asked. Settings →
Agents uses the same row and keeps name, model, program, config folder, extra accounts
and sign out in its menu. `ProviderSetupWizard.svelte` is deleted.

The chat folds finished steps (`WorkGroup.svelte`), words tool calls as sentences
(`labels.ts`), picks agent and model in one menu (`AgentPicker.svelte`), keeps a draft per
chat, and shows pending approvals in a narrative's compact composer too. Frosted glass is
only for HTML over HTML (`--glass`, app.css says why).

Setup faults found and fixed, each with a test in `tests/agent-signin.test.ts` or a step
in `agent-setup-smoke.ts`:

- Antigravity could not sign in (Iron suggested `agy auth login`, which does not exist),
  its login was never read, and Sign out did nothing. Now `agy login --no-browser`,
  `agy login --status` and `agy logout`. It keeps one login per computer (the OS
  keyring), so it offers no extra accounts.
- Claude Code raced two links, so a person could be asked for a code the page never
  showed. The link that returns by itself wins; the printed one is the fallback.
- A chosen program that does not run could not be cleared, and offered an install that
  could not help. The row names it and offers the default.
- An install shadowed by a broken copy earlier on PATH reported success, and other
  accounts on the same CLI were not checked again.
- A CLI too slow to answer read as signed out; a login that ended without an account read
  as done; setup errors showed only in the chat; `setup.json` could be half written.
- Agents looked ready before they were checked. The host now says `checking`.

**Design council (three rounds, overall scores).**

| Delegate | Round 1 | Round 2 | Round 3 |
| --- | --- | --- | --- |
| Claude Opus 5.6 | 8.3 | 8.5 | 9.0 |
| GPT Astra 6.3 | 8.4 | 8.9 | 9.1 |
| Gemini Neon 4 | 7.5 | 8.6 | 9.1 |

It also found, now fixed: a failed `curl | bash` download counted as an install; two
installers or two logins could overlap; a sign-in on an agent with an unreadable login
closed its own row; a browser that did not open was ticked as opened; the page under
setup showed first; messages were lost when a send failed; and an ACP agent's turn
reached the chat only when it ended, hiding its messages, approvals and Stop.
Small fixes after round 3 (links, spacing, copy) were not scored again.
Declined: blocking a send when a CLI cannot report its login, since older ones never can.
