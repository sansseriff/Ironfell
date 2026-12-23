# Large documents

**Status:** a design, 22 December 2026. Nothing here is built. Work keys `LD-1` to `LD-8`.
**Covers** [scopes.md](scopes.md) §8 (streaming) and §10.6 item 7, and step 5 of
[caching.md](../rendering/implementation/caching.md). Drawing large pages is caching.md's subject.

Today a scope is one JSON snapshot plus a log. Opening reads all of it, a room keeps all of it in
memory, and every 500 transactions the room writes all of it again.

## 1. What real documents cost

`iron_document` at d100ad80 on an M5 Mac, native release build, single runs. The maps are SVG files
from the web, imported as the editor imports them. The scene and the gallery are the test fixtures.

| | Scene | Gallery | Railway map | Paris | Köppen map |
|---|---:|---:|---:|---:|---:|
| Nodes | 243 | 1,219 | 50,329 | 50,631 | 117,520 |
| Snapshot | 0.06 MB | 0.41 MB | 38 MB | 50 MB | 154 MB |
| The same, zstd level 3 | 0.01 MB | 0.06 MB | 2.2 MB | 9.8 MB | 19 MB |
| Open | 4 ms | 94 ms | 0.6 s | 0.6 s | 2.9 s |
| Memory, open | 1 MB | 19 MB | 82 MB | 91 MB | 295 MB |
| **Memory, peak while opening** (without the text itself) | 1 MB | 25 MB | 545 MB | 592 MB | **1,987 MB** |
| Write a snapshot | 1 ms | 3 ms | 0.16 s | 0.2 s | 0.6 s |
| The import, as one transaction | | | 40 MB | 52 MB | 160 MB |
| Deleting the drawing, as one transaction | | | 38 MB | 51 MB | 157 MB |
| Plain leaves (§3), share of bytes | 13% | 1% | 99.9% | 100% | 100% |

- **Opening builds a JSON tree of the whole file first.** That is where the peak comes from. Finding
  each row in the text and parsing rows one at a time took 0.8 s and 43 MB beyond the text for the
  Köppen map, before building the document. WebAssembly memory never shrinks, so in a browser the
  peak stays for the life of the tab.
- **All three maps are over the 32 MiB publish limit.** Compressed, none is.
- **One edit logs about 195 bytes.** 500 of them log 0.1 MB, and then the room writes 154 MB. It
  does so on the room's own thread, so everyone waits.
- **Old snapshots are never deleted.** 500 edits to the Köppen map cost another 154 MB of disk, for
  good.
