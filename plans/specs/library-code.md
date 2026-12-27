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
- **Each program has its own copy** of what it imports, as it has its own state. Two that should share a value read one output.
- **For agents:** `tx.createModule(name, source)`; `iron.library.list()` and `describe('std:motion')`; `iron.source` and `tx.editModel` as for any source, kind `module`.

## Not yet

- **Iron's modules are not copied into the document,** as its components are. A document would then keep the version it was made with. With M3 and M6 (packages, pins).
- **A component that brings its modules along** when it is copied to another document: M3.
- **A component with no picture** that can be placed by the SDK. The document has it (Astra's review, part C).
