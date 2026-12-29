# Code in the library

**Built 27 December 2026** (`imports.rs`, `src-ui/model/link.ts`, `core/iron_document/src/std/*.module.js`). Why:
[walkthroughs and components](../notes/walkthroughs-and-components.md) on `t3/light-pages`.

**A program is an ES module.** One on a page runs. One in the library does not, and any program, kernel or feed may import what it exports:

```js
import { steps, trace } from 'std:motion';   // Iron's
import { snell } from 'optics';               // a program of that name in the document's library
import { focal } from 'Lens';                // what the program of that component exports
```

- **Names and not paths.** The document's library first (a program, then a component of that name), then Iron's own as `std:…`. No npm and no address: a document is whole by itself.
- **What runs is one text:** the source, with those it imports, by way of others too, on a line before it (`//@imports {…}`). So another text of any of them is another program, and nothing after that knows of imports: the hash, the batch, the worker, who is to blame for what never ends. The engine finds names loosely, by the words in quotes after `from` and `import`, since one too many costs a look. JavaScript reads the source properly (acorn) and says what is wrong: a name that is not there, an export that is not, a circle, and where a source does not parse.
- **When the library's code changes** (made, gone, renamed, edited, undone), those that import anything are linked again. Only one whose text is another is made anew. A commit waits for those.
- **An import is what the module has when the program is made.** An exported `let` that changes later is not seen by who imports it by name: export a function. A name in a comment counts as an import for one thing: an edit of that module makes the program anew.
- **Each program has its own copy** of what it imports, as it has its own state. Two that should share a value read one output.
- **For agents:** `tx.createModule(name, source)`; `iron.library.list()` and `describe('std:motion')`; `iron.source` and `tx.editModel` as for any source, kind `module`.

## The trial: 18 programs

**27 December 2026.** Six agents (Opus 5.6, medium effort, apart from each other) each wrote [three walkthroughs](../notes/walkthroughs/trial/task.md)
that they had not seen: a red-black tree, a hash table that grows, a cache with a linked list. Three had `std:motion` and a
`std:structures` (rows, trees, graphs, lists drawn from data), three had neither. The rule set before it: the part that is not the
algorithm shrinks by a quarter, or the library goes. All 18 ran without a fault, and the pictures are as good with as without.

Tokens below the algorithm, the median of three:

| | Without | With `std:motion` as it was | With it as it is now, by its author |
|---|---:|---:|---:|
| Red-black tree | 2,883 | 1,432 | 791 |
| Hash table | 3,020 | 1,926 | 865 |
| Cache | 3,224 | 2,194 | 958 |
| All nine | 3,020 | 1,926 (36% less) | |

- **Motion stays.** Eight of nine used `steps`, and all nine `trace`.
- **`std:structures` is gone.** Three programs took one helper for a centred word from it, and nobody a tree, a row or a list: how a
  structure is laid out is what an author wants to say. It is code, and short.
- **What everybody did by hand** is what `steps` does now: colours and words that go over instead of switching; lines that stay at the shapes they
  join while those move, and the bookkeeping of which line became which when a tree turns; shapes that keep their place in the pile.
- **The last column is no fair test.** I wrote those three, having seen the nine. It says what is possible, not what a new agent will do.

**At a whole number `steps` shows exactly what `draw` gives,** whatever was looked at before: a random test compares the two. Between two states a property that
one does not give counts as what it is when it is not given; what cannot be in between changes at half way. `draw` may read any signal.

## Trying a program

`iron.trial(node or { source }, { inputs, modules })` runs a program beside the document, for a script to ask: its outputs, its shapes by key in
the program's own words, after any inputs, action or time. Nothing is written or drawn. So a walkthrough is tested as software is, at every
step, and library code (`modules`) before it is written. It runs where the script does: one that never ends holds up the page, as a script's own loop would.

## Not yet

- **Iron's modules are not copied into the document,** as its components are. A document would then keep the version it was made with. With M3 and M6 (packages, pins).
- **A component that brings its modules along** when it is copied to another document: M3.
- **A component with no picture** that can be placed by the SDK. The document has it (Astra's review, part C).
