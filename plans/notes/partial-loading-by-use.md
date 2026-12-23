# What to load, by how a document is used

**Status:** a note, 23 December 2026. Nothing here is built or measured, except where it says so.
**Decided (user, 2026-12-23):** loading in parts is worth building. Which parts stays an open
choice, to be settled by use we observe. Very large part assemblies, like large SolidWorks ones, are
an expected use, and they need levels of detail.
**Belongs with** [large-documents.md](../specs/large-documents.md), which designs how parts are
stored, fetched and evicted. This note is about choosing them.

## 1. Keep the choice apart from the machinery

The machinery answers "fetch this chunk", "drop that one" and "what is missing". A **policy** says
which chunks are wanted and in what order. A policy is one function: from the views, the selection
and recent actions to an ordered list of chunks, each with a level of detail. Then:

- a new policy needs no change to the file format, the sync protocol or the store;
- several run at once, their wants merged under one memory limit;
- a wrong guess costs time, never a wrong answer. What is not loaded is reported as not loaded.

**One exception.** How rows are grouped into chunks is fixed when they are written, and it favours
some policies over others. That is the choice to delay until we have real documents of each kind.

## 2. Ways to divide a document

| Division | A part is | Good when | Poor when |
|---|---|---|---|
| **Region** | What lies in a box on the page or in space | People pan and zoom over one large drawing | Everything is in view at once, or parts enclose each other |
| **Page** | One composition | A scope is many pages, seen a few at a time | One page is the large one |
| **Branch** | A group or subassembly, by the tree | People open, hide and isolate by name | The tree is flat, as in an imported map |
| **Definition** | A part drawn once, however often it is placed | Many copies: fasteners, cells of a chip | Everything is unique |
| **Detail** | The same thing, coarser or finer | Everything is in view, most of it small | Exact geometry is needed: measuring, mating, export |
| **Kind of data** | Placement, names and mates apart from triangles, or paths, or samples | The bulk is one kind that most work does not read | The bulk is evenly spread |
| **Time** | A stretch of a recording or animation | Long signals, video, runs | Everything is at one instant |
| **Reach** | What a node depends on, or is mated to | Editing, solving, explaining | Everything is connected |
| **History** | Older versions and deleted things | Almost always: few people look | Reviewing changes |

These combine. A large assembly wants definition, then kind of data, then detail, then branch.

## 3. What use suggests

| Use | What we would see | Load first | Then | Can wait |
|---|---|---|---|---|
| **Large map or drawing** | Pans and zooms on one page, few edits | Region in view | A ring around it, in the direction of travel | Other regions, off-screen paths |
| **Whole-page overview** | Zoomed far out | Coarse detail of everything | Finer where the pointer rests | Exact paths |
| **Assembly, looking round** | Orbits, everything in view | Placements and coarse shapes of all parts | Finer for parts large on screen | Hidden parts, exact geometry |
| **Assembly, working on one part** | One branch isolated, others hidden or see-through | That branch at full detail, and what it is mated to | Its neighbours in space | Everything else, coarse |
| **Assembly, moving a mechanism** | A joint dragged | Placements, mates and joints of all it moves | Detail of the moving parts | Detail of the still ones |
| **Section or interference check** | A cutting plane, a measure tool | Exact geometry where the plane or part is | Neighbours along its normal | The rest, coarse |
| **Bill of materials, search, renaming** | Lists and tables, few canvas moves | Names, counts and properties | Nothing | All geometry |
| **Chip layout** | Deep nesting, few distinct cells | Cell definitions, region in view | Layers that are switched on | Layers that are off |
| **Schematic with its physical model** | Selection jumping between two views | Both sides of the selected thing | What is wired to it | Unrelated branches |
| **Lesson or presentation** | Steps in order | This step | The next step, before it is asked for | Later steps |
| **Simulation or recording** | A playhead, a time axis | The stretch in view, thinned to the screen | The next few seconds | The rest, and full rate |
| **Following someone** | A guest's view is followed | What they look at | Where they were just before | Your own last view |
| **An agent working** | Queries, then edits by id | Names, structure and what the query names | The rows it edits | Pictures, unless it asks for one |
| **Export, print, duplicate** | One command | Everything, streamed | | Nothing |

