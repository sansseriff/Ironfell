# The narrative panel (outline)

**Status:** Initial outline 2026-11-02; decisions and narrative built 2026-11-03
(§7–8). Shared T3-inspired conversations built 2026-11-03 in `agent-runtimes`
(§9), not merged into the main checkout.
**Background:** [`../notes/narrative-layer-and-storage-primitives.md`](../notes/narrative-layer-and-storage-primitives.md)
§5 (text as the surface, the formalisation ladder, how text is stored) and §6 (moves,
the narrative clock). Canvas text, drawn by the engine, is a different thing and stays
in [`text.md`](text.md).

---

## 1. What it is

An HTML panel in the dock that shows and edits one **narrative**: flowing document text
whose spans refer to entities, values and views in the scope's compositions. It is step
2 of the note's build order. It proves the hardest new piece first: **text kept stable
against the store through ops**, while people and the LLM both edit it.

**First version: level 1 of the formalisation ladder only.** References that need no
new objects:

| Reference | Shows | Does |
|---|---|---|
| entity mention (`:e`) | a chip with the entity's name | hover lights its figures in every visible composition (cross-probing exists); click selects it |
| live value (`:val`) | the value, formatted (`fmt`, as text readouts already are) | updates as state changes |
| view change (`::view`) | a block naming a composition and framing | clicking it, or scrolling it to the top of the panel, shows that composition in its panel at that framing |

Not in the first version: moves (`:go`), claims, goals, the narrative clock beyond
"scroll into view", audio.

## 2. Data

Blocks are nodes in the scope's store (note §5.3), so text gets ops, undo, history and
durability through `iron_document` and `scopes.md` with nothing new.

- **A `narrative` node** is the root. **`block` nodes** are its children (paragraph,
  heading, list item, view, quote, code), ordered by the existing order keys.
- **A `richtext` facet** holds a block's content: text plus marks, each mark with its own
  id and a target (a node id, later a global reference).
- **A derived span index** in the store maps target → marks, like the `byTarget` index
  vision 05 §3.1 describes for animation. It answers "which paragraphs mention `#fiber`"
  and lets a deleted entity mark its mentions stale.
- **Ops in v1 are per block:** insert, move, delete, set content. Typing replaces one
  block's content, debounced, as one transaction per pause. A text CRDT inside the
  facet waits for collaboration (note §10 Q4).

## 3. The editor

**ProseMirror**, with or without TipTap on top. Its document model maps closely:

| ProseMirror | Iron |
|---|---|
| doc | the `narrative` node |
| top-level node, with an `id` attribute | a `block` node |
| mark (or inline node, for chips), with an `id` attribute | a mark in the `richtext` facet |

Two directions of sync:

- **Editor → store.** Editor transactions become block ops, debounced per block, so an
  edit is one undoable step per pause, not per keystroke.
- **Store → editor.** Changes from elsewhere (the LLM, undo, another panel) arrive as
  block-level patches keyed by block id and are applied as editor transactions, so the
  cursor and selection survive. The store is the source of truth.

**Markdown** is the exchange format: for import, export, and the LLM's view.
Prior art worth reading before choosing a syntax: Curvenote's editor packages, which
convert markdown to ProseMirror and back, and **MyST markdown** (the Jupyter Book and
Curvenote markup), which already has *roles* (inline) and *directives* (block) for
scientific writing. MyST may be a better base than the generic-directives syntax the
note sketched; deciding is §6 Q1.

## 4. The LLM

**The model edits the narrative as it edits compositions today.** Its view of a
narrative is markdown with block ids. Its writes are `<edit>` verbs on blocks
(`src-ui/model/edit.ts`): create, set content, move, delete. That way every LLM change
is a transaction: undoable, attributed to the model as actor, and visible in history.

**Where the conversation lives** is the open design question. Existing tools put a chat
panel beside the document. That is v1, since the Model view already exists. The goal is
for the **document, not the chat, to be the focus**. Candidates, roughly from cheapest
to most novel:

1. **Chat beside, changes in place.** The side-by-side chat, but its edits appear in
   the document as tracked changes (insertions and deletions marked in place), accepted
   or rejected per change, not applied silently. The chat becomes a place to give
   instructions; the document is where you see results.
