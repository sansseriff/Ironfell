# Agent feedback: what the built-in agent says about its harness

The in-app agent (the Model chat, `src-ui/chat/`) is sometimes asked at the end of a
session what in the harness was unclear, needed fixing, or took too much thinking.
This folder keeps those answers and turns them into work another agent can pick up.

| File | Holds |
|---|---|
| [`recommendations.md`](recommendations.md) | **The work list.** Each recommendation as an `AF-n` item, with evidence, code pointers and a done check |
| [`2026-11-30-layout-session.md`](2026-11-30-layout-session.md) | Source: the session (layout of a panel and two cards, then auto-layout) and the agent's feedback, verbatim |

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

Chats are workspace state, saved per scope as `chats.json` in OPFS
(`src-ui/runtime/scope_storage.ts`, `src-ui/chat/history.ts`), not in the repo. On
this machine the scope was open in Helium, whose OPFS keeps files under hashed names:

```sh
grep -rl -s '^{"version":1,"views"' \
  "$HOME/Library/Application Support/net.imput.helium/Default/File System"
```

Other places that can hold a scope: `~/Library/WebKit/iron-native/WebsiteData`
(the native app), Chrome's `Default/File System`, and T3's preview partitions under
`~/Library/Application Support/t3code-v2/Partitions`. Each turn has `instruction`,
`result.note` (the answer), `result.edit`, and `result.trace` (attempts, including
failed edits with their error text).
