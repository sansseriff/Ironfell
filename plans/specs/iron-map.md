# The map of Iron, and what draws it

**Status:** asked for by the user on 29 December 2026. Two regions and seven narratives are built on `t3/iron-map`. Prefix `MP`. How it is kept: [`map/README.md`](../../map/README.md).

**What it is for,** in the user's words: "a long-lasting canonical semantic source system that codifies how you and I agree about how iron works. In the future, design and
architecture decisions will come from my understanding of this diagram." "I expect this diagram to be MASSIVE and complex … the canonical understanding substrate for 100s of
thousands of lines of code." There are 117,000 lines of Rust and 38,000 of TypeScript and Svelte, with 938 structs and enums and 640 types.

## 1. Decisions

| Question | Decision | Why |
|---|---|---|
| What is a box, what is a line | **Boxes are things of the source, lines are who reads whom, arrows are messages and calls.** No box for an idea, a rule or a function; a function is shown by what it does | The user, on boxes called "Who goes", "Given" and "Graph": "what are these? They aren't functions. Or datastructures" |
| How a graph is shown | As the graph: each cell, each line, and where the lines go over into JavaScript and come back | "I want to see the actual shape of the graph" |
| Where the rules are | **Nowhere on the canvas.** One sees who runs and who waits; the narrative says why | "Rules are not boxes. They become evident through watching the animation of a situation unfold" |
| Where the words are | **In narratives** beside the canvas, not on it: each sentence is a step of the story ([narrative-panel.md §10](narrative-panel.md#10-steps-words-that-change-the-picture-2026-12-30)) | It is what narratives are for. The canvas stays a picture, and one canvas carries many stories |
| What flows show | **What was recorded.** `map/recorded.json` is held by a test; the JavaScript half is the worker's own code run again on the same bytes | About ten statements of the first diagram came from memory and were wrong |
| How it can be massive | **Names, files, fields and types are read from the source**; by hand are only where a thing stands and which stories are recorded | 1,600 types cannot be kept by hand |
| One picture or many | **One canvas, regions beside and inside one another.** A narrative brings into sight what it speaks of | The user: an infinite canvas |
| With what | **Iron.** No drawings in HTML first | The user; and what is missing is found that way: steps, focus on several things |

## 2. Steps

| Step | What | Done when |
|---|---|---|
| `MP-1` | The data and its test, with one subsystem whole: the edge between Rust and JavaScript | the test fails for a new field; the user has read it and says what is missing |
| `MP-2` | `ui.layout` (§3) | a card in a program and the same card in a document stand alike, by a test that compares them |
| `MP-3` | **Built 29 December.** The first region: the edge between Rust and JavaScript, as `StoreCore` over `LiveModels` with the graph of a small document going through both. Three recorded stories, 53 steps, four narratives. It replaces the page "how programs run" | `iron-map.ts`; the user understands the edge better by it |
| `MP-5a` | **Built 30 December.** The second region: the inside of `reactive`. A small graph that stays in Rust, each cell over the bucket of its height, and the list all cells are in, with links as numbers. Three recorded stories (`graph/shown.rs`), 17 steps, three narratives | `iron-map.ts`; the user knows why `both` runs once |
| `MP-3b` | **Built.** The recording is a test | a change of the engine that changes a story fails it |
| `MP-6` | **Built 30 December.** Agents write narratives: `tx.createNarrative(name, markdown)`. `iron.ts` makes the canvas and its texts with it, in one transaction | an agent writes a story over a page it made, through the SDK alone |
| `MP-4` | From a part to its source (§5) | a press opens the editor at the line, on the web in development and in the app |
| `MP-5` | The other subsystems: inside a program, document and undo, 2D picture, panels and passes, frames and hosts, 3D, feeds, layout, text, hands, agents, saving. Then the first page is drawn from `whole.js` | each reviewed against the code by someone who did not write it |

Budget without the data: 700 lines for `MP-2` to `MP-4`, and some 200 of `diagram.module.js` go. Past 1,000: ask.

## 3. Layout for programs: `ui.layout`

**What there is.** Iron lays out with Taffy, which does flexbox and grid as CSS says. The document has it as the `layout` facet, and agents write it with CSS's names
(`cssProps`). **A program has none of it:** `ui.stack` and `ui.grid` are sums in JavaScript, wrapped text is up to the author, and nothing measures a row that holds
a row. So a card that agents lay out in a document cannot be laid out in a program.

| CSS | Taffy | Document | Program |
|---|---|---|---|
| `flex-direction` row, column; `gap`, `row-gap`; `padding` | yes | yes | sums |
| `align-items`, `align-self`, `justify-content` | yes | start, center, end, stretch; `space-between` | no |
| `flex-grow` | any number | fills or not | no |
| `flex-wrap`, `flex-shrink`, `flex-basis`, `margin`, percentages, `aspect-ratio` | yes | **no** | no |
| `grid-template-columns`, `-rows`: lengths, `auto`, `fr`; `grid-column`, `grid-row`, spans | yes | yes | equal cells |
| `min-`, `max-width` and `-height`; `position: absolute` | yes | yes | no |
| text that wraps in the width it is given | asks who knows | yes | no |

**What it becomes.** One function, the same engine, the same names:

```js
const card = ui.derived(() => ui.layout({
  key: 'card', width: 240, padding: 12, gap: 6, flexDirection: 'column',
  children: [{ key: 'name', text: part.name, fontSize: 17 }, ...rows.map((r) => ({ key: r.id, padding: 4, children: [{ key: r.id + '-text', text: r.what, fontSize: 13 }] }))],
}));
card().name   // { x, y, width, height, lines }
```

It gives boxes and draws nothing. That suits what programs do: route links between the boxes, move them, draw them in their own way. A name that is not supported is an error that says so.

**What it costs, measured** on 29 December with Iron's own `iron_layout`: 241 KB of wasm, 88 KB zipped; 1,631 boxes with wrapped text in
19 ms the first time, most of it measuring words, and 4.9 ms after that. It runs when a size changes and not in each frame. JavaScriptCore in the app has WebAssembly too, so both hosts can load the same file.

**The other way,** not taken: shapes of a program in real groups that the document lays out. The program would learn its own boxes one crossing later, and links need them at once.
Real groups are still to come for what they are for: moving many shapes with one write.

## 4. What the drawing shares

Now there are three modules in the document (`iron parts`, `story`, `diagram`) and `std:motion`. Of `diagram` some 40% is general (routing 27%, packets, lines on their way, wrapping). It becomes:

| Module | What | Used by |
|---|---|---|
| `std:card` | a box with a name, words and rows, laid out by `ui.layout`; a row can be marked, lit, dim | every page of the map; any other program with labelled boxes |
| `std:route` | links between boxes that keep clear of boxes and words | every page; schematics |
| `std:motion` | what is between two states; and a **packet** along a link, which `diagram` does by hand now | every page, walkthroughs of algorithms |
| `story`, the map's own | what holds at each step, now also from a recording | the map |

A second user before a module becomes `std:`: the edge's page and the first page are the two.

## 5. From a part to its source

A shape can say `href: 'source:core/iron_document/src/programs.rs#Programs.above'`, or an `https:` address. A press asks the host, which finds the line then (`map/code.js`) and opens it:

- **On the web in development:** the dev server already has `/__open-in-editor` (Vite's own). It opens the user's editor.
- **In the app for macOS:** the app asks macOS to open `vscode://file/…:line`.
- **A published page:** the file on GitHub, at the commit the page was built from.

Which folder a document's sources are in is a setting of the host and never in the document. `href` takes `source:` and `https:` and nothing else, and goes only where a person presses.
It is useful to any document that is about a project, so it is a property of shapes and not of the map.
