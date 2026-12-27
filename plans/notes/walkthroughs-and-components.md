# Walkthroughs, and what a component is

27 December 2026. The user asked whether the agents' scenes use Iron's reactivity and components well,
what in them belongs in the library, whether a component is more than an entity with views, and whether
the picture of an algorithm grows more slowly than the algorithm. **Nothing here is decided.** Two studies,
[the examples as components](components-review.md) (Astra) and [how walkthroughs scale](walkthrough-scaling.md)
(Opus), and one more test, whose programs are in [`walkthroughs/`](walkthroughs).

## Tokens beside the bare algorithm

| | Algorithm | SVG | Iron today | + motion from keys | + structures from a library |
|---|---:|---:|---:|---:|---:|
| Linear search | 52 | 306 | 483 | 339 | 194 |
| Quicksort and its calls | 166 | 1,025 | 1,395 | 795 | 479 |
| Heapsort, array and tree | 203 | 858 | 1,006 | 681 | 304 |
| Dijkstra and its queue | 265 | 906 | 1,099 | 767 | 440 |

The last two columns move the same way at every position (the call stack's rows stand 2 px further apart). The library's
code is paid once: `steps.js` 721, `structures.js` 1,086. One author, who had seen all four programs: a fresh
agent will gain less. `library/steps.js` works out only what is another between two states, and takes a third to six
tenths of the time of `iron-proposed/steps.js`, which makes every shape again each frame.

**What the table does not show.** The SVG column differs in two ways at once: its toolkit, and that it is written
as events ("now move this") and not as states ("at this step it is here"). The last two columns are not special to
Iron: the same programs, on Iron's model runtime alone, were drawn as SVG with a dozen lines, at the same number of
tokens. So the shorter code comes from states, keys and a library, and any page with signals could have it. What Iron
has beside that is around the code: shapes with names and values at any step, undo, drags, linked views, and a library
that is saved with the document.

## Proposed

1. **A definition can give code:** a program uses functions from the document's library by name, saved, forked, undone
   and versioned with it. Today a program can import nothing, so the same code is written again (the solar simulation
   twice, the workbench's optics in three sources), and Iron's own plots are glued together when Iron is built.
   A definition then gives any of: pictures, values (with no picture: a clock, a simulation), code.
2. **The first two:** `steps` and the data structures. The test is three algorithms nobody has seen, written by fresh
   agents with and without them.
3. **`iron.trial`** (perhaps first: it is small, and what a plain page does not have)**:** run a program at any step, and get its shapes and values, with no commit. Then a walkthrough
   can be tested as software is.
4. Then a part with no picture placed through the SDK, and `std:slider` and `std:readout` extended.