2. **Ask in place.** Select text or put the cursor somewhere, press a key, and type an
   instruction in a small popover ("tighten this", "add the measured value", "explain
   why this lens"). The answer arrives as a tracked change right there. No separate
   transcript to read.
3. **The LLM as a margin commenter.** Its suggestions appear as margin notes anchored to
   text, as a colleague's comments would. Examples: "this reads like a hypothesis about
   #fiber; mark it?", "this value is stale since the model changed", "mention #lens
   here?". Each note is a small thread: reply, accept or dismiss. The conversation is
   spread across the places it is about, instead of in one long stream.
4. **Intent blocks.** A block can hold an instruction instead of prose ("explain the
   mode-matching problem; show the beam sketch"). The LLM fills it, and the intent stays
   attached so the block can be regenerated when the scene changes. Hand edits become
   overrides of the generated text, the component-instance pattern again: the
   generated part is derived, and only the author's changes are stored.
5. **Writing to the agent in the document.** A line beginning `@iron` (or a hotkey) is
   an instruction. The reply is a block you keep, edit or delete. In a lab notebook,
   where the record of what was asked and done *is* the content, the chat and the
   notebook become the same document, and the agent's actions become recorded moves.
6. **Commands on state, not text.** "Rotate the camera to show the lens" produces a
   change to the scene, and offers it to the narrative as a `::view` or, later, a
   `:go`.

**Leaning:** build 1 first, as it is mostly the existing Model view plus tracked
changes. Then 2 and 3, which make the document the focus. Explore 4 and 5 as the most
distinctive, since they fit Iron's derived-plus-overrides model and its notebooks.
Ask in place is expected to produce most first drafts.

### 4.1 Layout modes

The panel always holds two parts, the **document** and the **conversation**. Its modes
are layouts of those parts, not different features; switching keeps the conversation,
the document and the cursor. Their defaults are view fields resolved for the narrative
view's focus context ([`contexts.md`](contexts.md) §2.7), so a notebook-like and a
lesson-like narrative can default differently; the mappings onto the contexts system
are in the note's §6.6.

| Mode | Layout | For |
|---|---|---|
| **Authoring** | document fills the panel; a small composer docked below | drafting by ask in place, little back and forth |
| **Hybrid** | document above, conversation below (side by side when wide); split adjustable | revising with some discussion |
| **Exploration** | conversation fills the panel; document collapsed to an outline or hidden | freeform work with the model |

**The composer shows its target**: "Writes at cursor, §3" or "Conversation only", with a
toggle. Authoring defaults to the cursor, Exploration to conversation only. This keeps
"where you ask decides" (note §6.5) visible in a stacked layout.

### 4.2 The cursor as context, not a rule

In Authoring mode, LLM output lands at the cursor unless the request implies another
place ("fix the units in the intro"). The cursor is a strong suggestion that supplies
context, not a rule about where text appears. Proposed guard rails, since this is
unexplored and unpredictability is the risk:

| What the author has | Scope of the LLM's edit |
|---|---|
| a selection | hard: confined to the selection unless the request names somewhere else |
| a cursor | soft: insert at the cursor; edits elsewhere allowed |
| nothing (Exploration) | the whole narrative, or none in conversation-only |

- **Insertions at the cursor apply directly**, as tracked changes.
- **Edits away from the cursor arrive as proposals** to accept, with a notice listing
  where they are ("edited §2 and §5") and links to jump there. Nothing changes off
  screen unseen.

Prior art: editors that scope an inline instruction to the selection, against agent
modes that may edit anywhere; this table puts both in one panel, chosen by what the
author has selected.

## 5. Phases (sketch)

1. Block and narrative node types, the `richtext` facet, block ops, the span index;
   Rust tests.
2. The panel: ProseMirror over one narrative, two-way sync, undo through the store.
3. References: mention autocomplete (`#`), chips with cross-probing, live values, view
   blocks.
4. Markdown import and export; the model's view and `<edit>` verbs on blocks.
5. The LLM in place: tracked changes from the chat (option 1), then ask in place
   (option 2).

## 6. Open questions

1. **Syntax:** MyST roles and directives, or the generic-directives sketch?
2. **TipTap or plain ProseMirror?**
3. **Is a narrative a composition** (shown through the view registry like any other),
   or its own panel kind? Leaning: its own notation in the view registry, so it opens
   from "+" like compositions do.
4. **Chips or marks** for mentions: an inline node (atomic, cannot be partly selected)
   or a mark over the original words (keeps the author's wording)? Probably both: the
   author's words with a mark, and a bare chip when the text is just the name.
5. **Per-block debounce versus finer ops:** when does undo granularity in prose start to
   matter?
6. **Which LLM options** (§4) to prototype after the first.
7. **The cursor rule in practice** (§4.2): do off-cursor proposals feel safe or slow?
   Should small off-cursor fixes (a unit, a typo) apply directly?
8. **How a linked view appears** when the narrative panel drives a composition (note
   §6.5): the frame, the breadcrumb, and the link toggle's place.

## 7. Decisions (best guesses, 2026-11-03)

The user asked for best guesses on §6 and for the build to proceed. Each is cheap to
revisit.

1. **Syntax: generic directives** (`:e[words]{#id}`, `:val{#id.facet.field fmt="…"}`,
   `::view{show=name focus=#id}`), as the note sketches; remark-directive parses them.
   MyST stays possible: the store holds marks, not syntax.
2. **Plain ProseMirror**, no TipTap: the schema is small and every behaviour (sync,
   undo through the store, chips) is custom anyway.
3. **Its own notation**, `narrative`, in the view registry. Source: the narrative's
   name or id. It opens from "+" like a composition.
4. **Mentions are marks over the author's words**; a mention whose words are the
   entity's name reads as a chip. **Live values are inline atoms** (their text is
   derived, so it cannot be typed into).
5. **One transaction per block per pause** (400 ms), as the outline said.
6. **LLM, first:** chat beside (option 1) and **ask in place** (option 2), both landing
   as **reviewable changes**: the blocks a model turn changed are marked, each with
   Keep and Revert, rather than full tracked changes inside the text.
7. **The cursor rule** as §4.2 proposes; small off-cursor fixes are not special-cased.
8. **A linked view** is shown by the view block itself (highlighted while its
   composition is the one shown); the frame and breadcrumb of note §6.5 wait for moves.

### 7.1 Storage

- **Types.** `narrative` (a root; children: `block`) and `block` (no children).
- **Facets.** `block { kind, level, show, focus }`: `kind` is `paragraph`, `heading`,
  `bullet`, `ordered`, `quote`, `code` or `view`; `level` a heading's; `show` and
  `focus` a view block's composition and optional node to frame. `richtext { text,
  marks }`: `marks` is JSON, `[{"type":"mention","start":0,"end":5,"target":"#4"}]`,
  as `text.runs` already is. Offsets count UTF-16 code units (what the editor counts).
  Types: `mention` (`target` a node), `value` (an atom: one U+FFFC in `text`; `target`
  a leaf, `fmt` optional), `strong`, `em`, `code`, `link` (`href`).
- **The span index** is computed from the marks on demand (`narrative::mentions`):
  target → (block, mark). A mention whose target is not live is **stale**, shown struck
  through, as stale overrides are.
- **Limit:** targets inside a JSON string are not remapped by copy and paste between
  documents, and the validator does not see them; a relation per mark is the cleaner
  form once collaboration needs it.

## 8. Built (2026-11-03)

Phases 1–5 of §5 in a first form, on the §7 decisions.

**2026-11-16:** View following now responds to narrative scrolling; resizing the
panel updates the reading-zone baseline without opening a composition.
`narrative-resize.ts` exercises divider drags, scrolling and view-block clicks.

- **Store (`iron_document`).** Types `narrative` and `block`; facets `block` and
  `richtext` (§7.1). `narrative.rs`: read blocks; `plan` turns block edits
  (`insert` with a key, `set`, `delete`, `move`, `after` naming an id or an earlier
  key) into ops, one transaction, with order keys between neighbours; the span index
  (`references`, `references_to`, stale when the target is gone); markdown out
  (`to_markdown`, `block_markdown`, `inline_markdown`) and in (`parse_markdown`,
  `parse_inline`) with generic directives; `value_expr`. The model's view prints a
  narrative as markdown, each block's first line `[#B] `. `narrative` and `block`
  are structural (never drawn, not copied, not loose roots). Tests:
  `tests/narrative.rs` (5) and `narrative::tests` (3).
- **Engine calls.** `narrative_list`, `narrative_read` (with each target's label and
  staleness), `narrative_edit`, `narrative_create`, `narrative_markdown`,
  `narrative_write` and `narrative_rewrite` (the model's verbs), `narrative_value`
  (one expression per visible subscription), `narrative_targets` (the `#` menu), `narrative_probe`
  (hover and select from HTML; `SelectionState::probe` keeps a hover lit while the
  canvas hovers nothing).
- **Panel (`src-ui/narrative/`, `views/html/NarrativeView.svelte`).** The
  `narrative` notation; a Lesson tab in the default layout (layout key v7) and
  "Narratives" in the "+" menu. ProseMirror schema (`code_block` for the store's
  `code`, since a mark is called `code`), conversion with UTF-16 offsets
  (`convert.ts`, tested in `tests/narrative.test.ts`), the block diff (a longest
  increasing run of kept blocks stays; the rest move; split blocks and `~n`
  temporary ids are new), and `editor.ts`: debounced flush, read-and-reconcile on
  changes to this narrative or the labels it mentions (in place when the block list is unchanged, whole document
  otherwise, the cursor kept by block and offset), Cmd+Z through the store, input
  rules (`# `, `- `, `1. `, `> `, ```` ``` ````), Backspace at a block's start makes a
  paragraph, the `#` menu (its keys before every keymap), chips and stale mentions as
  decorations, value atoms and view blocks as node views. An intersection
  observer subscribes visible atoms while the panel is shown. Equal
  expressions share one subscription. The engine records the leaves read
  on the last evaluation and pulls their stale inputs on sleeping pages.
  Only a changed leaf value invalidates the expression. Scrolling back in
  reads it afresh, as does replacing the document.
- **Modes** (§4.1): Authoring, Hybrid, Exploration, per view (kept in
  `localStorage`); Exploration shows an outline of headings and view blocks.
- **The model.** `<write narrative after>` and `<rewrite block>` in `edit.ts` (in an
  `<edit>` of their own); the manifest's NARRATIVES section; the composer adds where
  the cursor is (block, heading, selection) to the request (§4.2), or says
  "conversation only". A turn's changed blocks are marked; Revert applies the
  inverse block edits as one transaction.
- **Demo.** The showcase adds `lesson`, a tour of the demo with mentions, two live
  values and three view blocks.

Not built: tracked changes inside a block's text (the review is per block); margin
comments, intent blocks and `@iron` lines (§4 options 3–5); `:go` moves and the
narrative clock beyond scroll-to-top; mark targets as relations (§7.1's limit);
remapping targets on paste between documents.

## 9. Shared conversation UI (T3 investigation, 2026-11-03)

**Status:** implemented in the `agent-runtimes` worktree; validation in §9.4.
The user requested substantial study of T3 Code and one chat UI for Model and
Lesson. Studied `pingdotgg/t3code` main snapshot **e68e19d** (MIT), downloaded into
gitignored `.agents/reference/t3code`; no T3 source is copied into Iron.

### 9.1 Decisions from the reference

| T3 source (relative to repository root) | Decision for Iron |
|---|---|
| `apps/web/src/components/ChatView.tsx`, `chat/ChatComposer.tsx`, `chat/ComposerSurface.tsx`, `chat/ComposerFooterControls.tsx` | Separate orchestration, transcript, input surface and provider controls. A bounded readable transcript and bottom composer, not a prompt plus last-result dump. Reimplement in Svelte/Bits UI and Iron tokens, not React/Base UI/Tailwind. |
| `apps/web/src/composerDraftStore.ts`, `chat/useComposerSend.ts` | Scoped drafts and stable turn ids; optimistic user turns, explicit pending/success/failure and restoring failed input without overwriting newly typed text. Mode switching must not recreate a conversation. |
| `apps/web/src/components/chat/ThreadTimeline.tsx`, `MessagesTimeline.logic.ts`, `TimelineAssistantRows.tsx`, `TimelineV2EventRow.tsx` | Typed user/assistant content and separate document-change details. Do not reparse prose to infer runtime success or treat XML as the assistant's primary response. |
| `apps/web/src/components/chat/useTimelineFollow.ts`, `timelineViewport.ts`, `useTimelinePositionRestore.test.ts` | Follow the bottom only while the reader is there; scrolling upward releases follow; explicit Latest action. Keep stable message identity during layout changes. |
| `apps/web/src/composer-logic.ts`, `components/ComposerPromptEditorTiptap.tsx` | IME-safe submit; Shift+Enter remains a newline; retain Iron's Cmd/Ctrl+Enter shortcut. No global keystroke interception from the document editor. |
| `apps/web/src/components/ChatMarkdown.tsx`, `chat/MermaidDiagram.tsx`, `chat/MessageCopyButton.tsx` | Dedicated prose/code/table/media renderers, safe links, copy feedback, lazy visual work. Use a Markdown AST without raw HTML injection; engine-exported SVG is an image, never inserted as executable DOM. |
| `packages/contracts/src/orchestrationV2.ts` | Separate normalized conversation records from provider wire messages and document transactions. Keep provider-specific details behind transport adapters. |

Reference links: `https://github.com/pingdotgg/t3code/tree/e68e19d/apps/web/src`
and `https://github.com/pingdotgg/t3code/blob/e68e19d/packages/contracts/src/orchestrationV2.ts`.
The monorepo also has mobile, orchestration, provider and history layers; those
are not dependencies to port wholesale into Iron. Read the focal modules and
their scroll/composer tests, rather than running T3's whole build.

### 9.2 Components and contracts

- `chat/conversation.ts`: provider-independent turns, status, bounded history,
  content parts and input/scroll policy. No credentials or document ownership.
- `chat/sessions.svelte.ts`: page-session state keyed by engine generation,
  scope, view/source; draft and transcript survive tab/mode changes. Not another
  persistent store; scope durability still belongs to `iron_document`.
- `chat/ChatPanel.svelte`: one shared orchestrator, used by Model and Lesson.
- `chat/ChatTranscript.svelte`, `ChatMessage.svelte`: role-separated turns,
  pending/error state, copy/retry and collapsed edit diagnostics; extension
  snippet for Lesson's Keep/Revert controls.
- `chat/ChatComposer.svelte`: shared input, explicit target slot, provider/model
  controls and connection settings. No fake Stop/streaming controls. (Real
  ones since 2026-11-06: [`agent-streaming.md`](agent-streaming.md).)
- `chat/ChatMarkdown.svelte`, `ChatVisual.svelte`: safe Markdown AST rendering
  and explicit `::view{show=composition focus=#node}` cards with engine SVG
  snapshots and an Open action. No arbitrary model-generated HTML/JS.

Model gets a document-focused conversation. Lesson keeps its ProseMirror editor,
outline, cursor context and block review, passing those through slots/hooks to
the same conversation. Authoring makes the document primary and the transcript
compact; Hybrid gives both space; Exploration makes chat primary with the
document outline available. These are layouts, not provider permission modes.
Switching preserves draft, turns, cursor and pending work. Targets remain
visible; asking to discuss must be allowed to produce prose without an edit.

Bounded recent messages accompany each request; current document context is
read fresh. The legacy `__iron.ask` edit contract remains the default; chat
requests explicitly allow prose-only replies. Existing atomic/stale-version
checks still govern any edits. Browser/native adapters use the same options.

### 9.3 Deliberate follow-ups

Real token streaming and end-to-end Stop (built 2026-11-06,
[`agent-streaming.md`](agent-streaming.md)), provider-native session resume, durable
chat records, virtualized/paged long histories, attachments, math/Mermaid,
arbitrary interactive artifacts and queued/steered requests require separate
runtime/storage work. Do not imply those features exist through decorative UI.
Hybrid's adjustable split and context-driven layout defaults remain follow-ups;
this slice preserves the existing mode behavior and shares its conversation.

### 9.4 Built and verified

- Model and Lesson use the same `ChatPanel`, transcript, composer, message,
  Markdown and visual renderers. Lesson contributes only its explicit write
  target and block-review snippet. Prose stays in ProseMirror; chat state is
  page-session UI state, keyed by engine generation, scope and narrative source.
- Drafts and conversations survive mode/tab changes. Authoring keeps the editor
  primary with a compact most-recent turn; Hybrid shares space; Exploration
  shows the conversation and outline. Cursor identity survives all three.
- Markdown uses `marked` tokens rendered by Svelte, not raw HTML injection.
  Code examples cannot become executable edits. Links reject unsafe schemes;
  external images require a click to load. Composition cards export passive
  SVG snapshots, with Open and Refresh, and revoke blob URLs on disposal.
- Chat accepts prose-only replies; legacy edit-only calls are unchanged. The
  last 12 history messages are bounded to 48,000 characters in total. A failed
  edit's repair cannot report success merely by returning prose. Edits still
  pass through the existing validation/version/transaction path.
- Revert refuses to replace a narrative if it has changed since that model
  reply, preventing a review action from overwriting newer human prose.
- `bun test tests/`: **40 pass**. `bun run check`: **0 errors / 9 existing
  warnings**. Web and native-mode frontend production bundles and strict bridge
  type checking pass. Native bundling is not native runtime/package validation.
- The existing `narrative.txt` run-iron smoke also passes against worktree port
  5175, including typing/undo, mentions, live values, linked views, all modes,
  block review/revert, stale references and durable prose after reload; no page
  errors. Its expected output is unchanged.
- `.claude/skills/run-iron/chat-ui.ts` passes in **worker and main** modes:
  Markdown/table/code/visual rendering, unsafe content, multi-turn context,
  scroll-follow release/Latest, IME, separate drafts, mode/cursor continuity,
  discussion without mutation, review/revert/conflict and failed-input recovery
  without overwriting a newer unsent draft. Screenshots inspected for Model,
  Authoring, Hybrid and Exploration, under gitignored `.agents/chat/`.
- **Real Codex, worker:** a prose-and-visual reply left the document unchanged;
  a subsequent shared-composer request created a validated named rectangle.
  Both completed with no page errors. Provider process authentication stays
  local; no provider credentials enter chat history.

### 9.5 Composer and transcript look, after T3 Code (2026-11-07)

A second pass on T3 Code (pingdotgg/t3code `main`: `ComposerSurface`,
`ComposerControl`, `ComposerModelEffort`, `TimelineUserMessageRow`,
`MessagesTimeline`), restyled in Iron tokens; nothing copied.

- Composer: one 16 px-radius surface (736 px column). The text field grows
  with its text from two lines to 208 px, then scrolls; no resize handle. The
  key hint line is gone (Send's tooltip carries it).
- Footer: quiet 28 px ghost controls (runtime, model and effort, settings),
  then a round Send that becomes Stop while this conversation's turn runs.
  Stop moved there from the work log. `ModelEffortPicker.svelte` is a Bits UI
  dropdown with radio groups: models left, the model's effort levels right
  (agent-runtimes.md §2).
- Transcript: the user's text is a right-aligned bubble (max 80 %) with the
  target under it; the reply is plain 14 px text with no role header; message
  actions dim until hover; "Latest" is a pill above the composer.
- Fix: the transcript stopped following when content grew (an image loading)
  as a scroll event fired; only an upward scroll now releases following.
- Enter sends, as T3's (Cmd/Ctrl+Enter still does); Shift+Enter or Alt+Enter
  is a new line; never during IME composition (also WebKit's keyCode 229).
- Dictation: text set without an `input` event (accessibility insertion, as
  dictation apps may use) showed in the field, but Send stayed disabled and
  Enter sent nothing and cleared it. The composer now takes the field's text on
  `selectionchange`, blur and before sending; `chat-ui.ts` covers it. Cmd+V
  paste already worked (Chrome, verified).
- Evidence: `bun test tests/` 85 pass; `bun run check` 0 errors; `chat-ui.ts`
  worker and main; fast smoke six assertions, no page errors; screenshots of
  the menu in light and dark at 2×.

### 9.6 Chat history (2026-11-07)

- Each chat panel keeps a list of conversations: the Model panel per source,
  and each narrative's chat. The header shows the current one's title (its
  first request); it opens the panel's chats, newest message first, with New
  chat and Delete this chat… (confirmed in a dialog; the document keeps what
  the chat changed). A New chat button sits beside it. Each conversation keeps
  its own unsent draft and, for a narrative, its block reviews.
- Saved with the scope as `chats.json` beside `workspace.json`: workspace state,
  never in the document or its undo. Read once per scope; written 400 ms after
  a turn ends, a chat is opened, started or deleted, a review is kept or
  reverted, and when the tab is hidden. Nothing is written until the read
  succeeds, so a failed read never overwrites the saved history. Running turns
  are saved when they end; at most 50 conversations per panel. A read-only tab
  (scope open elsewhere) saves nothing. An unsaved page (`?demo`) and the native
  build (memory scope storage) keep chats for the session only.
- Code: `src-ui/chat/history.ts` (format, titles, merge; unit-tested),
  `sessions.svelte.ts` (store), `ChatThreads.svelte` (header).
- Evidence: 90 bun tests (5 new); `chat-history.ts` against a saved scope;
  `chat-ui.ts` worker and main; fast smoke; `narrative.txt` no page errors.

Vite's cache now lives in root-relative `.agents/vite`, so worktrees using
shared installed dependencies do not overwrite each other's optimizer cache.

Integration validation 2026-11-04 incorporates main `fcba711` and freshly builds
both wasm backends. All 45 JS tests, frontend/bridge checks, web/native-mode
frontend bundles, worker/main chat and agent fixture tests, pairing/rotation,
fast/broad smoke and `narrative.txt` pass without page errors. Earlier live Codex
evidence above is from 2026-11-03; no new paid inference was needed. Logs and
fixture evidence are retained in `.agents/agent-runtimes-validation/` in the main
checkout. Native packaging and live Claude validation remain pending. Native CSP
permits passive blob snapshots and opt-in HTTPS images; native frontend wiring
does not imply a packaged-native test. Nothing is pushed.



## Chat spacing and Hybrid resizing (2026-11-16)

Authoring keeps the shared conversation components, with a quiet borderless chat
header and 20 CSS px of inset around the rounded composer. The outer conversation
divider is removed in this mode. The global Settings button has a 32 px hit target,
rounded hover treatment and a title.

Hybrid has a horizontal splitter between the document and conversation. Drag it
up to enlarge chat history or down to enlarge the document. It supports Up/Down,
Home/End and Enter to restore the 60/40 split; double-click also resets it. Its
ratio stays in the mounted panel across layout-mode changes; it is session UI,
not a document edit. Minimum heights keep the composer and document usable.

Validation: `chat-layout.ts` passes at DPR 1/2, covering dragging, keyboard
bounds/reset, mode switching, compact spacing and light/dark captures. Frontend
checking has zero errors; fast smoke retains all six assertions and no page errors.

Spacing follow-up: all chat modes now share the same 20 CSS px composer inset,
10 px upper gap, 20 px bottom gap, and borderless inset chat header. Switching
between Authoring and Hybrid preserves the composer’s width and bottom edge.
`chat-layout.ts` checks those positions at DPR 1/2.

Composer size follow-up: reduce surrounding spacing to 75% of the previous
values: 15 px sides/bottom, 7.5 px above the composer, and 6 px above the chat
header. All modes retain matching spacing, giving the composer more room.

## 10. Steps: words that change the picture (2026-12-30)

How a text relates to seconds is settled in [steps-and-time.md](../notes/steps-and-time.md). This is what is built. It replaces words that played clips of one long timeline (29 December), where the order
stood twice, in the text and in time, and no story had a beginning of its own.

**A step is a thing of its own in the document, and words link to it** ([steps-in-the-document.md](steps-in-the-document.md), since 2026-12-31): a line has steps, a step has changes. The line is the order. There are no seconds in it.
In markdown a link says what its step changes, and to what: `:go[The gap closes]{#4F gap=1 bar.fill=#dd3333}`; without an id it is a new step, `{#4F}` alone is a link more, and `::step{gap=2}` on a line of its own is a step without words.

| Question | Decision | Why |
|---|---|---|
| What can be changed | any leaf with a value of its own, named as on the page: a param, `part.input`, `shape.property`; and `time=`, the page's own timeline up to a time or the end of a clip | One names what one sees. What a formula works out is refused, with the reason |
| What stands at a step | **the document, and all that the text changed up to there**, worked out and never stored (`reading.rs`, `line.rs`) | Put a step elsewhere in the line and what happens goes with it; words that are moved change nothing. Going back is exact |
| A change over several steps | `over=` a later step, by its id or its name (`as=`); or a step with others in it | A ball rolls from the first sentence to the last and turns red on its way |
| What goes back again | `until=` a later step, in which it goes back to what lies beneath by then; ends of their own for each change: `{x=3; engine=true until=off}` | An engine runs meanwhile, by a clock of its own |
| A number that means nothing | gets a name, on the param or the input: `names: { melting: 1687 }`, then `heat=melting` | It is written once, where it belongs |
| How long a step is shown to happen | a moment (0.9 s), or as long as the slowest input in it needs, which can have a `pace` | It is not the text's to say |
| Where it goes in the graph | a producer's signals, above the document and its clips and beneath a hand. Changes are layers: each lies over what is beneath it by its weight: it comes, and goes | One formula, whatever overlaps |
| What a person changes meanwhile | where the text has set any of what one drag, number or press changes, all of it is **tried**: seen, kept with the reader and not saved, until a later step takes it or they go back. Else it is saved. Undo takes back what was done last. What an agent writes goes beneath the text | One action, one outcome; nothing is saved where it is not seen |
| A view block | says which page is meant, and what stands there: `::view{show=springs pitch=2}`, at once | A story begins where it says |
| The text is edited while it is read | the reader stays in the step they were in, wherever that is now, or at the end of the last one before it that is there, and the page has what the text says now. A story is made once, with the nodes it was made of, and made again when a transaction touches one of them; the panel is told where the reader is | One owner of the place: the store |
| A page's time | worked out: what was tried (the ruler, play), or what the text says (0 until it does), or that of the page it is shown in, or its own. Its own clock is not touched | The same place is the same picture, and there is nothing to put back |
| A colour of the theme | cannot be set by a step yet, nor taken away from a shape that has one: the error says so | `@accent` is a formula, and signals lie only over values |
| Reading | scrolling on goes through the steps, back stands at the one before; a press plays; **a drag along the words goes through them**, to and fro, over the end of one into the next | Position in the text is what one scrubs |
| Names or ids | an agent and markdown use names; the document keeps ids | A thing can be called something else |
| Words that are deleted, copied, or cut in two | links, and nothing else: the step stays, as a dot in the text if no words tell it, and still happens. To take it away is an act of its own | A text can be written anew, and two can tell one line |
| Two texts of one page | the one read last has the page | |

**The timeline of a text** (`StepsTimeline.svelte`): the ruler counts steps, a row for each thing that changes, blocks that lie across steps and may overlap, chapters and paragraphs as brackets.
Drag a block's end to have it done with another step, or, if it goes back, to have it do so there. ← → a step, ↑ ↓ a paragraph. The page's own timeline, in seconds, is one press away.

**Agents** (`code-tools.ts`): `tx.createNarrative(name, markdown)` in the transaction that makes the page, `tx.setNarrative`, `iron.narrative(name)` with its steps and changes, and
`tx.preview({ shots: [{ source, narrative, step }] })`, a picture of a step before anything is committed. A name that finds nothing is an error of the commit.

**Used by** the demo's texts over the page "iron" (`map/`). Checked by `iron-map.ts`, `steps.ts` (what happens to a reader while things are edited, closed, copied and pulled) and `core/iron_document/tests/{narrative,steps,trying}.rs`.

**Not built:** giving steps time, ties between lines, sound; making a step from what one just did on the page; claims, goals, observations.
