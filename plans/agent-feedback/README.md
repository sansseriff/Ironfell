# Agent feedback: what the built-in agent says about its harness

The in-app agent (the Model chat, `src-ui/chat/`) is sometimes asked at the end of a
session what in the harness was unclear, needed fixing, or took too much thinking.
This folder keeps those answers and turns them into work another agent can pick up.

| File | Holds |
|---|---|
| [`recommendations.md`](recommendations.md) | **The work list.** Each recommendation as an `AF-n` item, with evidence, code pointers and a done check |
| [`2026-12-01-interference-session.md`](2026-12-01-interference-session.md) | Source: restyling the double-slit page, a silent bare-field bug, an ambitious request stopped; feedback on view noise, dry runs, notes between turns (`AF-29`–`AF-35`; more evidence for `AF-3`, `AF-11`, `AF-12`, `AF-18`, `AF-27`) |
| [`2026-12-01-stripline-session.md`](2026-12-01-stripline-session.md) | Source: fuzz-button pads and stripline traces, a drag that didn't work; feedback on proving behaviour and on repeated edits to existing nodes (`AF-21`–`AF-28`) |
| [`2026-11-30-layout-session.md`](2026-11-30-layout-session.md) | Source: a panel and two cards, then auto-layout; feedback on the layout API (`AF-1`–`AF-8`) |
| [`2026-11-25-circuit-boards-session.md`](2026-11-25-circuit-boards-session.md) | Source: two circuit boards with electrical ports; feedback on the view's size, history, markup, electrical modelling (`AF-9`–`AF-17`) |
| [`2026-11-06-component-session.md`](2026-11-06-component-session.md) | Source: a multi-context component and why it took 14,000 tokens of thinking (`AF-18`–`AF-20`); oldest, partly addressed since |

Work keys use the prefix **`AF`** (see `plans/README.md`, "Work keys"). New sessions
add a source file named `<date>-<topic>.md` and append items to `recommendations.md`
with the next free number; an item that a later session repeats gains a line under
its evidence instead of a new key.

## Treat the feedback as evidence, not as a diagnosis

The agent reports what it saw from inside the harness. Its suggested fixes are
reasonable starting points, but it guessed at causes it could not see (for example,
whether the nested-grid overlap is an authoring mistake or a solver bug). Each item
says what to verify in code before building.

## Finding these chats

**The bridge log (use this).** `bun run dev:agent` runs the agent bridge
(`scripts/agent-bridge/`), which appends every model call and every turn's outcome to
`.agents/agent-logs/<date>.jsonl` (gitignored; `IRON_AGENT_LOG` moves or disables it;
`scripts/agent-bridge/log.ts` documents the records). Turn records (`kind: "turn"`)
have `instruction`, `note` (the answer), `edit`, `outcome`, `trace` and `error`; call
records (`kind: "call"`) have the exact messages sent, which is how `AF-9` was
confirmed. To list every turn's request:

```sh
python3 -I -c 'import json,glob
for f in sorted(glob.glob(".agents/agent-logs/*.jsonl")):
  for l in open(f):
    r=json.loads(l)
    if r.get("kind")=="turn": print(f[-16:-6], r["turn"][:8], r.get("instruction","")[:100])'
```

**The app's saved chats.** Each scope also saves its chat panels as `chats.json` in
the browser's OPFS (`src-ui/runtime/scope_storage.ts`), under hashed file names, and
only while the scope exists. The 2026-11-30 session was also found there, in Helium:
`grep -rl -s '^{"version":1,"views"' "$HOME/Library/Application Support/net.imput.helium/Default/File System"`.
