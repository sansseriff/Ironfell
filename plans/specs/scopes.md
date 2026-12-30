# Scopes: durable local storage and global identity

**Status:** Approved 2026-11-02: the user accepted every default in §2 and §9.
**Phases 1–2 done 2026-11-02** (§10, with the deviations); **phase 3 done 2026-11-03** (§10.1); phases 4–5 not started.
**Replaces:** the project-container section of
[`clipboard-and-assets.md`](clipboard-and-assets.md) §6.
**Background:** [`../notes/narrative-layer-and-storage-primitives.md`](../notes/narrative-layer-and-storage-primitives.md)
§2.2 (scopes, and projects as views) and
[`../notes/projects-labs-and-server.md`](../notes/projects-labs-and-server.md) §2 and §6
(meaning versus ownership; build the single local project first with real seams).
The store's rules are [`document-spine.md`](document-spine.md) §5–7.

---

## 1. What this is for

Today the app boots into the demo on every reload, and saving downloads one JSON file
(`document_client.svelte.ts`, `download()`). Nothing persists except the dock layout and
settings in `localStorage`. This spec makes work survive a reload and gives every node
an identity that means something outside its file.

A **scope** is the unit with one op log, one permission set and one history: what
today's `iron_document` document already is, made durable and named. Projects,
notebooks and lessons are *views* over scopes (the note's §2.2) and are not built here.

**In scope:** a scope id; durable storage in the browser (snapshot plus op log); boot
into the last scope; a small menu to create, open, rename, duplicate, delete, import and
export scopes; the dock layout saved per scope; an assets directory.

**Out of scope, deliberately:** a server, sync, collaboration, permissions between
people, a database, partial loading. Browser storage is the right home for now and is
not scalable; §8 lists the few constraints that keep the later designs open, and
otherwise nothing is built for them.

## 2. Decisions

| # | Question | Decision | Why |
|---|---|---|---|
| D1 | Scope id | a random 128-bit id, written as 26-character Crockford base32 (ULID-style, so ids created later sort later), with a short prefix in views | Random ids need no coordination, so a future server or another device can mint them. Time-ordered text makes directory listings readable |
| D2 | Node ids | a node id is a **client** and a **counter**, both per scope (schema 12, 2026-11-12); a global reference is the pair (scope id, node id) | Clients editing one scope at once mint ids without asking anyone, as in Figma. Client 0 is local, for a scope no server has handed client numbers out for, and its ids print as before (`#a3`); another client's print as `#4_a3`. The server hands a number to each client it syncs with (§3.4) |
| D3 | Cross-scope references | representable in v1, resolved later. A relation endpoint may name another scope; an unresolved endpoint is a normal state, drawn as a placeholder | Libraries (component-model phase 5) and the narrative layer both need references across scopes. Making "not loaded" ordinary now is the same mechanism streaming needs later (§8) |
| D4 | File format | schema 9 adds `"scope": "<id>"` and `"name"` to the header. An imported file is given a fresh scope id. **Only schema 9 loads** (2026-11-02: no saved files from earlier versions exist, so the migrations for 1–8 were removed) | One field; no migration code to keep |
| D5 | Storage API | OPFS (the Origin Private File System), through the async `navigator.storage.getDirectory()` API, behind a small `ScopeStorage` interface | `localStorage` holds about 5 MB of strings and blocks the main thread; OPFS is files, large, and works in both the worker and the main thread. IndexedDB would also work; files map directly onto snapshot plus log |
| D6 | Layout on disk | one directory per scope holding versioned snapshot files, the log as one small segment file per batch of transactions, metadata, the workspace and assets (§4) | Spine §7 already describes a snapshot plus newline-delimited JSON of transactions. Separate files avoid OPFS's costly appends and its uneven support for renaming (§4.2) |
| D7 | Who writes | the TypeScript host, beside the engine (the worker when the engine runs there). Rust provides the snapshot and the committed transactions; it does not touch storage | Keeps `iron_document` free of I/O and of the browser; a server-backed storage later implements the same interface |
| D8 | Undo across reloads | not in v1. The log is persisted for durability and provenance; the undo stack is cleared after a reload's replay | Persisted undo needs gestures and session state in the log. It can come later without changing the format |
| D9 | One scope per what? | in v1 each thing a user creates is one scope ("a project is one scope with everything pinned") | The simplest case of the views model. Views spanning scopes come with the narrative layer |
| D10 | Workspace tier | saved per scope, beside it (`workspace.json`), replacing the global `iron.workspace.v1` key | Answers the panels-and-session open question in favour of "beside it per user". Locally there is one user |
| D11 | Boot | open the last scope. With no scopes, create one from the demo. `?demo` opens a fresh, unsaved demo scope, so the smoke script stays deterministic | The demo stops being the only thing the app can show, without breaking the regression suite |
| D12 | Assets | `assets/<sha256>` inside the scope directory, referenced by hash from facets, garbage-collected by reachability at compaction | The bundle sketch in clipboard-and-assets §6; unblocks clipboard phase 4 (images, drag and drop) |
| D13 | Export | download the snapshot JSON as today when a scope has no assets; a zip of the directory when it has some | No new format for the common case |

## 3. Identity

### 3.1 Scope ids

`ScopeId` is a new type in `iron_document` (`id.rs`): 128 bits, minted by the host
(`host_services`, which already makes origin tokens) and passed into the store. It is
rendered in full in files, and as a short alias in views where ambiguity allows (the
model's XML view, inspectors).

`DocumentOrigin` (`document_bridge/mod.rs`), today a fresh token per load, becomes the
scope id. The copy rule in `iron_document::copy` then gains a meaning across reloads: a
fragment pasted back into the scope it was copied from keeps its references even after
a reload. A fragment pasted into another scope freezes them as now; turning them into
cross-scope references instead is a later option (§9).

### 3.2 Global references

A reference inside a scope stays a bare node id (`#a3`), exactly as now. A reference to
another scope is `{"scope": "<id>", "node": "#a3"}` in a relation endpoint. Proposed
text form for views and the model: `#a3@<alias>`, where `@<alias>` is the short scope
alias. (The narrative note uses `@name` for states; that syntax is a sketch and can
change.)

Resolution in v1: if the target scope is the open one, resolve normally; otherwise the
endpoint is **unresolved** and the bridge draws a placeholder. No v1 feature creates
cross-scope references except import tests; libraries and narratives will.

### 3.3 Schema 12

```json
{"schema": 12, "scope": "01JC8Z3V5Q4M7W2N6R0T9X1K8E", "name": "Fiber coupling",
 "next_ids": {"0": 41, "4": 3}, "next_rels": {"0": 7}, "version": 812,
 "nodes": { … }, "facets": { … }, "relations": [ … ]}
```

`next_ids` and `next_rels` hold each client's next counter (base62 client, as ids
print it); a client with no entry is at 1. They outlive deleted relations, so an id is
never handed out twice. Which client this copy mints as is not saved: the store starts
at 0 and the sync client sets it with `Store::set_client`.

### 3.4 Client numbers

The server hands each sync connection a client number that is unique in the scope and
never 0 (iron-platform). A client number is up to 21 bits and a counter up to 40
(`id.rs`). The creates a client sends are checked against that client's own counter, so
two clients' creates never collide.

Loading a file is an import: the caller supplies a fresh scope id and a name (the file
name). Only the current schema loads; the readers and migrations for schemas 1–8 were removed
(2026-11-02), since no saved files from earlier versions exist. A later format change
bumps the schema and drops the old reader the same way, until there are files worth
keeping.

## 4. Storage

### 4.1 Layout

```
<OPFS root>/iron/
  index.json                        scope ids, names, last opened, schema
  scopes/<scope id>/
    meta.json                       name, created, modified
    snapshot-<version>.json         the canonical document (schema 9); normally one
    log/<first version>.ndjson      one segment per batch of committed transactions
    workspace.json                  dock layout, each view's pan and zoom
    assets/<sha256>                 binary assets by content hash
```

`index.json` is a cache of the `meta.json` files and can be rebuilt by listing
directories.

### 4.2 Writing

1. Each committed transaction is written to the log. The store's `History` already
   keeps every applied transaction, undo and redo included, in a log bounded by a
   horizon, and its comment names "the append-only file" as the durable log; the feed
   in §5 hands the host whatever is newer than the last version it wrote.
   Transactions are already `Serialize`. Writes are batched: on idle, at most every
   ~500 ms, and immediately on `visibilitychange` to hidden and on `pagehide`. **Each
   batch is a new segment file**, `log/<first version>.ndjson`. An OPFS writable commits
   atomically when closed, but appending to an existing file copies it first, so
   segments keep each write small and whole.
2. **The feed must keep up with the horizon.** `History`'s log keeps only the last 200
   transactions (`DEFAULT_HORIZON`). The host drains the feed every frame it receives
   events; if it ever finds a gap (the oldest transaction offered is newer than the last
   one written), it compacts at once, so nothing is lost: the snapshot holds the state
   the missing transactions produced.
3. **Compaction** writes a new snapshot when the log passes a threshold (2 MB or 2,000
   transactions), on explicit save, and when switching scopes. It writes
   `snapshot-<version>.json`, then deletes the older snapshot and the segments it
   covers. No rename is needed: a crash at any point leaves at least one whole snapshot,
   and segments older than the newest snapshot are skipped and later deleted.
4. History retention: v1 keeps only the tail since the last snapshot (§9).
5. The session tier and expanded nodes are never written, as today. Session changes
   (`apply_session`) do not bump the document version and are not in `History`, so the
   log holds content changes only.

### 4.3 Loading

Read the newest snapshot that parses, `Store::load` it, then `Store::replay` the
transactions in the segments, in version order, skipping any not newer than the
snapshot. `replay` applies each transaction's recorded and derived ops without solving
(CS §7), so a reload reproduces exactly what was saved; it is already tested
(`tests/constraints.rs`, `tests/spine.rs`). A transaction that fails to replay stops the
replay, keeps what loaded, moves the remaining segments to `log-broken-<time>/`, and
reports it. The scope is never silently discarded.

`replay` pushes each transaction onto the undo stack, so after loading, the store's
history is cleared (a new `Store::clear_history`), giving D8's consistent "undo starts
empty" rather than undo reaching back only as far as the last snapshot.

### 4.4 Two tabs on one scope

Two tabs writing one log would interleave versions and corrupt it. Each open scope
holds a Web Lock (`navigator.locks.request("iron-scope-<id>")`). A second tab opening the
same scope gets it read-only, with a notice and an "open here instead" action that asks
the first tab to release it.

### 4.5 The interface

```ts
interface ScopeStorage {
  list(): Promise<ScopeMeta[]>;
  create(meta: ScopeMeta, snapshot: string): Promise<void>;
  read(id: ScopeId): Promise<{ snapshot: string; log: string[]; workspace?: string }>;
  append(id: ScopeId, transactions: string[]): Promise<void>;
  compact(id: ScopeId, snapshot: string, version: number): Promise<void>;
  writeWorkspace(id: ScopeId, json: string): Promise<void>;
  putAsset(id: ScopeId, bytes: Uint8Array): Promise<string>;   // returns the hash
  getAsset(id: ScopeId, hash: string): Promise<Uint8Array | undefined>;
  remove(id: ScopeId): Promise<void>;
}
```

The web implementation is OPFS, developed and tested on Chromium. A memory
implementation serves tests and `?demo`. No filesystem implementation for Tauri: the
native build's WKWebView has OPFS too (§10.4), so it uses the web implementation, and
when a server arrives local storage becomes a cache in front of it (§8) on both, with
the interface where a server-backed implementation plugs in.

Request persistent storage (`navigator.storage.persist()`) on first save, so the browser
does not evict scopes under storage pressure, and show `navigator.storage.estimate()`
in the scope menu.

## 5. Engine calls

Following the typed protocol (new call: an `engine_api` function, a dispatch arm, then
`bun run protocol`):

| Call | Does |
|---|---|
| `scope_open(id, snapshot, log[], read_only)` | load and replay; set the scope id; replaces `document_load` for scopes |
| `scope_import(text, id, name)` | load any readable schema as a new scope |
| `document_save` | unchanged, now writes schema 9 |
| a committed-transactions event | the host's feed for appends: the serialised transactions since the last event, with their versions |
| `scope_info` | id, name, version, transactions since the last snapshot |

`document_load` stays for tests and the smoke script.

## 6. The document's controls

Revised 2026-12-22 (user: the one popover holding navigation, files, sharing, other documents and
the account was bad UX). Each concern has its own place, as in Figma, in the tab bar along the top
and the left rail, since the shell has no title area. The first version is §10.1.

| Where | What | File |
|---|---|---|
| Top left | Home, back to every scope. Then the open document's name, whose menu acts on it: Rename, Duplicate, Export, New, New demo, Import, Delete | `ScopeMenu.svelte` |
| Beside the name | A badge **only when something needs the person**: Offline, Signed out, Not syncing, View only, Read only. Click for the reason and what to do. A live, saved document shows nothing | `ScopeMenu.svelte` |
| Top right | An avatar for each other person here, ringed in their cursor's colour. Click to follow. Then **Share**: who can open the document, and a link to it | `People.svelte` |
| Foot of the left rail | You: your account and Sign out, or Sign in. Settings below | `AccountButton.svelte` |

- Other documents, their sizes and the storage used are the scopes page's alone.
- A link replaces the scope id and "join by id": a shared document's address opens it.
- Home leaves with unsent edits in the outbox, and the browser asks first. Sign out refuses instead.
- A shared document has no Delete here, since that would remove only the local copy.
- Avatars take names from `GET /api/scopes/{id}/people`. A server without it gives "Guest N".

## 7. Phases

| Phase | Builds | Exit |
|---|---|---|
| **1. Identity** | `ScopeId`; schema 9 header; import of ≤ 8 as a new scope; `DocumentOrigin` from the scope id | Rust round-trip and migration tests; every golden view unchanged; smoke unchanged |
| **2. Durable scopes** | `ScopeStorage` over OPFS and memory; transaction feed; segments, compaction, load with replay; `Store::clear_history`; the per-scope lock; boot into the last scope; `?demo` | Edit, reload, see the edit; kill the tab mid-edit and lose at most the last batch; a second tab opens read-only; a Rust test that load + replay of a saved log equals the live store (including after undo and redo); a JS test of segments, compaction and a gap in the feed; `drive.ts`'s default URL gains `&demo`, so scripts that reload still see the demo, and the smoke passes |
| **3. The scope menu** | New, open, rename, duplicate, delete, import, export | Driving script covering each action; `SKILL.md` updated |
| **4. Workspace per scope** | `workspace.json`; each view's pan and zoom (the panels open item) | Switching scopes restores each one's layout and views. **Done 2026-11-04 (layout; pan and zoom not yet), §10.3** |
| **5. Assets** | `assets/<sha256>`, `putAsset`/`getAsset`, reachability GC at compaction, zip export | Unblocks clipboard-and-assets phase 4 |

Phases 1–2 are the core and are worth doing together; 3–5 can follow in any order.

## 8. Keeping later designs open

**When a server exists, local storage stays, with a different job.** Server-backed
editors commonly keep a browser copy (Figma's local cache for edits made offline,
Notion's WASM SQLite on OPFS as a cache, Linear's and tldraw's IndexedDB stores): the
server holds the truth, the browser holds a cache and an outbox. This design maps onto
that directly: the snapshot becomes the cached copy, the log segments become the outbox
of transactions the server has not yet acknowledged, and reconnecting sends the tail and
receives what others wrote. So the work here is kept, but nothing beyond Chromium's OPFS
is built for it.

Large or complex scopes may eventually have to be **streamed**: loaded in part,
depending on what the narrative is at or what is on screen. A server and sync come
later too. This spec builds none of that, but keeps to five constraints so none of it
is ruled out:

1. **Identity never encodes location.** A row can be named, fetched and cached alone
   (scope id + node id). Already true of node ids; scope ids keep it true across scopes.
2. **"Not loaded" is an ordinary state.** Unresolved cross-scope endpoints are drawn as
   placeholders, not treated as errors (D3). Partial loading inside a scope would reuse
   the same state.
3. **The log is per scope, append-only and versioned.** Sync later ships log tails;
   nothing here assumes the local copy is the only one.
4. **Storage is keyed by scope and async**, with no call that means "everything".
5. **Assets are content-addressed and fetched on demand**, as fonts already are
   (`text.md` §4).

What streaming would additionally need, so it is recorded rather than designed: a
loading unit smaller than a scope (a composition subtree, a chunk as in
`render-cache.md`, or "what a narrative position needs"), and ops that apply to a
partially loaded store. The second is the hard part, and is a reason to keep scopes
reasonably small until then. [Large documents](large-documents.md) now designs both, with measured sizes.

## 9. Settled defaults and remaining questions

Settled for v1 (user, 2026-11-02, accepting the proposals):

1. **History retention:** only the tail since the last snapshot. Keeping old segments
   as provenance waits for a notebook view that reads them.
2. **Persisted undo:** no (D8).
3. **Pasting between scopes:** references freeze, as now.
4. **One open scope at a time.** Unresolved cross-scope endpoints show as placeholders.
5. **The scope alias:** the first characters of the id that are unique among local
   scopes.
6. **The demo:** "New from demo" copies the demo into a new scope; templates in general
   come later.

Still open, not blocking phases 1–2:

- How old segments would be kept if provenance becomes wanted, and their size limit.
- Whether pasting between scopes should create cross-scope references once two scopes
  can be open.

## 10. Done: phases 1–2 (2026-11-02)

**Rust.** `iron_document::ScopeId` (`id.rs`): 128 bits as 26 Crockford base32
characters, case-insensitive, `I L O` read as `1 1 0`. `Document` carries an optional
scope; schema 9 writes `"scope"` second in the header, and a file without one loads with
none. `Store::set_scope` (not an op: no version bump, no history), `Store::clear_history`,
and `Store::log_since(version)`, which returns the logged transactions after `version`
or `None` when the horizon has dropped some. Engine calls (`engine_api.rs`):
`scope_open(id, snapshot, log, read_only)` loads, replays each line newer than the snapshot with
`Store::replay` (no solving), stops at the first that fails or does not follow on,
clears history, names the scope and queues the store; `scope_assign(id)` names what is
open (or the load waiting to install); `scope_log(since)` is the feed. `PendingLoad`
holds a `Store`, so replay happens before the swap. `DocumentOrigin` is `scope:<id>`
whenever the document has a scope. Tests: `tests/scopes.rs` (5).

**Shell.** `src-ui/runtime/scope_storage.ts`: `ScopeStorage`, OPFS and memory
implementations, `newScopeId` (48 bits of time, then random, so later ids sort later).
`src-ui/runtime/scopes.ts`: the `Scopes` controller. It boots into the last scope, or
makes one of the demo once the showcase is in. It writes each batch (~500 ms after a
change, and at once on `visibilitychange` to hidden and on `pagehide`) as one segment,
and compacts at 2,000 transactions or 2 MB, on a gap and when switching scopes. A
failed replay sets the segments aside and snapshots what loaded. It holds a Web Lock
per scope: a second tab is read-only, and `takeOver()` steals the lock and reopens.
Wired in `document_client.svelte.ts`; `__iron.scope()`, `__iron.flush()`,
`__iron.undo()`. Tests: `tests/scopes.test.ts` (7, a fake engine), `scopes.txt`
(run-iron), and the full smoke with `&demo`.

**Deviations from the text above:**

1. **The name is in `meta.json`, not the header** (D4 said both). Renaming is not a
   document change, and a header field would have to change without an op. The header
   carries only the id.
2. **The controller runs on the main thread**, beside the document client, not in the
   worker (D7). It reaches the engine through the existing document calls in either
   runtime; OPFS's async API works on both threads. It can move into the worker if
   snapshot strings crossing `postMessage` ever cost too much.
3. **The feed is pulled, not pushed** (§5): `scope_log(since)` on each `stateChanged`,
   batched, instead of a committed-transactions event. `scope_info` is folded into it
   (scope, version, count). `scope_import` is `scope_open(fresh id, text, [], false)`.
4. **Opening a `.json` makes a new scope** (D4). A plain `document_load`
   (`__iron.load`, as the smoke and tests use) replaces the open scope's contents: the
   controller sees the scope change in the feed, names the new document with the open
   scope's id and writes a snapshot.
5. **A settings restart reopens the scope from storage** after a flush, instead of
   carrying a save into the new engine. The controller pauses meanwhile, because the
   new engine briefly holds the demo.
6. **Read-only does not block editing.** Edits in the second tab apply but are not
   saved, and `scope.notice` says so. Nothing shows the notice or the "open here
   instead" action yet; that is the scope menu (phase 3).
7. **`index.json` holds only `{last}`.** `list()` reads each scope's `meta.json`.
8. **No older schemas.** D4 and §3.3 first kept the migrations for schemas 1–8; the
   user removed backwards compatibility (2026-11-02), so `serial::load` reads schema 9
   only and refuses the rest. The two migration tests in `shapes.rs` and the old-schema checks in `definitions.rs` and `spine.rs` went with it.
9. **Setting broken segments aside copies them** into `log-broken-<time>/` and removes
   the originals; no directory rename.

**Limits.** The flush on `pagehide` is asynchronous and best effort, so killing a tab
loses at most the batch window (~500 ms). `navigator.storage.persist()` is requested
when the first scope is created; the estimate display waits for the menu.

### 10.1 Phase 3, the scope menu (2026-11-03)

Built: `src-ui/views/ScopeMenu.svelte`, at the left of the top-left tab group's header
(dockview's prefix header action, shown by the group at the window's top left), since
the shell has no title area. `Scopes` gained `list` (with sizes), `estimate`,
`create(kind)`, `open`, `rename`, `duplicate`, `remove` and `exportText`;
`ScopeStorage` gained `size` and `estimate`. A new engine call, `scope_template(kind)`,
returns a starting document built in a fresh store: `empty` (a `main` 2D composition, a
library and a model) or `demo` (the demo scene and the contexts showcase).

Deviations and choices:

1. **Two News**, *New* (empty) and *New demo*, as buttons rather than a submenu.
2. **Delete asks once in place** (the bin becomes "Delete?") rather than a dialog.
   Deleting the open scope opens the most recently modified other one, or a new empty
   scope when none is left. A scope another tab holds is refused.
3. **Import takes `.json` only**: bundles (`.zip`) wait for assets (phase 5). Export is
   the existing download, named after the scope, written after the pending log.
4. **Duplicate** writes the open scope first, so the copy and the original both hold
   its latest state; the copy is opened.
5. **Rename applies to the scope the menu opened on**: a blur after a switch does not
   rename the scope switched to (a bug found by the driving script).

Tests: `tests/scopes.test.ts` (9, two new: the menu's actions; deleting a scope open in
another tab); `.claude/skills/run-iron/scope-menu.txt`.

### 10.2 The scopes page (2026-11-03)

Asked for by the user: a page listing the scopes, separate from the editor, which loads
the engine only once a scope is chosen (as a project picker does).

- **Two pages in one SPA**, routed by the query (`src-ui/route.ts`). The app is plain
  Vite + Svelte, not SvelteKit; a migration was discussed and deferred, and query
  routing keeps static hosting under `/Ironfell/` and the native build unchanged.
  `main.ts` mounts `ScopesPage.svelte` or `App.svelte`, each a dynamic import, so the
  scopes page fetches neither the engine's code nor its wasm.
- **URLs.** No scope: the scopes page. `?scope=<id>`: the app on that scope (gone: back
  to the page). `?scope=last`: the last one, or a new demo (the old boot, kept for
  scripts and bookmarks). `?new=demo|empty`: make one. `&export`: download it once
  open. The address follows the open scope (`replaceState`), so a reload or a copied
  link reopens it. Ephemeral pages (`?demo`, the benchmarks, the native build, no OPFS)
  are always the app, as before. Other parameters carry over between the pages.
- **`ScopeLibrary`** (`scopes.ts`) is the page's storage-only half: list with sizes,
  rename, delete (refused while another tab holds the scope's Web Lock, which the row
  shows), import (`.json`, the id assigned when the app opens it), duplicate (the
  snapshot plus its log as one segment) and export (the snapshot, when there is no log
  since; otherwise the page opens the app with `&export`, which replays and downloads).
  Making a scope from a template needs the engine (`scope_template`), so *New* and *New
  demo* open the app with `?new=`.
- **`Scopes.boot`** takes the URL's target; **`Scopes.close`** writes, compacts and
  releases the open scope. The in-app menu's **All scopes** uses it before going to the
  page. The in-app menu keeps its list for switching without leaving the editor.
- **Look**: Bits UI (Button, DropdownMenu, AlertDialog) with the shared `Button`,
  `TextInput` and Inspector styles, Lucide icons.
- **Warming the engine** (asked for by the user): once the page is idle,
  `warm_engine.ts` picks the backend (`chooseBackend`), fetches and compiles its wasm
  (`prefetchWasm`, a one-shot slot in `wasm_loader.ts`; `compileStreaming` with a
  buffered fallback) and imports the app's code. Opening a scope from the page swaps
  to the app in place (`openApp`: `pushState`, unmount, mount), so the next
  `WasmLoader` posts the compiled `WebAssembly.Module` (cloned, not transferred) and
  the worker only instantiates it; the wasm is fetched once. Back from the app reloads
  the page, since the engine cannot be torn down in place. Skipped under Save-Data.
  `vite-plugin-preload` was removed: it put every chunk in `index.html`, so the page
  would have fetched the whole app up front. Measured in dev on localhost, the gain is
  within noise (the download is free there); on a real connection it is the wasm's
  download (about 4.6 MB brotli shipped) and its compile.

Tests: `tests/scopes.test.ts` (11: boot targets and `close`; the library's operations);
`scopes.txt` now starts on the empty page and opens a scope from it; `scope-menu.txt`
ends with All scopes; `narrative.txt`'s reloads use `&scope=last`.

### 10.3 Phase 4, layouts per scope (2026-11-04)

Asked for by the user after a new empty scope opened with the demo's Pendulum tab,
where tools drew previews that committed nowhere (the view had no composition, so
`pen.rs` `drop_target` returned none): the demo's tabs are the demo document's, not
the app's. Built with it, also asked for: making and naming compositions from the UI.

- **The engine starts empty.** `demo::queue_demo_scene` is gone from `Startup`, so the
  demo no longer runs before a stored scope replaces it. A new engine call, `demo`,
  applies the demo scene to an empty document (refused otherwise). The shell starts the
  document on `enginePrepared` (`DocumentClient.startDocument`), no longer on the first
  `documentChanged`: the scope the URL names (the boot's `prepare` makes the demo with
  `demo` and `showcase` when a new demo scope is wanted), or on an unsaved page the demo,
  `stress`/`meters` and the showcase; a settings restart reopens the scope or loads what
  it carried.
  Since 2026-12-22 the demo is a document the shell loads (`src-ui/demo/`), so the `demo`
  and `showcase` calls and the boot's `prepare` are gone.
- **`workspace.json`** beside each scope (`ScopeStorage.writeWorkspace`, read with the
  scope; Duplicate and the scopes page's duplicate copy it). `Scopes.onOpened` fires
  once the engine holds the document (after `installed`), for every open, new scope
  and switch; `saveWorkspace` writes through the serial queue (not from a read-only
  tab). An unsaved page keeps its layout in browser storage (`iron.workspace.v9`); the
  old global `iron.workspace.v8` is removed.
- **The app's layout** (`baseLayout`) is only what every document has: Main, Timeline,
  Stats, Document, Model, Library, Inspector (and Stress/Meters for the benchmarks). A
  scope with no saved layout gets one tab per document composition and narrative
  (`addDocumentViews`), so the demo's tabs come from the demo document. A tab names a
  document composition by **id** (its view id from the name, so scripts keep `pendulum`);
  its title follows the name. `compositions` gained `session`.
- **Making compositions**: the "+" menu's *New composition…* dialog (name, unique; 2D
  drawing, 3D scene or schematic) applies `author` `new_composition`; a composition
  tab's title renames it on double-click; its context menu renames, deletes
  (`delete_composition`, undoable) or closes. A view onto a composition the scope
  lacks shows a placeholder (Create, when the tab names it; Close tab) instead of a
  canvas.

Deviations and choices:

1. **Pan and zoom are not saved yet**: the layout is dockview's JSON, as before.
2. **The demo's tabs now include Cylinder** (the piston's embedded composition), which
   the old hard-coded list skipped; the order is the document's.
3. **Delete closes the tab it was chosen in**; other tabs onto the composition show the
   placeholder, and recover on undo. An undone delete does not reopen the closed tab.
4. **Lesson** (the showcase's narrative) appears only when the document has a narrative;
   with `?showcase=0` there is none, so no tab (before, an empty one offered to make it).

Tests: `tests/scopes.test.ts` (11, unchanged, pass); `.claude/skills/run-iron/
workspace.txt` (new); `scopes.txt`, `scope-menu.txt`, `narrative.txt`, `showcase.txt` and
`timeline.txt` match `master` run for run.

### 10.4 The native build keeps scopes (2026-11-04)

Asked for by the user: the Tauri app opens on the scopes page, as the web does, without
native file system code. WKWebView (macOS 27.2, checked with a WKWebView test under both
`tauri://localhost` and https) has everything `OpfsScopeStorage` and `Scopes` use:
`navigator.storage.getDirectory`, `createWritable`, directory `entries()`, recursive
`removeEntry`, Web Locks and `persist`. So `route.persistent()` no longer excludes the
native host: native routes and stores exactly as the web does, its scopes in the
webview's data store for the app's identifier. `opfsAvailable` now also requires
`createWritable`, so an older WebKit (the bundle's minimum is macOS 14) gets an unsaved
demo page, as before, instead of failing. The scopes page warms only the app's code on
native (the engine is the Rust process, no wasm to prefetch).

Two native details: the engine keeps its document across webview reloads, so the `demo`
call answers `already` for a document that holds anything rather than refusing; and
`native:run` (and the scripts built on it) now rebuilds `dist-native` first, which the
window loads: a stale one ran October's shell against an engine that no longer opens
the demo by itself, so nothing was drawn into a composition.

Not yet checked in the running native app: that OPFS survives quitting and relaunching
it (WKWebView's default data store is persistent, so it should).

### 10.5 Remote copies and lazy assets (2026-12-12)

The driver exposes `const remote = window.__iron.scopes.remote(token)` on a persistent
same-origin editor. The optional token stays in the request closure. `await remote.publish()`
creates the current scope once and returns `{id, version}`. A conflict never overwrites an
existing scope. `await remote.openCopy(id, name)` downloads the canonical snapshot at the
server head and imports it as a fresh local scope, not a writable replica. Workspace and
chats stay local. The snapshot version follows variable-length client counter tables;
storage and previews parse metadata without reserializing the original snapshot.

`await remote.assets.upload(id, bytes)` returns a SHA-256 digest. `read(id, hash)` on
the same assets object reads verified bytes from OPFS or fetches and verifies them on
demand (32 MiB per asset). The editor evaluates the transferred snapshot in an isolated document.
Rendering, publication and open copies use the same live image dependencies.
Copies fetch verified bytes under the original scope before local adoption.
Publication verifies local bytes and stages asset PUTs with X-Iron-Stage
before creating the scope. Staged bytes cannot be downloaded. Creation
links the evaluated dependencies atomically. Conflicts count as successful
retries only for byte-identical snapshots.

Library Duplicate and Export open the editor to replay any log. A portable copy
with images is a binary `.iron` container. After ASCII `IRON0001` come
a byte length and the exact UTF-8 JSON snapshot, then an asset count.
Each entry has 64 lowercase ASCII SHA-256 hex digits, a byte length and
raw PNG bytes. All counts and lengths are big-endian u32. The graph and
snapshot contain only typed asset references. Files without images are
ordinary JSON snapshots. Import verifies the exact manifest and hashes
before adoption. Undo and redo retain
access to the source scope's assets until deletion. Copies have fresh
history and carry only the current image set.
[Phase 2](../integration-recovery.md) owns reachability and resumable publication.

`iron_sync` defines the shared wire messages and tracks a connection's ordered outcomes.
Subscribe before loading: buffer changes through load, skip versions covered by the load,
and hold acknowledgements behind earlier remote changes. Gaps require a reload.
An uncertain push needs a durable deduplication key before it can be resent after reconnect.

`Session::open_scope` consumes a fresh connection after hello and the raw scope-load
response. It checks both scope identities, loads the current schema, verifies snapshot
and head versions, then replays the contiguous log and any newer queued changes into
a candidate store. Only success returns a session and store to install together, with
the assigned client number and empty undo history. Native tests cover overlapping
changes, invalid replay and reconnect after compaction. `openCopy` opens an independent
copy; `join` instead keeps the connection open.

### 10.6 Live rooms: integration order

The menu publishes the snapshot and then joins at the published version.
The driver exposes the steps separately. Join by ID opens the shared scope
(`await __iron.scopes.remote().join(id)`). The socket subscribes before HTTP
load. Rust checks the local scope and version before replacement. The same
scope becomes the cache. Duplicate saves the currently applied document as
a separate local copy.

The browser sends opaque text frames to `room_exchange` on message or authored
version change. It retries deferred work after a gesture, not on idle frames.
`iron_sync::Room` reads local commits from the existing history log and sequences
them separately from the server head. Reconciliation rewinds pending writes,
applies ordered remote transactions, then reapplies surviving local writes. An
uncontested acknowledgement changes no document state. Compare authored content,
not local version counters, across replicas.

**Durable reconnect (protocol 2).** The scope Web Lock guards
`iron/scopes/<scope>/log/pending.json`. Reading, compacting and quarantining
the cache log all enumerate only numbered NDJSON segments. The journal stores
the scope, schema, random replica id, highest decided sequence (`after`) and
opaque pending transactions. The browser atomically saves the pair before
sending. A client number belongs to one connection; the replica owns the
numbers from its earlier connections, so offline creates keep their ids.

On disconnect the editor stays editable and continues journaling. Retry after
1 s, doubling to 30 s. A fresh hello fences the prior writer and reports
decisions through a sequence, including rejections since `after`. The server
persists decisions with accepted log rows, including reject-only batches.
Load the authoritative snapshot and log, then replay and resend only undecided
writes. Reconnect replaces the store and clears local undo, not the outbox.
Reopening the cached scope in the same browser profile reconnects automatically. Opening a room from scratch still requires a network
connection. Only edits that finished journaling survive a crash. A schema
mismatch or corrupt outbox blocks join; a journal write failure stops sync.
Duplicate before leaving a stopped room to preserve the current document.

Sleeping is distinct from partial loading: a room still starts with a complete
snapshot and log. A remote edit should invalidate hidden dependents without
eagerly evaluating them. A visible reader or an explicit always-running clock
can demand their work; another participant viewing that page cannot.

For a disposable server, set `IRON_ROOM_URL` to its origin when starting Vite
on port 5197. Run `bun .claude/skills/run-iron/code-bench/room-smoke.ts` against
that dev server. This creates a test scope. Both browsers join through the editor;
check both against the server after crossed writes and local undo.

2026-12-12: WebGL2 passed this check, including both participants' undo,
return to the untouched local scope and a delayed join racing a local edit.
A dropped acknowledgement, two offline changes and a peer edit converged at
exactly four new server versions. With the same setup, `room-reload-smoke.ts`
cut the socket before the first send and recovered a create after page reload.
Settings restarts wait for a local scope, and a failed rescue write keeps the
room open.

Presence uses the same socket but no transaction, log, undo, outbox or stored
peer record. Guest numbers identify connections. The visible active 2D view
sends its composition-space cursor, centre, CSS zoom and up to 32 selected ids
at most 15 times/s. Heartbeats every 4 s refresh late joiners; leave or 12 s
without an update removes a peer. Click a guest to follow on the same
composition. Escape or local navigation stops follow. Run `presence-smoke.ts`
beside the room and reload checks to exercise unequal 1×/2× views.

1. Isolate model workers when replacing a document, settle executable kernels rather
   than definition templates, and keep browser engines out of native builds.
2. Subscribe before fetching the snapshot. Feed the original text frames and HTTP
   response to `iron_sync` without round-tripping transactions through JS numbers.
   Test two independent browsers against the same room. A follower must stop rather
   than overwrite a local edit, another open document or an unexpected log gap.
3. Collect local commits from the existing transaction log. Reconcile remote changes
   with pending local writes in server order. Test crossed edits, deletion, reparenting,
   rejected transactions and delayed acknowledgements with deterministic schedules.
4. Keep other people's writes out of local undo. Test undo and redo after a remote
   write to the same property and to a different one.
5. Persist outstanding edits and deduplicate them durably before retrying anything
   whose acknowledgement might have been lost. Test loss before and after commit.
6. Send ephemeral cursor and selection presence separately from document operations.
7. Load only the requested document regions and their dependencies, fetching verified
   image and mesh assets on demand. Never treat unloaded nodes as deleted.

### 10.7 Shared presence protocol and recovery (2026-12-13)

The relay and engine share the presence messages and bounds in `iron_sync`.
Classify by the explicit wire tag before parsing the payload so a malformed
edit cannot become a lossy update. Selection, camera and pointer samples are
never operations and never advance the room head. The socket can discard
them when backed up. The reliable session still fences replicas and resumes
from the decision cursor.

Publishing from the menu now opens the shared scope at the published
version. A concurrent local edit cancels the switch. Opening a cached
remote scope reconnects automatically, including on reload. The scope has
its own normal Web Lock, workspace, chats, log and snapshot. A reconnect
replaces the cache because the server may start at a lower local version.
The engine freezes cached documents before installation. If a cold reconnect
fails, Reconnect reuses the held lock. Only a competing tab offers takeover.
Joining by ID cannot silently replace a divergent local document.

The engine owns sequencing, rebases, recovery, peer state and follow.
Browser code owns the socket and OPFS. It wakes on incoming frames,
commits and the engine's ready event. The pending receipt record lives in
the scope log directory. It preserves the original sent bytes and replica
sequence until a durable server decision. Replaying the cache log as an
outbox would also resend other people's edits and local rebase operations.
Only a push or a changed decision cursor sends another outbox to the host.

The server currently authorizes a bearer token. It has no per-account
scope catalogue or user ownership relation. Direct scope URLs work, but
discovering all of a person's scopes on another device needs those server
semantics. Listing every scope to every token holder would expose unrelated
documents.

### 10.8 Rooms in iron_engine, and accounts (2026-12-22)

`engine/rooms.rs` holds the replica (`iron_sync::Room`) and who else is here. Sync, the outbox,
reconnects and the wire are as in 10.6 and 10.7. A guest's cursor glides to where it was last
heard of, their selection is boxed in their colour, and following one keeps a view on what they
look at until Escape or the first move of the view by hand. A reconnect keeps the views where
they were. An idle room draws nothing.

**Accounts** come from the server. `/api/me` says who is signed in: 401 is nobody, and a site
that does not answer in JSON has no accounts, so a static host looks as it always did.
- The scopes page lists the account's documents beside those on this computer. Opening one
  joins it, and keeps the local copy as its cache.
- A shared document's address opens it anywhere. Signed out, it asks to sign in and comes back.
  Without access it goes to the scopes page.
- A document kept on this computer that does not open (another version's format, a damaged file)
  says why in a dialog, which leads back to the scopes page. The stored copy is left alone.
  A shared document this version cannot read says the same on a computer that never opened it.
- Publish shares with the person's own place or an organisation they may write to. The name goes
  along (`?name=`), and renaming a shared document renames it for everyone (`PATCH`). A snapshot
  has no name in it.
- **A viewer** follows and cannot edit: `Store::set_viewing` refuses edits and undo, and still
  takes what is replayed. `freeze_writes` refuses both, so it cannot serve.
- Sign out is in the account menu (§6), on the scopes page and in the editor, where it closes the
  document first and refuses while edits are unsent. Copies on this computer stay.
- When the session ends elsewhere, the document stops, says so and offers to sign in. The outbox
  stays in the browser, and signing in as the same person sends it. A handshake refused for that
  reason looks like a lost network to a browser, so each failed reconnect asks `/api/me`.
- A changed role or a lost membership closes the connection, and the document stops. Opening it
  again uses the new role.

`code-bench/account-smoke.ts` checks two devices on one account, refusal to others, a viewer, a
role change and a removal, against a local server and database.

Not done: signing in from the native app, invitations made inside the editor (the account page
makes them), names on canvas cursors, which still say "Guest 3" (the avatars have
them), moving a shared document to another organisation, following in 3D, Google with real credentials, and
expired invitations. A guest whose connection dies silently is dropped after 12 s only once
something else draws a frame.
