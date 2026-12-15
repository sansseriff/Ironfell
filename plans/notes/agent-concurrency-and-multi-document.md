# Agents and people in one engine: undo by actor, and open questions about many documents

**Status:** note, 2026-12-15. Part 1 is a small task ready to hand off. Part 2 lists
questions for research. Nothing here is decided. Read with
[`../specs/native-agents.md`](../specs/native-agents.md).

## What already works

One engine holds one open document and all its pages (compositions). An agent's
`iron_run` commits go into the same store as the person's edits, one transaction at a
time, so the two interleave.
- Pages nobody looks at rest and are not computed. An op or a read that touches one
  wakes it, brings it up to date, and lets it rest again. This is owner demand and pull
  on ask (`EN-8c`, [`../handoff-engine.md`](../handoff-engine.md)).
- Commits are intents ("add a rect to composition X", "set this leaf"), applied to the
  document as it is when they land. The whole-document version guard (`expect_version`
  in `engine_api.rs` `transaction`) is off unless the script asks for it. So the person
  editing page B does not block an agent on page A. Only edits to the same nodes can
  clash, and those fail with errors rather than silently.
- The native self-test shows it: Claude builds a new composition in the live editor's
  engine while the Model view is in front.

A separate saved document (a different file) is the one case that needs a second
engine. In the browser, `runInDocument` starts a throwaway detached engine for it. The
native app assumes a single open document for now (decided 2026-12-15).

## Part 1 · Task: undo by actor

**Problem.** Undo is one stack per document. `agent_undo` (`engine_api.rs`) calls
`store.undo(0)`, which undoes the newest transaction whoever made it. So:
- an agent's `iron_undo` can undo the person's last edit;
- the person's Cmd+Z can undo an agent's change made a moment earlier, in another
  chat or on another page.

**Goal.** Every transaction records who made it: the person, or an agent and the chat it
came from. Each actor's undo takes back that actor's newest transaction.
- `iron_undo` undoes only that chat's transactions.
- The person's Cmd+Z undoes the person's own edits.
- A separate, explicit action can undo an agent's change: a "Revert" on the agent's
  transaction in the chat.
- Owning undo is Iron's side of the boundary (AGENTS.md, the bitter-lesson crusade).

**Questions the task must answer before code:**
1. When a later transaction by someone else depends on the one being undone (the agent
   edits a node the person then moves), does undo refuse, or apply the inverse where it
   still applies? Iron's undo already applies inverses to the current document, so first
   measure what fails today.
2. Redo, per actor or shared?
3. How actors show in history and in the agent's `humanDelta`.
4. Sync. Live rooms already carry "remote-safe undo" (`room-smoke.ts`): reuse its notion
   of whose transaction this is, rather than adding a second one.

**Acceptance.** Person and agent edit different pages at the same time. Each undo takes
back only its own change, and an agent's `iron_undo` never touches the person's edit.
Write a test for each order of interleaving, and run the differential suite and the
smoke.

**Budget.** Small: an actor field on a transaction, a per-actor stack or a filtered walk,
and the two callers. Check in past +500 net lines.

## Part 2 · Questions for research (not tasks)

The user expects documents to grow large: a whole laboratory room and every project in it.
A workspace may also hold several related documents, such as laboratories that work
together and share equipment and resources. An agent might then need to work across them.
If the engine is the unit an agent works inside, that points toward one engine hosting
several documents. Questions to research before anyone designs this:

1. **Scale of one document.** How large can one document get (a room and all its
   projects) before load, memory, save and sync become the limit, given resting pages?
   `EN-11` (loading only what is needed) is the existing thread to follow. Measure with
   the scaling probes on a synthetic "laboratory" document.
2. **One document or many?** Where should the boundary between documents sit: by
   ownership, sharing, access control, sync room or size? Could "documents" be large
   subtrees of one store with separate save files and rooms, rather than separate stores?
3. **Shared resources across documents.** How does a piece of equipment shared by two labs
   appear in both: a reference, a library definition, or a linked view? What does Iron's
   identity model (stable ids, overrides, instances) already give across documents?
4. **One engine, several documents.** What would it take for one engine to hold several
   stores (`DocumentStore` is one Bevy resource, referenced 208 times in 36 files, plus
   the render and node maps)? Compare that against one engine per document with a
   coordinator above them.
5. **Agents across documents.** Does an agent need one engine, or only one tool surface
   that routes each call to the right engine? (The `iron` MCP tools could take a
   document argument and route it.) What transaction guarantees does a change spanning
   two documents need (atomic, or each document separately with undo by actor)?
6. **Concurrency.** With people and several agents in many documents, what is the
   conflict model beyond "intents applied to the current state"? When would per-page
   version guards, locks or merge be worth having?

Output for the researcher: a short report per question, with measurements where a probe
can answer, and a recommendation on whether a multi-document engine is needed at all.