- **Rooms never close.** A scope once opened stays in the server's memory until it restarts.
- **Large transactions don't fit the socket.** The server takes messages up to 64 MiB and frames up
  to 16 MiB (its library's defaults). A larger one closes the connection, and the client reconnects
  and sends it again. This is read from the code, not observed.
- **A delete frees nothing.** Deleted nodes stay in the snapshot with all they hold, so that undo
  can bring them back, and the log carries a second copy.

**There are two kinds of large.** The documents people build by hand are densely connected and tiny:
the whole gallery is 0.4 MB. The large ones are large because of leaves that nothing refers to. This
decides the design. Only those leaves may be absent.

**Partial loading is not the first problem.** With LD-1 to LD-5 the Köppen map is a 19 MB download
that should open in about a second and hold 300 MB. Loading it by region saves nothing a person
would notice. What needs partial loading is a scope of several such maps. The heap is about twice
the snapshot, and a tab has at most 4 GB, which the renderer shares.

## 2. Decisions

| | Decision | Why |
|---|---|---|
| L1 | Everything is loaded, except **plain leaves** | Formulas, constraints, contexts, definitions, queries by name and the layers of groups keep working as they are. No "maybe loaded" state spreads through the store |
| L2 | The unit of loading, storing and writing is a **chunk**: about 64 KB to 256 KB of whole rows | One unit for disk, network and memory. A row alone is too small to fetch, a page too large |
| L3 | Chunks group leaves **by place**, not by tree order | §3's table |
| L4 | A snapshot is a **manifest** naming chunks by hash | Only changed chunks are written. The blob store and the browser's file storage already work by hash |
| L5 | The server stays the authority over the **whole** document | Undo, deletes and queries must see absent rows. The room loads what an edit names |
| L6 | A query that did not see everything **says so** | A wrong "none found" is worse than a slow answer |
| L7 | One store per scope. A link to another scope opens a second, read-only store | Ids stay local to their scope |

**Rejected**

- *A row per node in Postgres.* 117,520 rows for one map, written again by one import, and it makes
  the database a second reader of document contents.
- *Loading by page only.* Each of the maps is one page.
- *Any node may be absent.* Every formula, constraint and layout would need an answer for "not
  here". The measurements say this buys almost nothing.
- *A binary format now.* zstd takes the maps to between 6 and 20% of their JSON, and reading rows
  singly removes the peak. Revisit if parsing is what is left.

## 3. Chunks

**A plain leaf** is a drawn node whose values are all constant, with no children, no relation at
either end, and no reference to it from anywhere. It is not a direct child of a stack, grid, table
or repeat, which measure their children. Text is not a plain leaf yet: its box depends on fonts. A
pure function in `iron_document` decides, so client and server agree.

Everything else is the **core**, always loaded: pages, groups, definitions, variables, wiring,
tokens. It is 0.4 MB or less in all five documents.

**The index** is always loaded too. It has a row per plain leaf: id, parent, order, type, chunk, and
its box in the parent's space, so that moving a group changes no box. At 60 bytes a row, an
estimate, the Köppen map's is 7 MB. Loading a page therefore gives its true extent, its layers and
its counts before any path arrives.

**Grouping.** What a window over the page has to load, as a share of the document's bytes:

| | Window | Exactly the shapes in it | Chunks in tree order | Chunks by place |
|---|---|---:|---:|---:|
| Railway map | 1/16 wide, median (95th percentile) | 0.3% (1.7%) | 12.8% (26%) | 1.3% (3.6%) |
| Paris | | 1.2% (3.4%) | 1.2% (5.1%) | 2.9% (4.6%) |
| Köppen map | | 0.2% (2.1%) | 1.0% (5.6%) | 0.3% (2.5%) |
| Railway map | 1/4 wide, median (95th percentile) | 3.5% (17%) | 25% (50%) | 5.9% (21%) |
| Paris | | 1.5% (35%) | 1.5% (86%) | 3.3% (41%) |
| Köppen map | | 4.8% (14%) | 10.6% (18%) | 6.9% (15%) |

By place means a quadtree: a leaf goes into the smallest square no smaller than itself, and squares
under 64 KB join their parent. Tree order wins on Paris at the median, and loses badly where a file
is not drawn region by region. Place has no such bad case.

- A leaf that moves stays in its chunk, and the chunk's box grows. When a snapshot finds a chunk
  over 256 KB, or its box four times too large, it splits or regroups that chunk alone.
- Compressing 64 KB chunks one at a time costs little: 18 MB against 19 MB for the whole Köppen
  file, 9.8 MB for Paris either way, 2.9 MB against 2.2 MB for the railway map.
- One path may be larger than a chunk (364 KB in the Köppen map). It has a chunk to itself.
- Deleted rows go to chunks of their own, read only to bring something back.

## 4. Storing

A snapshot blob becomes a manifest: the header, the core, the index, and for each chunk its hash,
size, box and the version it was written at. Chunks are ordinary blobs, compressed.

- **Writing.** The room knows which chunks changed since the last snapshot. It copies those rows,
  gives them to another thread, and goes on taking edits. When the blobs are stored, one database
  transaction swaps the manifest and deletes the log it covers, as now. An edit during the write
  stays in the log.
- **When.** At 500 transactions or 2 MB of log, and when a room closes.
- **Cost.** 500 edits in one part of a map rewrite a few chunks and a manifest, under 10 MB where it
  is now 154. The index is then the largest part. If that matters, split it by page.
- **Collecting old blobs.** A blob may go when no manifest, asset row or pinned link (§8) names it
  and it is a day old. The delay covers an open that has read a manifest and not yet its chunks.
- **Browser storage** uses the same files and the same code. Its compaction rewrites everything too.

**Large transactions.** One over 1 MB is uploaded as a blob, and the message names its hash. The log
row does the same. The server's size limits then apply to compressed uploads, plus one limit on the
unpacked size.

**Deletes.** `Delete` records what it tombstoned by version, and its undo is a new op, `Restore {id,
version}`, in place of a copy of every row. Deleting a group then logs a few bytes whatever the
group holds. A partly loaded client can also undo it, although it never had the rows.

## 5. Opening part of a scope

1. Fetch the manifest. Core and index make a working document with every plain leaf absent.
2. Each view asks for the chunks its box touches, nearest its middle first, then a ring around it.
3. Chunks come by hash, from browser storage if they are there. They never change, so they cache for
   ever.
4. Until a chunk arrives, its area shows the page with a quiet tint. Not a spinner for each shape.

A view of a whole large page needs every chunk. Simplified shapes for far views (caching.md step 3)
solve that for drawing, and could be stored as derived chunks later. Until then such a view loads
everything, up to the memory limit, and says when it stopped.

**Eviction.** A limit on loaded rows, 256 MB to start. Over it, the chunks longest out of view go
first. A chunk stays while it holds a selected node, a running gesture or an unsent edit.

## 6. Editing and undo

**Sync protocol 3** adds one request and one reply.

- `load {chunks}` → `rows {chunk, hash, since}`. The blob as it was at the last snapshot, and the
  changed rows since then. The reply is in order with the change stream, so the client installs the
  chunk at exactly that point. Its own unsent edits only name rows it has, so the two never
  conflict.
- The room remembers which chunks each connection has. In a change it leaves out the contents of new
  leaves outside those chunks and sends their index rows. Someone else's import of a map then costs
  a viewer 7 MB and not 160.
- If a change makes an absent leaf matter (a new formula reads it), the room attaches its row. It is
  core from then on.

| Edit | On a client that lacks the rows |
|---|---|
| Someone sets a value on an absent leaf | Skipped. The chunk brings it later |
| Move, reorder or delete a group | Works: the group is core. The index follows |
| Delete a page or a group | Works: the op names only that |
| Select all, then delete or change a colour | The room runs it. The client sends the edit and what it applies to, not one op for each leaf |
| Undo an edit to a chunk since evicted | The chunk loads, then the undo runs |
| Undo a delete | `Restore`, applied by the room. Rows load as they come into view |

Undo entries keep their own values, as they do now. They do not hold chunks in memory.

**The solver** runs on the client that edits. Everything it reads is core or loaded, because a
constrained leaf is not plain.

## 7. Queries

- By id, type, parent, order, box or name: the index and the core answer in full. A plain leaf with
  a name has it in the index.
- By another value ("all red shapes"), or by text: the **room** answers. It reads chunks one at a
  time, without keeping them, and returns ids.
- Every result carries `complete`. A caller that gets `false`, offline for instance, shows or
  reports it. That includes agents: their tools must say "in the loaded part" rather than give a
  count.
- Export, duplicate and save as a file need all rows. They stream from chunk to file and never fill
  the store.

## 8. Rooms on the server

- **Close when idle.** After 5 minutes with no connection a room writes a snapshot and ends. Opening
  it again is a normal open.
- **A limit for all rooms together,** and room memory on the admin page. Over it, idle rooms close
  first. If every room is in use, a new open waits and says so. It must not take the machine down.
- **Partial rooms.** A room holds the core and the index, and loads the chunk of any leaf an edit
  names. It drops clean chunks by last use, and dirty ones after a snapshot. Checking an edit needs
  only the rows it names and the core. The Köppen room falls from 295 MB to about 15, an estimate.

**Links to other scopes**

- A reference is `{scope, node}`, as scopes.md §3.2 has it, and optionally a version. Without one it
  follows the target. With one it is **pinned**, and that snapshot's blobs are kept.
- The host asks the server for the target's manifest and the chunks that node needs, and opens them
  in a second, viewing store. The page draws it as it draws an embedded page.
- It is resolved **as the person looking**, on every open. Without access, or with the target gone,
  it is the same placeholder. The two cases must not be told apart.
- What may be linked at first: a page or part of one as a picture, and a definition from a library.
  Not a formula's input: that would make one scope's edit re-solve another. A value can be linked
  once it is published by name, as a definition is.
- A linked scope's own links resolve one level deep, then show a placeholder. That ends any circle.
- `scope_links` lists who links to what, for "used in" and for keeping pinned blobs.

## 9. Order of work

| Key | What | Done when |
|---|---|---|
| `LD-1` | Close idle rooms, limit their total memory, show it on the admin page | A room with no one in it is gone after 5 minutes, and opens again with the same document |
| `LD-2` | Read snapshots row by row, without a tree of the file | The Köppen map opens with a peak under 400 MB, against 1,987, and in under 1.5 s |
| `LD-3` | Compress blobs. Limit compressed and unpacked sizes. Send large transactions as blobs | All three maps publish, and importing or deleting one in a live room reaches the other people in it |
| `LD-4` | Deletes that log ids, and `Restore`. A schema change | Deleting Paris logs under 1 KB, and undo brings it back exactly |
| `LD-5` | Chunks, manifests, writing off the room's thread, collecting old blobs. Both storages | 500 edits in one place write under 10 MB to the Köppen map, and no edit waits over 50 ms for it |
| `LD-6` | Partial clients: index, `load`, eviction, `complete`, placeholders | Ten Köppen maps in one scope open at one of them in 2 s, inside 1 GB |
| `LD-7` | Partial rooms | The same scope's room stays under 200 MB |
| `LD-8` | Links to other scopes, after LD-5 and one store per scope in the host | A page shows a drawing from another scope, live and pinned, and a placeholder without access |

LD-1 and LD-2 are small and independent. LD-3 and LD-4 fix failures a person can meet today by
importing or deleting one map in a shared document. **Stop after LD-5 and measure again.** LD-6 is
the costly one, touching the store, the sync protocol, undo, queries and the renderer. **It is
wanted** (user, 2026-12-23), for large part assemblies among others. What it loads first is a policy
kept apart from this machinery, by observed use:
[partial-loading-by-use.md](../notes/partial-loading-by-use.md). Assemblies also need their mesh
geometry moved out of the document into assets, since their parts are not plain leaves.

**How to test LD-6 and LD-7.** Run each script against a full store and a partial one with a random
set of chunks loaded. The loaded rows, the index and every complete query must be equal after each
step, undo and redo included. This is the differential harness `iron_document` already uses for its
cells.

## 10. Questions for the user

1. **What is the largest scope you expect?** Answered 2026-12-23: possibly very large part
   assemblies, so LD-6 is worth building. Which parts to load stays open, to follow observed use.
2. **Should old versions be kept?** LD-5 makes them cheap, since versions share unchanged chunks.
   The design above keeps only the current one and pinned ones.
3. **Do links follow the target by default?** The design says yes, with pinning as a choice. A
   published lesson may want the reverse.

## 11. Not measured

- Anything in a browser. The figures are native, and WebAssembly is slower.
- The size of the index, partial rooms, and the socket limits. They are estimates or read from code.
- Documents with many embedded images. Those are assets, and already load on demand.
- A chip layout. It would be mostly repeated instances, which are not plain leaves of a page. If
  those are the large documents to come, measure one before LD-5 fixes what a chunk is.
