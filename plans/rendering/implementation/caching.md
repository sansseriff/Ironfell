# Caching for massive documents

**Status:** steps 0 and 1 built 22 December 2026 in `iron_engine`. The rest is a plan.
**Replaces** the engine half of [`render-cache.md`](../../specs/render-cache.md), which was
written for Vello. Its decisions hold: zooms are drawn stretched, then sharp, and the renderer
decides what to cache without a switch per group.

The aim is a document far larger than the graphics memory. What is held, and what a frame
costs, should follow what is on screen and how large it shows there, never what the document
holds. That is what level of detail does for a 3D world.

## What limits us

At 2× on this Mac, 1600×1000 (`qualification.md`, "Changed boxes"):

| | |
|---|---|
| Köppen map, import to settled | 33 s: 6.5 s in the import call, 22.6 s drawing the list, 0.4 s projecting |
| Köppen map, a frame that draws most of the view | 170 ms on the GPU |
| Köppen map, a frame that draws a 40 px box or a pan's strips | 11 ms, 6 ms, of which up to 10 is the wait for any frame |

Processor time to make triangles limits loading. Graphics time limits whole draws, which a
zoom still needs. Memory is not yet a limit, and nothing bounds it: every shape of an open
page keeps its triangles, at one level of detail, whether it is in view or not.

## The ladder

Each rung is a cache of the one below. All but the last can be thrown away.

| Rung | Holds | Good until |
|---|---|---|
| View picture | A view's own pixels | A box of it changes, or the scale does |
| Page tiles | Squares of a page's pixels at one scale | A box touches the tile |
| Kept layers | A finished blur, clip or opacity group | Something in it changes |
| Segments | Triangles of 256 neighbouring shapes | One of them changes, or the scale leaves their level |
| Document | Paths and values | Never dropped |

**One account of what changed.** `engine/damage.rs` keeps up to eight boxes per page, in the
page's own units. It knows nothing of views, scales or pixels. A view turns them into its own
pixels, and a tile at any scale asks `touches`. A cache must never have its own way to find out.

## Steps

**0. Changed boxes. Built.** A view draws the boxes that changed over the picture it has, and
a pan moves that picture and draws the strips it uncovers. This is a page tile cache with one
tile, the size of the view.

**1. Bounds on segments. Built.** Each segment knows the box its shapes cover, and is skipped
when that is out of the area being drawn. A box on the Köppen map costs 0.2 ms of processor time,
from 1.7. A tree of boxes over segments follows if one flat list is ever too slow.

**2. Page tiles.** 256 px squares, in page units, at scales a factor of two apart, drawn with
the same `render_parts`.
- Keyed by page, scale and place. Two views of a page at one scale share them.
- A zoom shows the nearest scale that is there, stretched, until the right one is drawn.
  Then a zoom no longer needs whole draws, and neither does returning to a place.
- Tiles are drawn nearest the pointer first, within a time per frame, then finely at rest.
- **At odds with sharp edges:** a tile at a power of two is resampled at any other zoom, which
  blurs hairlines and text. So tiles are the stand-in while things move, and a resting view is
  still drawn at its own scale into the view picture.
- Something always moving is left out of its tiles and drawn over them. If shapes lie above it,
  they need tiles of their own: a page splits in at most three (below, moving, above).
- Pages of a few hundred shapes never use them. Drawing those costs less than a tile lookup.

*Done when* a zoom from the whole Köppen map to one country keeps every frame under 16 ms.

**3. Levels of detail for shapes.** Triangles are now flattened to 0.06 px for the scale first
drawn. Keep a segment at the scales it is seen at, a factor of four apart. For a far scale:
- shapes under a pixel are joined into one coverage tile and not drawn one by one;
- paths are simplified to the pixel before triangles are made;
- text too small to read becomes a bar of its colour.

*Done when* a page of a million shapes, seen whole, holds triangles in proportion to the pixels
of the view.

**4. A memory budget.** One account of every buffer and texture with its size and last use,
with a limit (start at 512 MB; WebGPU does not report what there is). Over the limit, drop in
this order, last used first: tiles at other scales, tiles out of view, kept layers, segments
out of view. What is on screen is never dropped. If it alone is over, draw it at half scale.
`frame_stats` reports each rung's bytes.
*Done when* opening ten Köppen maps in ten tabs stays under the limit.

**5. Documents not all in memory.** Only the outline of a page and the boxes of its groups are
loaded, and content by the box in view. This needs the room and storage work first, and undo
and queries must still see the whole document. Designed in
[large-documents.md](../../specs/large-documents.md), `LD-6`.

Steps 1 and 4 do not depend on tiles and are worth having alone. Do 4, 2, 3 in that order
unless a measurement says otherwise.

## Making triangles on other processors

Drawing the list took 22.6 of the Köppen map's 33 seconds, in slices so the app stays usable.
**First measure how much of that is making triangles** and how much is placing and uploading.
Only the first can move. If it is under half, improve the rest first.

- **Rust, not JavaScript.** Move path flattening, stroking and filling out of `core/render/mesh.rs`
  into a crate that knows nothing of the document or the GPU. The engine calls it directly,
  and it also builds as a small wasm of its own.
- **On the web, two to four workers** with that wasm and a few lines of JavaScript to start
  them and pass messages. Path data goes in and triangles come out as transferred buffers, not
  copies. No shared memory: it needs special page headers and a nightly toolchain.
- **In a native app, threads.** Separate processes would copy the same data for no gain.
- **Every job names the shape's version and level of detail.** A late answer to an old question
  is dropped, and until one comes the shape shows its previous level, or the tile's.
- **Only large jobs go.** A message costs more than a small shape. Edits, drags and animation
  stay in the engine, in the same frame.

## What not to do

- No setting for a person or an agent to turn caching on for a group.
- No second list of what changed, and no cache that a full redraw could disagree with.
  `retained-boxes.mjs` and `retained-parts.mjs` compare against a full redraw. Each rung adds its cases there.
- No tiles in the document or in files.