Most sessions change use every few minutes. The policy follows what is happening now, and does not
label the document.

## 4. Large assemblies

They differ from the maps that large-documents.md measured, in ways that matter.

- **Parts are not plain leaves.** They have mates, ports and children, and are copies of
  definitions. That design lets only unconnected leaves be absent, so it does not cover an assembly
  as it stands.
- **The bulk is still separable.** Mates and motion need a part's placement and frames, not its
  triangles. So **the part stays loaded and its geometry may be absent.** That keeps the design's
  main rule: nothing that others depend on goes missing.
- **Today a mesh's geometry is written into the document as numbers** (`Mesh.geometry` in
  `facet.rs`), at most a million points a mesh. It would have to become an asset named by its hash, like images. Then copies share
  it, chunks stay small, and a part can name several levels of it. This is the first step, and it
  helps every policy above.

**Levels of detail for a part**

| Level | For | Made |
|---|---|---|
| Box, with colour | A part a few pixels wide, or not yet loaded | With the part |
| Simplified triangles, about four times fewer at each step | Ordinary viewing | Once, when imported, by a worker. Stored as assets |
| Full triangles | Close up, sections | At import |
| Exact surfaces (STEP and the like) | Measuring, mating to a face, export | Kept as the source file. Iron has no solid modeller, so this is only carried |

- **Choose a level by its error in pixels,** not by distance. A level is good enough when no edge is
  out by more than about a pixel. While the view moves, allow more, and refine at rest.
- **A whole subassembly needs a level too.** Ten thousand screws as ten thousand boxes are still ten
  thousand draws. A subassembly far away is drawn as one merged, simplified shape. That is a derived
  picture, dropped when anything inside changes.
- **Small and enclosed parts** can be skipped when far away: the insides of a closed housing are
  never seen from outside.
- **Picking and snapping must know the level.** Hovering works on a coarse shape. Snapping to a face
  or an edge loads the full one first, and never snaps to a simplified edge.
- **Levels are derived.** They are never edited, exported or shown to an agent as the real geometry.

SolidWorks does several of these. *Selective Open* leaves parts out while [their mates still
count](https://help.solidworks.com/2021/English/SolidWorks/sldworks/t_simplified_representations_assemblies.htm),
which is the separation above. *SpeedPak* is a simplified stand-in for a subassembly. [*Large Design
Review*](https://help.solidworks.com/2023/english/SolidWorks/sldworks/HIDD_DIALOG_LDR_WARNING.htm)
opens an assembly to look, section and measure, without mates in its tree. There the person picks
the mode. Iron should have none to pick: a tool that needs more loads it.

## 5. What to record, to decide later

Counts per session, kept on the server beside the activity log, with no names or content of
documents:

- size of the scope: rows, bytes by kind, pages, depth of the tree, copies for each definition;
- time from opening to the first picture, and until the view stopped changing;
- chunks and levels fetched, how many were ever drawn, and how many were fetched twice;
- waits a person noticed: a tool blocked on loading, or a placeholder on screen for over 300 ms;
- share of time in each activity: panning, orbiting, one branch isolated, playing, listing.

**What would change our minds**

| If we see | Then |
|---|---|
| Most chunks fetched are never drawn | The grouping is wrong for this use. Regroup by branch or definition |
| Views mostly show everything | Detail matters more than region. Do levels first |
| The same definition fetched under many chunks | Give definitions chunks of their own |
| Waits come after isolating or opening a branch | Load by branch, and guess from the tree panel's hover |
| Memory goes to rows, not geometry | Make chunks of parts too, and not only of their geometry |

## 6. A sensible start

1. **Region**, for 2D pages: large-documents.md LD-6, measured there on three maps.
2. **Mesh geometry as assets**, then **levels of detail** by error in pixels. Useful for one large
   part, long before a large assembly.
3. **Isolated branch first**, since isolating is an explicit sign of what someone wants.
4. The counts in §5, from the first version.
5. Everything else when those counts ask for it.

**Before step 2, measure real files:** one assembly of about 100 parts, one of a few thousand, and
one of the largest to be expected, with triangles by part, copies for each definition, and the share
hidden inside others. The numbers above, four times and one pixel among them, are starting guesses.
