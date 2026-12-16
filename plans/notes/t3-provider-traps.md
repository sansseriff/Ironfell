# T3 Code provider traps, for Iron's native agents

This note collects what T3 Code learned, often the hard way, about driving CLI agents. Iron's
`iron-agent-host` sidecar (plans/specs/native-agents.md) drives the same CLIs: Claude Code
through `@anthropic-ai/claude-agent-sdk`, Codex through `codex app-server`, and ACP agents
(Antigravity `agy acp`, Gemini CLI, Kiro) through `@agentclientprotocol/sdk`. T3 is MIT
licensed. We take its findings, not its Effect architecture. The sources are T3's adapter
comments and special cases, about 150 fix commits, its replay fixtures and its provider docs.
Each trap is marked **PB** (provider behaviour: any app driving that CLI hits it) or, in the
last section, **T3** (an artefact of T3's event sourcing or orchestration). The spec's §6
summarises a handful of these. This note is the full list behind it.

**Source.** `~/Documents/PROGRAM_LOCAL/t3code` at `6592bfc5e8` (2026-12-14), unshallowed. Line
numbers are at that commit. Commits are short shas with their subject in quotes. T3's
commit messages have no bodies, so a commit's reasoning comes from the comments it added.
Versions appear only where T3's code, commits or fixtures state them.

**Path abbreviations** (all relative to the t3code root):

- Claude
  - CA = `apps/server/src/orchestration-v2/Adapters/ClaudeAdapter.ts`
- Codex
  - CX = `apps/server/src/orchestration-v2/Adapters/CodexAdapter.ts`
  - CP = `packages/effect-codex-app-server/src/protocol.ts`
  - CC = `packages/effect-codex-app-server/src/client.ts`
  - CG = `packages/effect-codex-app-server/scripts/generate.ts`
- ACP
  - AP = `packages/effect-acp/src/protocol.ts`
  - AC = `packages/effect-acp/src/client.ts`
  - RT = `packages/provider-acp/src/server/AcpSessionRuntime.ts`
  - AD = `packages/provider-acp/src/server/adapter.ts`
  - RM = `packages/provider-acp/src/server/runtimeModel.ts`
- Antigravity
  - GS = `apps/server/src/provider/acp/AntigravityAcpSupport.ts`
  - GP = `apps/server/src/provider/acp/AntigravityProtocol.ts`
  - GT = `apps/server/src/provider/acp/AntigravityTurnOutcome.ts`
  - GA = `apps/server/src/orchestration-v2/Adapters/AntigravityAdapter.ts`
  - GU = `apps/server/src/provider/antigravityAuthSupport.ts`
- Kiro
  - KA = `packages/provider-kiro/src/server/adapter.ts`
  - KS = `packages/provider-kiro/src/server/acpSupport.ts`
- Other prefixes
  - prov/ = `apps/server/src/provider/`
  - FX = `apps/server/testkit/fixtures/<scenario>`

**Entry format:** symptom → cause. *Fix:* what T3 does. *Ref.* *Ver* (when known). *Test:*
a one-line Iron test idea.

---

## Cross-provider traps (from docs/internals/03_providers.md, PB)

- **TR-X-1 Options are advertised late.** Providers often advertise config, models and effort only
  after a session opens or after a model runs. *Fix:* wait for the advertisement before
  applying settings, and skip stored options that weren't offered rather than failing.
  *Test:* a mock that adverts `effort` only after the first turn, with the write deferred.
- **TR-X-2 `"Default"` is a sentinel, not a model id.** Never send it. Clear the selection
  instead. *Test:* choosing Default sends no model field.
- **TR-X-3 A Stop sent too early is lost.** A cancel sent before the provider registers the
  prompt is ignored, or leaves the session stranded. *Fix:* gate cancel on the turn-started
  signal (see TR-CL-26, TR-CX-23, TR-ACP-9, TR-KI-7). *Test:* Stop 1 ms after Send, on every
  provider.
- **TR-X-4 Work outlives the turn.** Background tasks, subagents and continuations the provider
  starts itself report after the turn settles. *Fix:* route updates by subagent, and don't
  idle-kill a session with pending background work. *Test:* a background `sleep 5; echo`
  appears after the turn ends.
- **TR-X-5 Every terminal path must settle everything.** Completion, Stop, a provider error
  and a process exit must each close open tools, subagents and pending requests. *Test:*
  kill -9 mid-tool leaves no spinning rows or approval cards.
- **TR-X-6 Usage limits look like generic failures.** *Fix:* classify quota and rate-limit errors as
  `usage_limit`, with the reset time when known.
- **TR-X-7 Symlinked workspaces.** On macOS `/tmp` is really `/private/tmp`, and providers that
  compare canonical paths break. *Fix:* canonicalize the cwd. *Test:* run a thread in a
  symlinked folder.
- **TR-X-8 Health probes must stay passive.** A status or model probe must never open a session,
  start MCP servers, run hooks or start a login flow.
- **TR-X-9 Only update a CLI through an installer that provably owns its path.** Nix, pinned and
  read-only installs stay manual.
- **TR-X-10 Honest capabilities.** Never emulate a permission mode by auto-answering. Pass native
  option ids through unchanged. Every request must be declinable.

---

## Claude Code (Agent SDK → `claude`) — 40 traps, PB

Fixture CLI versions run from 2.1.111 to 2.1.326 (`claude_code_version` in `system/init`).
The SDK versions recorded are 0.2.111 and 0.3.276.

### Turn framing, echoes, results

- **TR-CL-1 Turns arrive that nobody prompted.** Background work finishing (a Bash or Monitor
  task, a subagent, ScheduleWakeup) makes the CLI run a wake turn by itself:
  `task_notification` → `system/init` → `result` with `origin.kind:"task-notification"`.
  *Fix:* treat a root frame that arrives with no pending prompt as a wake, and attribute
  its result by `origin`. *Ref:* CA:4874-4884, 5807, 14627. *Ver:* FX
  `claude_background_task_wake` (2.1.281). *Test:* run `sleep 8 && echo X` in the
  background, end the turn, and expect a second init and result shown as an agent-started
  turn.
- **TR-CL-2 You can't always tell which result belongs to your prompt.** Newer CLIs echo
  the prompt `uuid` you send, as `user_message_uuid(s)` and `command_lifecycle`
  (`command_uuid`, `started`/`completed`). Older CLIs send no echo. *Fix:* detect the echo
  mode per process (unknown, acknowledged, early or result_only). Hold root frames until
  the echo arrives. A result whose echoes don't include your uuid belongs to another turn.
  *Ref:* CA:5789-5804, 6330, 14640-14665. *Ver:* there are no echoes before 2.1.252 (the
  hand-ported FX `claude_compact_after_peer_turn_no_echo`). *Test:* send a prompt with an
  explicit uuid. Assert the echo arrives, and that the turn still settles without it.
- **TR-CL-3 A message is acknowledged but never run.** `command_lifecycle completed` arrives
  without `started`, which happens when a uuid already recorded is acknowledged but never
  runs. *Fix:* fail the turn ("acknowledged … but never started"). *Ref:* CA:14667-14685.
  *Test:* resending a used uuid fails instead of hanging.
- **TR-CL-4 API failures arrive as `subtype:"success"`.** The result has `is_error:true`,
  `api_error_status` (401/403/429/529) and synthetic text in `result`. *Fix:* decide status
  from `is_error`, `api_error_status` and `terminal_reason`, never from `subtype`. Show
  Claude's own text on a 403. *Ref:* CA:5697-5725, 14373. *Ver:* FX `claude_result_is_error`
  (2.1.183, a 401). *Test:* with a bad key, the turn shows as failed.
- **TR-CL-5 An interrupt can look like success.** `terminal_reason`
  `aborted_tools`/`aborted_streaming` arrives with `is_error:false`. *Fix:* map those reasons to
  interrupted first. `prompt_too_long`, `rapid_refill_breaker`, `image_error`,
  `model_error` and `blocking_limit` are failures. *Ref:* CA:5680-5709. *Test:* interrupt
  mid-stream and expect status interrupted.
- **TR-CL-6 The CLI's failure placeholder.** A failed request is saved in the transcript as an
  assistant message with `model:"<synthetic>"`. Resume logic needs this marker (TR-CL-15).
  *Ref:* CA:1625-1629.
- **TR-CL-7 Notices are repeated as reply text.** The CLI repeats a local command's stdout, or a
  closing notice, as the turn's `result` text. `/compact` stdout ("Not enough messages to
  compact.") arrives as a synthetic assistant message carrying `local_command_source`.
  *Fix:* drop both. *Ref:* CA:6189, 14217-14232; `0c6c721aea` "Claude threads revert to
  the message after a /compact". *Test:* `/compact` on a fresh session adds no assistant
  bubble.
- **TR-CL-8 Control requests produce stray user frames.** `setModel` and similar calls are
  answered with a replayed (`isReplay`) user frame whose content starts with
  `<local-command-stdout>`, outside any turn. *Fix:* ignore it while idle, and don't treat it
  as a wake. *Ref:* CA:4898-4904. *Test:* `setModel` while idle opens no turn.
- **TR-CL-9 Empty task-notification results.** The CLI appends empty `task-notification`
  success results after a failure, or before a wake's real turn. *Fix:* filter them out.
  *Ref:* CA:5825-5832, 16509.

### Streaming

- **TR-CL-10 Partial text and final snapshots overlap.** With `includePartialMessages:true`,
  text streams per block. Then the SDK sends a snapshot of each completed block with a
  new uuid. Snapshots can repeat, and can contain text that never streamed. *Fix:* key
  blocks by `${message.id}:text:${n}`. Use a snapshot only to correct streamed text, and
  never re-emit a repeat. Count thinking blocks separately. *Ref:* CA:13210-13220;
  `1a5d3737b7` "Claude replies stream paragraph by paragraph again". *Test:* the final text
  equals the concatenated stream, with no duplicate paragraphs.
- **TR-CL-11 Text before a tool call can arrive as thinking.** On newer models, text written
  before a tool call comes back as a thinking block. With the default display, the first
  thinking block may be empty. *Fix:* set `thinking:{type:"adaptive",display:"summarized"}`
  plus `showThinkingSummaries:true`, and treat a second thinking block as text. The system
  prompt tells the model to use `send_to_user` for text the user must read in full. *Ref:*
  CA:2885-2891, 3053-3076; `6ba17d97a1` "show steer replies and progress lines written as
  thinking". *Test:* a progress line written before a tool shows as text.
- **TR-CL-12 Background command output isn't streamed.** The SDK sends no stdout until the
  tool result arrives. Live output exists only in the task files that `task_started` names.
  macOS builds ignore `TMPDIR` and use `/tmp`, and other builds use `os.tmpdir()`, resolved
  against the CLI's cwd. *Fix:* tail those files, skipping ahead without splitting UTF-8
  sequences. *Ref:* `ClaudeTaskOutputTail.ts:7-28, 105-109`; `d1777ea2f4` "stream live
  command output on Linux when TMPDIR is set". *Ver:* older builds omit `is_backgrounded` on
  foreground calls (CA:13694). *Test:* `for i in 1..5; echo $i; sleep 1` shows its lines live.
- **TR-CL-13 A request can hang forever, or legitimately retry for minutes.** A gateway can hold
  the request open, and the CLI never times out. *Fix:* after `system/status requesting`, or
  after the lifecycle `started`, expect stream frames. Judge silence since the latest
  attempt (`message_start` resets the clock), not total time. If the stop isn't
  confirmed, settle anyway. *Ref:* CA:8110-8182, 12988-12998; `943de8fe9d` "a Claude request
  that gets no answer fails after 10 minutes"; `5dea97de40` "turns that keep retrying are no
  longer failed after 10 minutes". *Test:* a fake SDK stream that goes silent after
  `requesting` fails the turn after N minutes.

### Resume, sessions, /clear

- **TR-CL-14 Resuming a session that no longer exists.** `--resume` of a missing session
  prints "No conversation found with session ID:" as a result error and on stderr, then
  exits. *Fix:* remember that the session is gone and start a fresh one with a context
  handoff. Never treat that result as a wake. *Ref:* CA:455, 5816-5822; `629d5083b7`;
  `aadf2c577c`; `de0bc69004`. *Test:* delete the session JSONL, resume, and expect a
  fresh session that keeps the history.
- **TR-CL-15 Resuming an interrupted turn.** Two failures:
  - With an empty resume prompt, the request ends on the cut-off reply. Models without
    prefill reject that, and Claude Code then turns tool search off for the session.
  - If the history ends on a failed request, the CLI re-runs that request itself, then
    runs the resume prompt as a second, phantom turn.

  *Fix:* send "Continue from where you left off." with
  `CLAUDE_CODE_RESUME_INTERRUPTED_TURN=1` and `CLAUDE_CODE_RESUME_REASON=user_resume`, but
  only when the history doesn't end on a `<synthetic>` failure. *Ref:* CA:1674-1676,
  2016-2022; `d915c2bf39`; `7b47a2173d` "a Claude resume runs one turn, not a phantom wake
  after it". *Test:* Stop mid-reply, resume, and expect exactly one turn.
- **TR-CL-16 Where `resumeSessionAt` may point.** After a Stop the transcript ends with
  `[Request interrupted by user]` rows or "The user doesn't want to proceed…" tool results.
  A steer taken mid-turn is stored only as an `isQueuedCommand` attachment, so the CLI
  can't resume at it. *Fix:* walk back past both kinds of row. *Ref:* CA:1631-1690;
  `756baf87ad`. *Test:* Stop a turn that took a steer, then resume it.
- **TR-CL-17 A session id that can be neither resumed nor reused.** A CLI that exits before
  init writes no session. One stopped before saving its first prompt leaves a transcript
  with only metadata, and that id can be neither resumed nor created again. *Fix:* retry
  with a fresh uuid. Only resumed opens may reuse their id. *Ref:* CA:~2573-2585;
  `63e18dffc5`; `d76b2d7660`. *Test:* kill the CLI before init, reopen, and it works.
- **TR-CL-18 The session id changes inside a live process.** `/clear`, or a startup retry,
  starts a new session; the new id arrives in the next `system/init`. *Fix:* re-key all
  per-session state, persist the new id so a reopen resumes it, and reset the context meter.
  Pin `CLAUDE_CODE_TASK_LIST_ID` per thread so the task list survives. *Ref:* CA:2023-2027;
  `53d5d58190`; `86ae1747ad`; `f276ed3af3`. *Test:* `/clear`, restart the sidecar, and the
  thread resumes the post-clear session.
- **TR-CL-19 Usage counts earlier turns twice after resume.** A resumed session's `result`
  usage includes earlier turns. *Fix:* anchor on the last result's totals and diff against
  them. *Ver:* 2.1.280+ restores the totals on resume. Older versions restart them at zero
  per process (FX `claude_idle_resume`, 2.1.111). *Ref:* CA:5877-5886; `2c019f21ec`.
- **TR-CL-20 Someone else writes to the transcript.** A person can `claude --resume` the same
  session in a terminal, and the live process never sees those messages. Claude also
  flushes the JSONL only after streaming, about every 100 ms. *Fix:* before reusing a
  process, tail the JSONL (2 MB, widening to 32 MB; single lines can exceed 100 KB),
  anchored on the last message this process emitted. Replace the process only when the
  file proves messages were missed. *Ref:* CA:1692-1710; `350b05ac3c`.
- **TR-CL-21 Forking renames message uuids.** `forkSession` remaps the uuids it copies. *Fix:*
  read the fork's head with `getSessionMessages` before its first run. For a project that
  moved, find the fork by session id, not by cwd. *Ref:* CA:2649, 18148.

### Steering, interrupt, Stop

- **TR-CL-22 Steers can be held or dropped.** A streamed user message with `priority:"next"`
  waits silently behind a running foreground tool. Stop drops queued steers unread. Claude
  may answer an unread steer as the next native turn, and then the result that ends the
  current turn echoes only the steer's uuid. *Fix:* hold that result until the steer's own
  turn settles. If the steer was dropped, re-send it as the next turn. *Ref:*
  CA:6254-6272, 14450-14460; `e8c4824b70`; `c074aca3ca`. *Test:* steer during `sleep 20`,
  then Stop, and the steer runs next.
- **TR-CL-23 Steers are unread while a long command runs.** `priority:"now"` can abort a reply,
  or a tool that can't be moved to the background. *Fix:* call
  `query.backgroundTasks(toolUseId)` to move the running shell to the background so the
  steer is read. Retry for 15 s: the CLI takes about 3 s to register a shell as movable, so
  an early `false` means "not yet". *Ref:* CA:436-438, 11286-11320, 16818; `efc6af690a`.
  *Test:* steer 1 s into `sleep 30`; the steer is answered before the sleep ends.
- **TR-CL-24 Steers that name a skill wait for the turn to end.** A `/skill` block only
  expands at the start of a turn. *Fix:* decline the steer and run it as the next turn.
  *Ref:* CA:16760-16770.
- **TR-CL-25 Steering during compaction.** A `priority:"next"` steer waits for the compaction,
  then joins the same turn. A compaction aborted by your interrupt reports
  `compact_result:"failed"`. *Fix:* treat the steer as part of the turn, and ignore "failed"
  after your own interrupt. *Ref:* CA:827, 13334; `111c9bdb7a`; `2b65ffb641`.
- **TR-CL-26 Interrupt isn't always acknowledged, and can race teardown.** *Fix:* call
  `interrupt()` with a 10 s limit, then `close()`, then wait 10 s for exit. If the CLI is
  still alive, keep the turn open and offer Force stop. Swallow errors from writing to a
  CLI that is closing, and mark the session closed before calling close. *Ref:* CA:439,
  16695-16720, 16913-16919; `7195b69954`; `d749cfd819`. *Test:* a fake query whose
  interrupt never resolves; Stop settles within 20 s.
- **TR-CL-27 Stopped work shows as failed.** Tools and workflow members that are running at
  Stop are reported as failed, and older versions give no stop reason. *Fix:* use the
  local Stop request time as the evidence. *Ref:* CA:7402; `claudeWorkflowProgress.ts:68,
  146-197`; `7bc474667d`.

### Permissions and dialogs

- **TR-CL-28 `canUseTool` triggers a warning.** `query()` calls `process.emitWarning` when
  `canUseTool` is combined with `bypassPermissions` or with bare `allowedTools`. You still
  need `canUseTool` in every mode for AskUserQuestion and ask rules. *Fix:* suppress that
  warning by its code. *Ref:* CA:1798-1811; `2c2a286ad0`.
- **TR-CL-29 How to answer `canUseTool`.**
  - AskUserQuestion: return `allow` with `updatedInput:{questions,answers}`.
  - Deny with `interrupt:true` to cancel.
  - Decline feedback must say "The user declined this tool call and said: …", or the model
    won't realise it's the user speaking.
  - "Always allow": send `updatedPermissions` from `suggestions`, minus any `setMode` under
    a managed ceiling.
  - ExitPlanMode: T3 captures the plan and denies the call. That leaves Claude in plan
    mode, so call `setPermissionMode(openedMode)` before the next turn.

  *Ref:* CA:5498-5530, 14862-14895, 15659-15670; `365a62aa84`. *Test:* a plan-mode turn,
  then approve the plan; the next turn can edit files.
- **TR-CL-30 Claude withdraws permission requests.** It can withdraw one it no longer needs,
  for example after a PermissionRequest hook answered it. `callbackOptions.signal` aborts.
  *Fix:* close the card. *Ref:* CA:11033; `41588d4520`.
- **TR-CL-31 Pending permissions block prompt echoes.** The SDK holds prompt echoes until a
  permission request is answered, so a UI that waits for the echo (TR-CL-2) deadlocks. *Fix:*
  release held output when a permission or elicitation arrives (except ExitPlanMode).
  *Ref:* CA:14794, 15057.
- **TR-CL-32 The SDK strips permission reasons.** It drops `decision_reason_type` and the
  dangerous-removal discriminator, and `decisionReason` can contain VT escape codes.
  *Fix:* strip the escapes. Tell a bypass refusal from an ask rule by `matchedAskRule`.
  Regex-match the wording of the dangerous-`rm` check, which Claude Code has reworded
  before. *Ref:* CA:5467-5480, 14922-14930; `554be2c617`.
- **TR-CL-33 The permission mode falls back silently.** `auto` can be unavailable for the model,
  or `disableAutoMode` can be set; the first `system/init` then reports `permissionMode:
  "default"`. Bypass mode as root is refused, with the reason only on stderr. *Fix:* read the
  mode from init, and match the root refusal on stderr. *Ref:* CA:452, 6334;
  `598298cc3c`; `fd63914c77`. *Ver:* FX `claude_auto_mode_unavailable` (2.1.322). *Test:*
  ask for `auto` on a model without it; the UI shows the mode that actually took effect.
- **TR-CL-34 MCP elicitations.** Returning `null` means "answered out of band", and the server
  keeps waiting. The CLI drops `_meta.persist`. *Fix:* never return null. Keep session grants
  on the client. Reply `cancel`, not `decline`, when no UI was shown. *Ref:* CA:5569-5575,
  15168-15174; `4aead9e6d9`.

### MCP injection (matters for the `iron` server)

- **TR-CL-35 Registering MCP servers.** T3 strips `mcpServers` from the `query()` options and
  registers them with `query.setMcpServers()` after `initializationResult()`. That keeps
  tokens off argv and out of the inherited environment.
  - Deadlines: the SDK has no deadline on control requests, and the CLI waits up to 30 s per
    server, so allow 90 s for registration. Boot itself is unbounded (about a minute on a
    loaded host), so allow 5 min.
  - On a registration timeout, reopen once with a fresh session id. If it times out again,
    reopen with only your own server: Claude says nothing while it retries a server, so you
    can't tell which one hung.

  *Ref:* CA:422-424, 2156-2205; `0072f66ec1`; `86e2cb21c9`; `dd711edf82` "turns start
  without an MCP server that never finishes connecting". *Test:* a user MCP server that
  never answers; the turn still starts with `iron` tools.
- **TR-CL-36 A resumed session's first request beats MCP connection.** Claude Code then tells
  the model the servers disconnected. *Fix:* on resume, set `MCP_CONNECTION_NONBLOCKING=0`
  unless the user set it. *Ref:* CA:2754-2777; `9e716b694a`. *Test:* resume, and the first
  turn can call `iron_help`.
- **TR-CL-37 MCP defaults.**
  - The MCP tool timeout defaults to 60 s. Set `timeout` on the HTTP server config for
    tools that block, such as `ask_user` (T3 uses 65 min, CA:3263-3298).
  - `mcp__a__b__tool` routes to server `a` even when a server named `a__b` exists, so avoid
    server names that are prefixes of each other (CA:1278).
  - `ENABLE_TOOL_SEARCH=auto` sends every MCP schema in full while they fit, which costs about
    10× in cache writes on 1M-token models. Force `"true"` through settings `env`, which
    beats the process env (CA:2781-2790, 2939; `24c80f34a1`).

  *Test:* `ask_user` left open for 2 min doesn't time out.

### Process, environment, launch

- **TR-CL-38 Environment leaks from a parent Claude session.** If the sidecar runs under Claude
  Code (as it will in dev), the `claude` it spawns joins that session.
  - Delete `CLAUDECODE`, `CLAUDE_CODE_SESSION_ID`, `CLAUDE_CODE_MESSAGING_SOCKET`/`TOKEN`,
    `CLAUDE_EFFORT`, `CLAUDE_PID`, `CLAUDE_AGENT_SDK_VERSION` and `ELECTRON_RUN_AS_NODE`.
  - Set `CLAUDE_CODE_ENTRYPOINT` in the process env; the CLI ignores it in settings `env`.
  - Use `CLAUDE_CONFIG_DIR`, never `HOME`, for a second config home: changing `HOME` hides
    the macOS Keychain login.
  - The SDK's `getSessionMessages` and `forkSession` read `CLAUDE_CONFIG_DIR` from
    `process.env`, so T3 runs them in a worker process.

  *Ref:* `prov/Drivers/ClaudeHome.ts:47-80`; CA:1737; `47f2c8d29e` "threads no longer join
  the Claude session that launched T3"; `6016aac5c2`. *Test:* launch the sidecar from
  inside Claude Code, and a thread gets its own session id.
- **TR-CL-39 Process lifetime.** Several things go wrong:
  - The CLI keeps working after its pipes close.
  - Node can report "exit" before it has read stderr.
  - A chatty stderr can fill its pipe and block the CLI.
  - MCP grandchildren and `setsid` jobs outlive the CLI.
  - On Linux, the SDK's own spawn forks the whole server and uses the workspace as cwd, so a
    hung mount freezes it.

  *Fix:* a custom `spawnClaudeCodeProcess` with its own process group, a watcher that kills
  the group when the pipe closes, stderr always drained, and tracking by pid and start time
  of jobs that left the group. The SDK's exit Error appends the stderr tail to `message`.
  *Ref:* CA:458-520, 1194, 1886; `prov/ClaudeProvider.ts:243-246`; `34337ac3bb`;
  `fdd54b942d`; `0fa3c08405`. *Test:* quit the sidecar during a `sleep 999` tool, and no
  `claude` or `sleep` survives.
- **TR-CL-40 Launch options.**
  - The SDK's `appendSystemPrompt` overwrites the CLI's `--append-system-prompt`, and
    `settings` replaces `--settings`; merge each pair yourself.
  - `--plugin-dir` and `--add-dir` repeat; keep every value.
  - A bare alias like `opus` is expanded; pin it with `ANTHROPIC_DEFAULT_<ALIAS>_MODEL`.
  - A `[1m]` suffix is stripped before sending, so usage reports under the base id.
  - A CLI that is too old fails with "API Error: 400 Claude Code X does not support this
    model; version Y or newer is required"; parse Y for the setup UI.
  - `getSettings` exists at runtime but is missing from the `Query` type, and older CLIs
    reject it.

  *Ref:* CA:2963-3030, 5875; `prov/ClaudeProvider.ts:305, 344`; `8c51e4ea7c`; `8d94203c17`;
  `765cb86dc1`.

**Aside: background state that lives only in the process.** CronCreate, `/loop` and
ScheduleWakeup jobs exist only inside the CLI process, so an idle-reaper that kills it
loses them. Each Stop hook reports the full job list. An empty `background_tasks_changed`
can arrive before a `task_notification`. There is no initial roster when a session opens.
A subagent result consumed before the launching turn ends may produce no wake turn at all.
*Ref:* CA:425-427, 7360, 8692; `46f54961db`; `926a41f7f0`; `4b1426f5ec`.

---

## Codex (`codex app-server`) — 36 traps, PB

Most fixtures were recorded on 0.156.1 (25 of 28), plus one each on 0.120.0,
0.124.0-alpha.3 and 0.157.0. The commits span 2026-08 to 2026-12.

### Transport and process

- **TR-CX-1 Non-JSON lines on stdout.** Launchers and shims print warnings to stdout, and one
  such line can kill the connection. *Fix:* skip lines that can't be parsed or routed, and
  fail only after 100 in a row. *Ref:* CP:23, 411; `194c4ca3c9` "a stray stdout line no longer
  kills the shared app-server connection". *Test:* inject `warning: foo\n` mid-stream; later
  frames still route.
- **TR-CX-2 Line buffering goes quadratic.** Large item and aggregated-output frames arrive in
  many chunks. *Fix:* keep the fragments in an array and scan each chunk once. *Ref:*
  `702a6ade3c`. *Test:* one 50 MB line in 4 KB chunks parses within a time bound.
- **TR-CX-3 One message can be unbounded.** *Fix:* cap a line at 128 MiB counted in UTF-8 bytes,
  and hold back split UTF-8 sequences. *Ref:* CP:21; `e859e318a0`.
- **TR-CX-4 stdout ends before the exit status.** A crash then reads as "stream closed". Pipes
  can also close while the process lives on. *Fix:* wait briefly for the exit code, then
  fall back. Never leave pending requests hanging on that wait. *Ref:* CP:234; `7769d709ce`;
  `240fc6975b`. *Test:* kill -9 the child mid-request; the error carries the exit info.
- **TR-CX-5 Exit before `initialize`.** The first write fails with EPIPE. *Fix:* map EPIPE to the
  process's exit report. *Ref:* CP:551.
- **TR-CX-6 A failed write leaves pending requests hanging.** *Fix:* a writer failure ends the
  protocol and fails every pending request. *Ref:* `34cfd24849`.
- **TR-CX-7 app-server hangs.** *Fix:* a 30 s deadline on `initialize` and 2 min on setup and
  `turn/start`. On timeout, retire the process and respawn on the next turn. Never retry the
  unanswered request, because Codex may have acted on it. *Ref:* CX:374, 677; `f3b43efd9a`;
  `b23f1e8af9`.
- **TR-CX-8 Ignores SIGTERM.** *Fix:* SIGKILL 2 s after SIGTERM. *Ref:* CX:2036; `a8ccf14d06`.
- **TR-CX-9 Background processes outlive the server.** Exec sessions, background terminals,
  subagents and daemons live in app-server's process tree. *Fix:* reap the process group
  after the server terminates. *Ref:* CX:2265, 9487; `8e77ecedef`.
- **TR-CX-10 The useful stderr line is buried.** It sits before Rust's `note: run with
  RUST_BACKTRACE=1` and before a wrapper's exit summary. *Fix:* keep a stderr tail and pick out
  the real failure line. *Ref:* CC:315; `2ce31853d6`; `c92d75e486`.

### Handshake and schema drift

- **TR-CX-11 A second `initialize` returns -32600 "Already initialized".** An interruption can
  leave the server initialized before your flag is set. *Fix:* serialize `initialize`, and
  treat that exact error as success. *Ref:* CX:2535, 2554.
- **TR-CX-12 `initialize` settings.** Send `experimentalApi:true` and
  `optOutNotificationMethods:["turn/diff/updated"]` (it's noisy). Read the codex version from
  `userAgent` (`…/0.156.1 …`) and gate features on it. *Ref:* CX:377, 2578. *Test:* parse the
  version from FX `simple`'s userAgent.
- **TR-CX-13 Schema drift drops terminal events.** Newer Codex sends enum values the pinned
  schema lacks:
  - `codexErrorInfo` codes such as `modelNotFound`
  - hook events such as `preModelRequest`
  - plan slugs
  - an image `fileId` with no `result`
  - the `partial_answer` phase

  A closed enum fails the whole notification, so `turn/completed` is lost and the turn stays
  "running" forever. *Fix:* generate open enums and optional fields, and warn once per
  (method, issue). *Ref:* CG:168-211; CC:157; `997e3f37f7`; `6f108e8556`; `5f85768394`;
  `87b36c77fb`; `f925d63942` (0.150 multi-agent values). *Test:* an unknown `codexErrorInfo`
  on `turn/completed` still ends the turn.
- **TR-CX-14 Requests and fields missing from the published schema.** The schema lacks
  `thread/settings/update`, `thread/backgroundTerminals/list` and `thread/sample`, and the
  `turn/start` fields `collaborationMode`, `additionalContext` and `cyberAccessProgram`.
  *Fix:* hand-patch the schema or send raw requests. *Ref:* CC:89; `ea6d3fc30f`.

### Server requests (approvals, elicitations)

- **TR-CX-15 Codex waits forever for every server request.** *Fix:* a handler that crashes still
  replies with a JSON-RPC internal error. Cap in-flight handlers. *Ref:* CP:353; `252b2c77b3`.
- **TR-CX-16 Codex resolves pending approvals itself.** When their turn ends or stops, it sends
  `serverRequest/resolved`. Release the handler and close the card on it, or slots leak and
  approvals stop appearing. *Ref:* CP:396; `13c7de296c`. *Test:* request an approval,
  interrupt, and the card clears.
- **TR-CX-17 Awaiting an RPC inside a notification handler deadlocks.** With a single reader,
  the response sits behind the handler that is waiting for it. *Fix:* fork the request off
  the reader. *Ref:* CX:3933, 8305; `6919aa4cf1`.
- **TR-CX-18 Full access is not `approvalPolicy:"never"`.** `never` auto-rejects browser, app and
  MCP access prompts (including `iron` elicitations) before the client sees them. *Fix:*
  send `granular{mcp_elicitations:true, others false}` with `sandboxPolicy:dangerFullAccess`.
  Under granular, Codex still asks before commands it deems dangerous, so auto-accept command
  approvals in full access, except network-policy asks. *Ref:* CX:935, 6995; `f29c824614`;
  `96290af4e0`. *Test:* in full access, an `iron` elicitation reaches the UI.
- **TR-CX-19 `acceptForSession` covers only that exact command or patch.** *Fix:* keep a per-thread
  set of approved kinds yourself. *Ref:* CX:2753; `39aeaf404a`.
- **TR-CX-20 Declining a URL-mode MCP elicitation persists.** Codex's browser plugin saves a
  `decline` as a thread-wide site denial. *Fix:* send `cancel` unless the user explicitly
  refused. *Ref:* `prov/CodexMcpElicitation.ts:188`.
- **TR-CX-21 Permission requests mix old and new path lists.** A path can appear in both the
  legacy `read`/`write` lists and in `entries`. Globs and special paths appear only in
  `entries`. *Fix:* dedupe the two, and classify from both. *Ref:* CX:308, 799; `5927111c60`.

### Turn lifecycle, streaming, interrupt, steer

- **TR-CX-22 Notifications can beat the RPC response.** `thread/started`,
  `mcpServer/startupStatus` and `thread/settings/updated` arrive before the `turn/start`
  response, and so can `turn/completed`. *Fix:* register the pending turn before sending.
  Accept a late `turn/started` for an interrupted `turn/start`. *Ref:* CX:8857, 9048;
  `8b306d5d8f`; `740de0e642`; FX `simple`.
- **TR-CX-23 Early Stop drops the prompt.** `turn/start` is acknowledged before the user message
  is recorded. A turn that ends `interrupted` with no `userMessage` item lost the prompt.
  *Fix:* resubmit it. *Ref:* CX:8574; `1d015a3794`. *Test:* Stop 1 ms after Send, and the
  prompt still shows in history.
- **TR-CX-24 The interrupt ack is not the end of the turn.** The `turn/interrupt` response comes
  before `turn/completed`, and interrupting a turn that already ended returns an error. *Fix:*
  wait for `turn/completed`, and offer Force stop after 10 s. *Ref:* CX:207, 2885, 10778;
  FX `turn_interrupt`.
- **TR-CX-25 Interrupt leaves commands running.** Unified-exec commands survive
  `turn/interrupt`. *Fix:* call `thread/backgroundTerminals/terminate` for each process.
  *Ref:* CX:10796; FX `turn_interrupt_mid_tool`.
- **TR-CX-26 Items never get `item/completed`.** This happens to commands in interrupted or
  failed turns. A command whose shell exited can lack it even in a normal turn
  (openai/codex#53488). Failed compaction never completes its item. Exec cells killed by
  `functions.wait` strand MCP and dynamic tools. *Fix:* at turn end, close everything still
  open. Use `thread/backgroundTerminals/list` to tell live commands from dead ones. *Ref:*
  CX:3527, 3650, 3723, 8067; `fdce61c022`; `ccae51a814`; `52074e9258`; `6525dae995`.
- **TR-CX-27 Steering.** Register the steer before sending `turn/steer`, with
  `clientUserMessageId` and `expectedTurnId`; Codex can record it before it answers.
  - Stop can drop a steer that was already acknowledged. Delivery is proven only by a
    `userMessage` item whose `clientId` echoes the id, and both `item/started` and
    `item/completed` report it.
  - `turn/steer` carries no settings. A model, tier or effort change needs
    `thread/settings/update`.

  *Ver:* restart steer receipts need ≥0.166. *Ref:* CX:2583, 9445, 9890;
  `CodexSteerReceipts.ts`; `95b847df76`. *Test:* replay FX `message_steering`.
- **TR-CX-28 A lone surrogate in input.** Codex rejects that `turn/start` and never answers.
  *Fix:* truncate on code points, and strip lone surrogates. *Ref:* CX:619. *Test:* send
  `"a\uD800b"`, and the turn starts or fails, but doesn't hang.
- **TR-CX-29 A retry re-streams the answer.** `error` with `willRetry` means the in-flight final
  answer is withdrawn, then re-streamed under a new item id. Non-OpenAI models leave
  `phase` null, so treat only a tagged `final_answer` as a retry candidate. *Ref:*
  CX:6256-6300, 6931; `c385c9f189`; `f0471c8639`; `e8b0bb2408`. *Test:* a retry transcript
  renders one reply.
- **TR-CX-30 A retry that never resumes.** A recovered retry resumes output within about 75 s.
  The retry count disappears once Codex is waiting on the network. *Fix:* a watchdog fails
  the turn. *Ref:* CX:6291, 7948; `362ac8d6d5`.
- **TR-CX-31 How turns end in error.**
  - An overloaded turn can end without retry advice. Continue with an empty-input
    `turn/start`, not a resent message (CX:8398).
  - 0.164 reports an exhausted stream error as `other` (CX:7553).
  - Generic turn errors wrap structured service failures (CX:1535).
  - A late "no active upstream websocket for response.interrupt" (HTTP 400) surfaces on the
    next request, after the steer was recorded (CX:1443; `dd6b97ae2f`).
  - A first-request 429 can arrive before any rate-limit snapshot; call
    `account/rateLimits/read` (CX:5953).

### Threads: resume, fork, rollback, unload

- **TR-CX-32 Settings across loads.**
  - `thread/resume` discards the requested effort; send effort on `turn/start`
    (CX:321; `669aa32e0d`).
  - A resume applies new settings without sending `thread/settings/updated` (`34e99851eb`).
  - Without an explicit effort, Codex falls back to `config.toml`, which may name an effort
    the model rejects (CX:1015).
  - Some providers (Bedrock) reject `summary:"detailed"`; send the user's setting or `auto`
    (CX:1107; `12b29eb71d`).
- **TR-CX-33 Loading, locks and unloading.**
  - A thread loaded by any app-server sharing `CODEX_HOME` holds a writer lock. Iron's
    app-server and the user's terminal Codex share `~/.codex`. Another loader gets -32600
    "already has an active writer"; never fall back to a fresh thread (CX:501;
    `a445272c78`).
  - A thread archived elsewhere needs `thread/unarchive`, then retry (CX:8777;
    `44bd4c9caf`).
  - A thread still unloading after `thread/unsubscribe` can't be resumed until
    `thread/closed` arrives (CX:8836).
  - "no rollout found" is recoverable (`51c6daa3bd`).
  - Launch with `-c thread_unload_delay_secs=0`, but strict config rejects that key before
    0.154 (`prov/codexLaunchArgs.ts:21`; `c642c4b57d`).
  - Codex unloads idle threads by itself, and MCP calls against an unloaded thread fail
    until resume (CX:9336).
  - Resume and fork with `excludeTurns:true` (`b125e89768`).

  *Test:* open the same thread in a terminal `codex resume`, and Iron reports the lock
  instead of forking.
- **TR-CX-34 Rollback and fork.**
  - `thread/revert` needs the thread loaded in this app-server.
  - Revert by kept turn id, not by count, so a retry doesn't rewind extra turns
    (`prov/CodexThreadRevert.ts:50`; `fd9b7e83ec`).
  - `thread/fork`'s `lastTurnId` is inclusive (CX:1339).
  - Threads with legacy history can't be reverted on 0.156 (CX:10846).
  - `thread/reverted` can arrive after the next `turn/start` (FX `thread_rollback`).
- **TR-CX-35 Compaction and `additionalContext`** (Iron's instruction channel per the spec).
  - Before 0.171, compaction drops client developer messages, and `additionalContext` is
    re-sent only when it changes. Re-inject it with `thread/inject_items` after
    `turn/completed`; injecting mid-turn makes the turn sample again.
  - From 0.171, compaction keeps it, so re-injecting duplicates it.
  - Values over about 1,000 tokens (about 4,000 UTF-8 bytes) are truncated silently.

  *Ref:* CX:2488; `prov/CodexDeveloperInstructions.ts:11`; `e66a0063aa`; `8b21cbdf1e`.
  *Test:* assert Iron's instructions are under 4 KB.

### Per-thread MCP injection and config

- **TR-CX-36 MCP via `thread/start` config overrides.**
  - Override keys split on every dot, so a server name with a dot can't be addressed (use
    `iron`, CX:1870).
  - Override only `mcp_servers.<name>` keys, so the user's servers survive (`89081d046c`).
  - Set `tool_timeout_sec` above your longest blocking tool; T3 uses 65 min (CX:1845).
  - `mcp_optional_startup_grace_ms` defaults to 1 s, which silently leaves slow servers'
    tools out of the first request; T3 sets 10 s (CX:1829; `90ca6a7758`).
  - Overrides persist across an in-place `thread/resume`. Once one names a stdio server the
    config no longer defines, every turn fails until a full unload and reload (CX:2735;
    `452d8f0dfd`).
  - A partial entry for an undefined server fails the thread (CX:1954).
  - Per-thread values for tools go in `shell_environment_policy.set.*` and
    `mcp_servers.<n>.env`, not the process env, because one app-server serves many threads
    (CX:1937).
  - `mcpServer/startupStatus` arrives at thread start, before any turn exists (CX:2667).
  - Smaller points:
    - `update_plan` became opt-in in 0.152 (`tools.update_plan.enabled`).
    - Send images by path, not base64 (`3fd21df62d`).
    - A literal `~` in `CODEX_HOME` is rejected (`prov/CodexProvider.ts:634`).
    - `--enable` flags can apply after `-c` overrides (`prov/codexLaunchArgs.ts:79`).
    - `model/rerouted` changes the model for one turn only (FX `codex_model_reroute`,
      reason `highRiskCyberActivity`).

  *Test:* an `iron` tool that blocks for 2 min returns, and `iron` tools are in turn 1.

**Usage accounting.** `inputTokens` includes cache reads and writes. A resumed thread can
seed its baseline from a finished turn, so a lower total means stale, not reset. A replayed
first request is not a new request. *Ref:* `prov/CodexTurnTokenUsage.ts:171`; `0d98658146`;
`b8851fbc82`.

---

## ACP, generic (any agent over `@agentclientprotocol/sdk`) — 29 traps, PB

T3's policy (03_providers.md) is to follow the ACP spec strictly for generic agents. It
gives dedicated "flavors" only to first-party drivers. Iron should keep a small per-agent
quirk table, not one adapter with dozens of flags.

- **TR-ACP-1 Kotlin agents ignore large request ids.** The Kotlin ACP SDK decodes ids as `Int`.
  *Fix:* keep ids inside int32 (T3 starts typed ids at 2^30). *Ref:* AP:322-326;
  `fbe670c66a`. *Test:* every outgoing id is ≤ 2^31-1.
- **TR-ACP-2 A notification sent with an `id` is dropped silently.** Grok parses it as a
  malformed request. *Fix:* encode `session/cancel` without `id`. *Ref:* AP:1096. *Test:* a
  wire snapshot of a cancel has no `id` key.
- **TR-ACP-3 A blank stdout line ended the session.** *Fix:* skip whitespace-only lines. *Ref:*
  AP:223-224, 250; `db0ae7b6e1`. *Test:* feed `"\n\n{…}\n"`.
- **TR-ACP-4 A final message with no trailing newline was lost.** *Fix:* flush the buffer at EOF,
  but tolerate a truncated last line, because the exit status explains it better. *Ref:*
  AP:250-258; `6d80df55bb`.
- **TR-ACP-5 One schema-invalid `session/update` killed the session.** For example, a
  `usage_update` with only `cost`. *Fix:* drop notifications that don't decode, warn once per
  distinct failure, and keep reading. Malformed JSON stays fatal. *Ref:* AP:684-685;
  `559c4b1f21`; FX `malformed_session_update`. *Test:* replay that fixture; "malformed update
  fixture ok" still arrives.
- **TR-ACP-6 stdout closes before the exit, or a write hits EPIPE first.** *Fix:* wait 250 ms
  (real clock) for the exit status, and report that instead. *Ref:* AP:584-590; `82503ccf2e`;
  `8e5ae19e07`. *Test:* a mock closes stdout, then exits 3, and the error names code 3.
- **TR-ACP-7 An agent that never answers `initialize`.** *Fix:* a 90 s startup timeout. Grok
  1.0.52 takes 9–14 s from `$HOME`, so 8 s was too short. *Ref:* RT:94-95; `2f19cec079`;
  `c632d7e96b`.
- **TR-ACP-8 `protocolVersion` doesn't say which response shape you'll get.** agy reports 2 but
  sends the v1 `agentInfo`/`agentCapabilities` shape. *Fix:* detect v1 or v2 from the shape.
  *Ref:* AC:1145-1147; `packages/effect-acp/test/fixtures/antigravity-initialize.json`.
  *Test:* decode that fixture.
- **TR-ACP-9 A cancel sent before its prompt is dropped.** *Fix:* `session/cancel` waits until the
  prompt is actually on the wire (≤15 s), and holds the dispatch lock so the next prompt
  can't overtake it. *Ref:* RT:2681-2682, 3024-3025; `5f29d87c9b`. *Test:* Stop 1 ms after
  Send; the wire order is prompt, then cancel.
- **TR-ACP-10 Tool statuses outside the spec.** Agents send `"cancelled"` and camelCase
  `"inProgress"`, and fail running tools with "cancelled" text on Stop. *Fix:* map those
  statuses to failed and in_progress, and show failures after a Stop as "interrupted".
  *Ref:* RM:506-536; AD:1957-1960; `076aacca16`.
- **TR-ACP-11 A `stopReason:"cancelled"` you didn't ask for, then exit.** A dying agent answers
  its prompt with cancelled just before it exits. *Fix:* wait 3 s for the exit, then fail the
  turn. The client must close a cancelled turn's open tools itself. *Ref:* AD:183;
  `40c1c3c85d`.
- **TR-ACP-12 `refusal` and `max_tokens` showed as success.** *Fix:* show them as failure or a
  notice. *Ref:* `0351dbb092`.
- **TR-ACP-13 v2 reports a failed prompt through `state_update` idle with `error`/`stopReason`,**
  not as a JSON-RPC error. The agent lives on. *Ref:* AD:12383; `5a969c17e7`.
- **TR-ACP-14 A prompt cancelled before it was inserted is rejected with -32800.** *Fix:* treat it
  as stopped, not as an error. *Ref:* AD:12540.
- **TR-ACP-15 v2 echoes the user prompt as `user_message` without a messageId.** *Fix:* match the
  first full echo by content and swallow it. *Ref:* AD:8614; `3f75a0e005`. *Test:* no
  duplicate user bubble.
- **TR-ACP-16 messageId quirks.** The first chunk may lack a messageId while later ones have it;
  keep one identity. Compare ids exactly, without trimming. *Ref:* AD:4827; `edd6fc3489`.
- **TR-ACP-17 Merging tool-call updates.**
  - Agents resend whole calls while streaming arguments.
  - A later empty `rawInput:{}` keeps the previous input, and a non-empty one replaces it.
  - v2 `null` clears a field, while v1 null `name` means unchanged.
  - Output is cumulative, so bound it.
  - A root `content` replacement replaces streamed output.

  *Ref:* AD:2768; AC:561; RM:656, 865; `ed5afae179`; `15cf8b122c`. *Test:* a unit test of the
  merge table.
- **TR-ACP-18 Permission answers.** Return `optionId` byte for byte. Some agents offer only
  `allow_once`; "Always" must then fall back to it, because answering cancelled kills the
  turn. *Ref:* AD:1989; `ea4e7c1a60`; `21e4f980ca`.
- **TR-ACP-19 `session/load` may never reply (Grok), or may reject prompts with -32002 until it
  does.** *Fix:* wait for the load reply (90 s). Adopt a late reply only if no mode or config
  write happened in between. *Ref:* RT:93-96, 123, 1347-1362, 2101-2106; `834eb51301`;
  `5f8ab374af`; `52b04b947e`.
- **TR-ACP-20 Load replays history.** Replayed tool calls feed history only, never live turn
  state. Agents re-advertise commands after load (omp only after the reply, so wait about
  2 s before `/compact`). Qoder and OpenCode advertise commands seconds after `session/new`.
  *Ref:* AD:186; `0c921e1fdf`; `6d6ca60907`; `dc04f35af7`. *Test:* replayed `tool_call`s open
  no live turn.
- **TR-ACP-21 Late updates from the last prompt land in the next turn.** Kiro's context usage and
  Kimi's usage both arrive after the turn settles. *Fix:* only a start marker opens a turn,
  and usage after settle belongs to the last turn. *Ref:* AD:3790, 9573-9575; `baf7e5b15a`;
  `2ea1c51f18`.
- **TR-ACP-22 MCP injection.** An agent that doesn't advertise `mcpCapabilities.http` rejects the
  whole `session/new` over a single http entry, so send stdio only to it (Iron needs a
  stdio relay, as the spec's NA-6 says). codex-acp 1.2.0 and pi-acp accept HTTP servers but
  drop them silently. *Ref:* RT:2430-2433; AD:1405. *Test:* no http entry unless advertised.
- **TR-ACP-23 Roots must be re-sent on every new, load, resume and fork.** Leaving out
  `additionalDirectories` clears the agent's stored roots. *Ref:* RT:149.
- **TR-ACP-24 v1 agents send `notice` and compaction updates only if the client advertises
  `session.notices`/`session.compaction`.** *Ref:* RT:1933-1934.
- **TR-ACP-25 Modes vs config options.**
  - The mode is the `category:"mode"` config option.
  - v1 agents that advertise only `modes` (gemini-cli) need `session/set_mode`, which v2
    removed.
  - Some agents duplicate modes in config options.
  - Copilot uses URL mode ids.
  - `description:null` must be accepted.

  *Ref:* RT:3031-3033; AD:1976; `27ab45593f`.
- **TR-ACP-26 Models.** Older v1 agents use the unstable `models`/`session/set_model`. Custom
  ids are sent as unlisted config values, and the agent validates them. A failed partial
  switch leaves the agent's config half-changed, so reapply it. *Ref:*
  `packages/effect-acp/src/compat.ts:451`; `19a67ef521`; `f0a47b3172`.
- **TR-ACP-27 Busy agents reject prompts.** oh-my-pi ends a turn while background work runs,
  then rejects prompts with "Agent is already processing…". *Fix:* resend every 1 s,
  checking each time for Stop or a steer. *Ref:* AD:191-197; `68a564ef69`.
- **TR-ACP-28 Client terminals** (if Iron grants `terminal`).
  - Truncate output from the beginning, on a UTF-8 boundary.
  - A background child can hold the pipes open, so `wait_for_exit` must not wait for EOF.
  - Force-kill commands that ignore TERM.
  - Agents send bash source; on Windows run it with Git Bash.
  - Strip your own credentials from the environment.
  - Grant `terminal/create` only after an approved `execute` permission.

  *Ref:* `packages/provider-acp/src/server/clientTerminals.ts:60-67, 263, 310-311, 344`;
  `9786b82b09`; `c4fa4629eb`; `26f0a62f73`; `fe1f1a5732`. *Test:* `sleep 999 &` in a terminal,
  and `wait_for_exit` returns.
- **TR-ACP-29 Copilot holds `session/prompt` open while an attached async shell runs.** This is
  github/copilot-cli#5293. *Fix:* settle on idle state, not on the RPC. *Ref:* `7903b487ba`.

---

## Antigravity (`agy acp`) — 28 traps, PB

- **TR-AG-1 Version gates.**
  - 1.5.1+ serves every model to any ACP client; older versions allowlist editors' clientInfo.
  - 1.5.0+ treats a second `session/prompt` mid-turn as a steer; 1.4 queues it.
  - 1.5.26+ lazy-loads client MCP through `call_mcp_tool` unless
    `_meta.antigravity.eagerMcpServers` names the server.
  - 1.5.30+ expands `~` in skills.json.

  T3 refuses versions below 1.5 and 1.5.0 itself, and recommends 1.5.22+. *Ref:* GS:83-90;
  `5e37e6db56`; `90a86d5cb1`; `e305ce735b`. *Test:* gate on `agentInfo.version`.
- **TR-AG-2 The version string isn't semver** (`"agy_acp_server_1.1.1"`). *Test:* the parser
  handles the prefix (initialize fixture).
- **TR-AG-3 Authentication.** Call `authenticate` eagerly with the configured method. agy accepts
  methods it doesn't list, and picks its credential source from the method:
  `oauth-personal`, `oauth-business`, `gemini-api-key` or `agent-platform`. When signed
  out it returns -32000, or -32603 "No browser is available here…". *Ref:* RT:146, 2558;
  GU:166-175.
- **TR-AG-4 The sign-in URL can appear on stdout, inside the JSON-RPC stream.** The line reads
  "Open the following link to authenticate the ACP server: <url>". *Fix:* filter it out
  before parsing NDJSON. A 16 KiB URL can also arrive on stderr, so cap stderr chunks at
  32 KiB. *Ref:* GU:27-28, 685-724; RT:99; `eb334ca574`. *Test:* inject that line, and the
  parser survives and the URL reaches the UI.
- **TR-AG-5 Environment.**
  - Set `AGY_CLI_DISABLE_AUTO_UPDATE="true"`; `"1"` doesn't work, and agy self-updates in
    place.
  - 1.5 ignores `AGY_ACP_FORCE_FILE_STORAGE` and shares one keyring entry across profiles
    unless `SSH_CONNECTION` is set.
  - `GOOGLE_API_KEY` overrides the GCP project pair.
  - `GEMINI_HOME` selects the profile.

  *Ref:* GU:211-233; `4da8d19d08`; `d1822be5a9`.
- **TR-AG-6 MCP capability lie.** 1.5.22 advertises no `mcpCapabilities` but accepts HTTP MCP.
  *Fix:* a per-agent override that sends http anyway. *Ref:* GS:172; `bb7885f76d`.
- **TR-AG-7 MCP tools and results.**
  - The tool list is frozen per turn.
  - Inline MCP results are capped at about 10 KB, and agy replaces results with summaries,
    even on repeats.
  - agy adds a `toolSummary` argument to calls.

  *Fix:* proxy optional tools through `tool_search`/`tool_call`, and cache full results on
  the server. *Ref:* GA:301; GP:719-722; AD:7244; `bddcfb717c`; `4ab87289ac`. *Test:* a 30 KB
  `iron_run` result is still retrievable. `iron_capture` images must fit too.
- **TR-AG-8 The Go MCP client drops the connection on a 400 to `notifications/roots/list_changed`.**
  *Fix:* the MCP server must return 2xx for unknown notifications. *Ref:* `6c0698c0af`. *Test:*
  POST that notification to Iron's `/mcp`.
- **TR-AG-9 Gemini models reject MCP tool schemas with non-string `enum` values.** *Ref:*
  `apps/server/src/mcp/advertisedJsonSchema.ts:34`; `9504f65989`. *Test:* lint `iron` tool
  schemas for string-only enums (this applies to Gemini CLI too).
- **TR-AG-10 Client fs.**
  - Advertising `fs.writeTextFile` makes agy switch from diffs to whole-file
    `client_edit_file`; leave it and `terminal` false.
  - `fs/read_text_file` paths may be relative to the cwd, and binary reads must return an
    error.
  - A read can arrive before its tool_call.
  - agy never completes a subagent's `client_view_file`, and then fails every open call with
    the next unrelated error; mark served reads complete yourself.

  *Ref:* GS:183-188; GP:619-640; `fd5bae05e5`; `f8df431165`; `c1876b57c9`.
- **TR-AG-11 Modes.** The CLI rejects `yolo` and `auto_edit` (only the managed runtime has them),
  and sessions without native Auto reject `auto`. *Fix:* stay in `default` and answer
  permissions from client policy. In Auto, agy has already reviewed the request, so ask
  rather than auto-approve. *Ref:* GS:232-245, 302; `51675e0473`; `b6bd84d121`. Note: this
  conflicts with the spec's "never emulate a mode". Iron must decide whether full access on
  agy auto-answers.
- **TR-AG-12 `ask_question` arrives as `session/request_permission`** with a `toolCallId` starting
  `interaction_`. Choices are `qN`, free text is `qN_other`, and indices are 1-based
  strings. Keys sort lexically (q1, q10, q2), so sort them numerically. *Ref:* GP:88-92,
  297-300; `05bd8e5cc0`. *Test:* a 10-question form keeps its order.
- **TR-AG-13 Tool titles are the only identity.** Titles look like `Running <tool>`,
  `Run <tool>?`, `Run mcp_<server>_<tool>` (1.5.8+) and `MCP Tool <tool>`. `rawInput` names
  the server and tool only for `call_mcp_tool`. *Ref:* GS:249-262; RM:1148; `d00aaac85f`.
- **TR-AG-14 `run_command` reports `completed` with a non-zero exit code.** Read `exit_code`.
  *Ref:* GP:1149; `a358da8dd4`.
- **TR-AG-15 No ACP `plan` updates.** The checklist comes only as `update_steps` tool calls.
  *Ref:* GP:875-877; `e6b4825800`.
- **TR-AG-16 Edits arrive as bare old/new snippets.** `StartLine` is only where to start
  searching. Arguments come in PascalCase or snake_case. *Ref:*
  `apps/server/src/provider/acp/AntigravityEditLocation.ts:42-57, 127-130`.
- **TR-AG-17 Upstream API errors look like success.** A 429, 502, 404 or quota error arrives as
  a chat message plus `end_turn`. Only `QUOTA_EXHAUSTED` maps to `refusal`. A 404 before any
  answer means a bad or unentitled model. *Fix:* T3 reads agy's private session SQLite (Iron
  should at least show the text). *Ref:* GT:261, 326, 357-361; `1d4d9be3ff`; `479c0424b3`.
- **TR-AG-18 Poisoned history.** Claude running on agy rejects a saved thinking block with an
  invalid signature, so every later prompt fails. *Fix:* start a fresh session and carry the
  history over. *Ref:* GT:59-60; `f9a3c38c50`.
- **TR-AG-19 Silent prompts.** agy can leave `session/prompt` open forever, or finish the reply
  (ending with `usage_update`) and never answer it. *Fix:* a 15-min inactivity watchdog,
  paused while tools or approvals are open, and a check 10 s after a trailing
  `usage_update`. Restart agy on Stop. *Ref:* GA:339, 388-395; `3f905cac2e`; `2a7b91ba93`;
  `127925c624`. *Test:* a mock that never answers after `usage_update`.
- **TR-AG-20 Host sleep fires timers late.** Don't count the sleep as agent silence. *Ref:*
  `990f31cac2`.
- **TR-AG-21 Background work outlives the prompt.**
  - Non-daemon commands and the `schedule` tool stay `in_progress` past `end_turn`.
  - When they finish, agy wakes up with no prompt open. It streams a reply and may request
    permissions, and no response ever closes that reply; each such reply ends with
    `usage_update`.
  - agy sometimes loses the wake entirely, so T3 holds such turns for 30 min.
  - `session/cancel` kills these commands, so send it only on an explicit Stop.

  *Ref:* GP:69-86; GA:322-337; `12be92d034`; `f9b9bc742d`; `30283a6791`. *Test:* `sleep 5 &`,
  `end_turn`, then the self-started reply shows in chat.
- **TR-AG-22 Steering.** Send a second `session/prompt`; cancel-and-restart kills subagents. agy
  answers the running prompt with `end_turn` and may finish the in-flight reply first. It
  also runs any known slash command found anywhere in prompt text, so neutralize quoted
  ones with a word joiner. *Ref:* GP:1491-1494; `cfd24da4a7`; `e389f8cbcc`; `a42329e46c`.
- **TR-AG-23 Resume.** Prefer `session/resume`, because load replays tools. agy auto-resumes
  interrupted sessions at startup, before `session/resume` attaches MCP, so cancel first. A
  reopened session can come back without its model list. *Ref:* GA:316-319; `2325ccf6ae`.
- **TR-AG-24 Models and thinking.** 1.4+ exposes thinking as its own option, while 1.3 put it in
  the model id. Two model ids can share one name. Usage `inputTokens` excludes cached reads,
  and `outputTokens` includes thought tokens. *Ref:* GS:330-341; AD:856; `602e5b32f5`;
  `7f5528154e`.
- **TR-AG-25 `/compact` on old runtimes (1.3.0) is plain model input.** Use it only when it's
  advertised. *Ref:* `f5372d27da`.
- **TR-AG-26 Subagents and swarms are invisible over ACP.** There are no child session ids, and
  children stay alive after a stop. T3 reads `transcript.jsonl` and SQLite under
  `GEMINI_HOME`. Iron should show them as opaque tool calls. *Ref:*
  `apps/server/src/provider/acp/AntigravityChildWork.ts:1381-1437`.
- **TR-AG-27 agy creates empty `.gemini/skills` and `.agents/skills` folders in the workspace**
  when it starts. Expect them inside a document's project folder. *Ref:*
  `docs/user/providers-antigravity.md`.
- **TR-AG-28 Profile MCP servers register asynchronously.** Wait up to 10 s before the first
  prompt. agy renames session copies of servers to `<name>_<hash>`, so match tool names by
  prefix. *Ref:* GA:239; GS:66, 736.

---

## Kiro (`kiro-cli acp --agent-engine=v3 --auth-method=cli`) — 15 traps, PB

Fixtures were recorded on 2.27.0, 2.32.0 and 2.33.1.

- **TR-KI-1 The default engine isn't ACP.** You must request V3. V3 rejects the v2 mode and
  model flags, so set them with `session/set_config_option`. *Ref:* KS:25-29.
- **TR-KI-2 Models.** `model` is missing from the `session/new` result; write it anyway. Kiro
  fails the *next prompt* with -32000 "The model 'x' is not available…". The model advert
  came 40–90 ms after the write's result in 2.27.0, and 2.32 answers without `model` and
  adverts afterwards. *Ref:* KA:225-256, 525-527; RT:2341-2344; FX `kiro_model_switch`,
  `kiro_unknown_model`.
- **TR-KI-3 `effortLevel` is advertised only after the model runs.** It is ignored if written
  earlier, and reset on every model change. *Ref:* KA:261-264; FX `kiro_effort`.
- **TR-KI-4 The agent is the `mode` option.** It applies its own model, so write it before the
  model. An unknown agent is accepted but has no effect. *Ref:* KA:307-309; KS:48-52.
- **TR-KI-5 `autopilot` starts on.** Turn it off for supervised threads, which adds a "Review
  changes" permission at turn end. *Ref:* KS:32-35; FX `kiro_permission_modes`.
- **TR-KI-6 `allow_always` saves a workspace-wide consent rule.** Use `allow_once` for policy
  approvals. Permissions for an already-sent tool_call omit `kind`, so take it from the
  tracked tool. *Ref:* KS:97-127; AD:9978.
- **TR-KI-7 Kiro 2.27.1 drops a cancel sent just after `session/prompt`.** *Fix:* hold the cancel
  until `session_info_update` `_meta.kiro.kind:"turn_start"` or any output, for at most 2 s.
  *Ref:* KA:352-354, 375-376, 579-580.
- **TR-KI-8 After a cancel, tools fail with "Tool execution was cancelled by the user."** Kiro
  also sends a `_kiro/hooks/cancel` notification. *Ref:* FX `kiro_subagent_interrupt`.
- **TR-KI-9 Steering is `_session/steer {sessionId,message}`, text only.** The reply is
  `{queued:true,messageId}`, followed by `steering_injected` and `steering_cleared`. The
  model appends a `[STEERING steer-…: …]` note to its reply; strip it, even when it spans
  chunks. *Ref:* KA:135, 418-475; FX `kiro_message_steering`.
- **TR-KI-10 `/compact` sent as a prompt is answered as chat.** Use `_kiro/session/compact` when
  `_meta.kiro.extensionMethods` lists it. *Ref:* KA:101-102; `8b23382191`.
- **TR-KI-11 Fork from a turn.** On 2.27+, use the `userMessageId` from
  `user_message_id_assigned` in `session/fork` `_meta.kiro.messageId`. *Ref:* KA:68, 177-180.
- **TR-KI-12 Subagents run in the parent session.** Their frames carry
  `_meta.kiro.agentSubtaskId`. *Ref:* KA:492-494.
- **TR-KI-13 2.31 with Identity Center injects a `fetch_cloud_config` tool call into the user's
  turn.** Filter it out. *Ref:* KA:382-384; FX `kiro_cloud_config`.
- **TR-KI-14 Hooks load only with `_meta.kiro.hooks:{enabled:true,v2:true}`.** With `enabled`
  alone, Kiro sends `_kiro/hooks/*` requests to the client instead. *Ref:* KA:555-557.
- **TR-KI-15 Probing.** `kiro-cli whoami --format json` prints `{"account":null}` with exit 1
  when signed out. With Identity Center it appends a plain-text `Profile:` block, so decode
  only the first line. Slow starts need a 10 s version-probe timeout. *Ref:*
  `packages/provider-kiro/src/server/status.ts:138-140, 170-172`; `8198b2ed5e`.

## Gemini CLI and other ACP agents — PB

Coverage is thin. T3 dropped its dedicated gemini-cli driver in `de34391427` and its tests
in `05696c636e`. Gemini now runs as a generic ACP agent.

- **TR-GE-1 Gemini CLI advertises only `modes` (v1), so it needs `session/set_mode`.** *Ref:*
  RT:3031-3033.
- **TR-GE-2 Gemini rejects function declarations with non-string enums.** This is the same as
  TR-AG-9.
- **TR-GE-3 Grep output is `File: path` / `LN: text`;** parse it if Iron renders search
  results. *Ref:* `packages/shared/src/grepOutput.ts:17,40`.
- **TR-OT-1 Grok** (T3 has retired this driver).
  - It advertises `image:false` but accepts images.
  - Monitor ACKs say `completed`, and mid-stream Bash re-reports carry exit code 0.
  - It can keep `task_already_running` until it exits, so restart it after an interrupt.
  - A wedged prompt needs the local interrupt before the cancel.

  *Ref:* AD:179, 885-895, 1675, 2338.
- **TR-OT-2 Smaller agent quirks.** Copilot's async shells and URL mode ids (TR-ACP-25, 29).
  Kimi's late usage (TR-ACP-21). omp's late commands (TR-ACP-20). codex-acp and pi-acp drop
  HTTP MCP (TR-ACP-22). Devin uses client terminals.

---

## Replay fixtures

**Where they are:**

- `apps/server/testkit/fixtures/<scenario>/` holds 108 scenario dirs (7.2 MB) with
  `<provider>_transcript.ndjson`, `input.ts` (scripted user steps) and sometimes
  `output.ts`/`*_output.ts` (the expected projected thread).
- Each provider has a runner under `apps/server/replays/<Provider>.replay.test.ts`.
- The harness is `apps/server/testkit/ProviderReplayHarness.ts` and `ProviderReplayFixtures.ts`,
  plus `packages/provider-testing/src/replay*.ts` (parser, gate, workspace).
- The recorders are `apps/server/scripts/record-*-replay-fixture.ts`.
- `packages/effect-acp/test/fixtures/antigravity-initialize.json` is a single agy
  `initialize` response.

**Format.** NDJSON. The first line is a header:
`{"type":"transcript_start","provider","protocol","version","scenario","metadata":{…}}`.
Then come these entries (162 files in total):

| Entry type | Count | What it is |
|---|---|---|
| `expect_outbound` | 1,107 | A frame the adapter must send. It is matched leniently: `"<any>"` matches any value, and `"<workspace>"` stands for the temp workspace. |
| `emit_inbound` | 10,570 | A frame the fake provider sends back, in recorded order. |
| `runtime_exit` | 149 | The process ends, with `status`. |

`label` names each step. `replayGate.ts` lets a test pause emission at a label, for example
to inject a Stop.

**Per-protocol frames, and whether Iron can reuse them:**

- **Codex** (`codex.app-server`, 28 files: 25 on 0.156.1, plus 0.120.0, 0.124.0-alpha.3 and
  0.157.0).
  - Frames: raw JSON-RPC wire frames (`{id,method,params}` / `{id,result}`), with ids kept.
  - Recording: live, by `record-codex-app-server-replay-fixture.ts`, with a normalised home
    (`/home/replay-user/.codex`).
  - Reuse: **directly reusable** against a fake stdio peer. Outbound params include T3's own
    `clientInfo`, its config overrides and an MCP-UI extension, so loosen those with `<any>`.
- **Claude** (`claude-agent-sdk.query`, 42 files).
  - Versions: SDK 0.2.111 (38) and 0.3.276 (4); CLI `claude_code_version` 2.1.111 (18) up
    to 2.1.326.
  - Inbound frames: verbatim SDK messages (`stream_event`, `system`, `assistant`, `user`,
    `result`, `command_lifecycle`, `rate_limit_event`). Iron's driver consumes the same
    `SDKMessage` stream, so these replay directly into it through a fake `query()`
    AsyncIterable.
  - Outbound frames: T3's own abstraction (`query.open {options}`, `prompt.offer`,
    `query.interrupt`, `permission.request/response`, `session.fork`, `subagent.lookup`),
    not wire frames. Iron needs a small shim mapping its `query()` calls to those labels, or
    should ignore them and drive the inputs from `input.ts`.
  - Recording: most are live (`recordClaudeAgentSdkReplayTranscript`). Several are
    "manual-replay-from-thread-…" (cut from real provider logs). Two are "hand-ported", such
    as the `_no_echo` variant that imitates a CLI before 2.1.252.
- **Kiro / ACP** (`acp.ndjson-jsonrpc`).
  - Kiro: 17 files from `live-kiro-recorder`, on Kiro 2.27.0, 2.32.0 and 2.33.1.
  - acpRegistry: 12 files. Five are `live-grok-shape-probe`, six are
    `protocol-semantic-fixture` (synthetic) and one is hand-ported.
  - Frames are **normalised, not raw JSON-RPC**: `{"kind":"request"|"response"|"notification",
    "method",…}` with ids dropped. Session ids are fixed (`sess_0000…`), other UUIDs are
    numbered, HOME is rewritten, and some `_kiro/*` broadcasts were removed (counted in
    `droppedFrames`).
  - Reuse: **needs conversion** to wire JSON-RPC (assign ids, pair responses with requests by
    method and order) before a stdio mock agent can play them to
    `@agentclientprotocol/sdk`. Each prompt is wrapped in `<t3_code_instructions>`, so map or
    `<any>` it.
- **There are no Antigravity or Gemini transcripts.** Only the agy `initialize` JSON exists.
- The rest (OpenCode, Cursor, Fx, Muse, Pi) cover agents Iron doesn't plan to drive.

**Licence.** T3 is MIT ("Copyright (c) 2026 T3 Tools Inc."). Copying fixtures is fine if we
keep the notice: put a `LICENSE-t3code` beside the copied files. The transcripts contain
recorded model text and normalised paths, and nothing personal was observed in the sample.
Still, grep for home paths before committing.

**Recommendation:**

1. Copy a curated set into `src-agent-host/test/fixtures/t3/` (or wherever the sidecar's
   tests live), with T3's notice, rather than recording our own first.
   - Codex: `simple`, `multi_turn`, `turn_interrupt`, `turn_interrupt_mid_tool`,
     `message_steering`, `thread_rollback`, `provider_thread_resume`, `codex_model_reroute`,
     `tool_call_*`, `usage_limit`.
   - Claude: `simple`, `multi_turn`, `turn_interrupt(_mid_tool)`, `message_steering`,
     `claude_result_is_error`, `claude_background_task_wake`,
     `claude_compact_after_peer_turn(_no_echo)`, `claude_auto_mode_unavailable`,
     `claude_mcp_tool_presentation`, `tool_call_denied_write`.
   - ACP: `malformed_session_update`, `acp_elicitation`, `kiro_message_steering`,
     `kiro_subagent_interrupt`, `kiro_unknown_model`.
2. Write one ~150-line player per protocol:
   - a stdio fake for Codex, matching `expect_outbound` loosely;
   - a fake `query()` iterator for Claude;
   - an ACP converter plus stdio fake.
3. Assert on Iron's event model (`turn.terminal` status, item counts, no duplicate text)
   rather than T3's `output.ts`. T3's expected outputs are its projections, which Iron
   doesn't share.
4. Record agy fixtures ourselves at NA-6. T3 has none, and Antigravity has the most
   undocumented behaviour (TR-AG-17, 19, 21).
5. Keep T3's header shape (`transcript_start` with protocol and version) so we can still
   pull new T3 fixtures into Iron when its CLIs move.

---

## T3 architecture only (skip, or treat as design input)

- Wake-continuation latches, the requested-continuation map, and "a user turn's result also
  ends a folded wake" (CA:7692-7700; `692dd9ce6f`). These exist because wake turns are
  separate orchestrator runs.
- Roster "REPLACE levels", and keeping awaited and user-action task sets across them
  (CA:7352-7365).
- The `t3_background_wait` MCP tool and its prompt text. The idea (the agent declares what
  it's waiting on) may be worth a later `iron` tool.
- Undoing auto-memory writes on revert (`claudeAutoMemoryRollback.ts`).
- Background compaction that forks the session, runs `/compact` on the copy and splices the
  result into Claude's undocumented JSONL (`claudePreparedCompaction.ts`).
- Idle provider-session release, the adapter-wide "conversation gone" set, persisted
  MCP-app note digests, and workflow-member transcript polling.
- Codex: one shared app-server per `CODEX_HOME` with routing per thread, idle-unload timers,
  the goal machinery, the `t3-code-direct` second MCP registration (only for Code Mode),
  shadow homes and the token broker, subagent lineage projection, delta coalescing at
  50/400 ms, and `thread/sample` suggestions.
- ACP: one 14.5k-line adapter with per-flavor hooks. Reading agy's private SQLite,
  transcripts and inbox files. The `acp-mcp-bridge` stdio launcher with `.cmd` shims (its
  `node:readline` split lines on U+2028/U+2029, `eee9ba1d3d`; avoid readline if Iron builds
  a stdio relay). cgroup and `/proc` containment. The managed-runtime installer. Effect-RPC
  envelope quirks. A notification backlog bounded at 32 notifications / 16 Mi chars.
- Instruction injection via a `<t3_code_instructions>` prompt prefix, repeated after
  compaction. On agy, Iron should prefer `_meta.antigravity.systemPrompt.append` where it is
  advertised (GS:110-118).
