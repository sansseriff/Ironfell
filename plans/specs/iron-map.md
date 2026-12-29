# The map of Iron, and what draws it

**Status:** asked for by the user on 29 December 2026. Step 1 is begun on `t3/iron-map`. Prefix `MP`.

**What it is for.** The diagram "how iron works" becomes the place where it is written down how Iron works, as the user and the agents agree it does. Decisions
about memory, data structures and boundaries are made from it. So it has to be true, stay true, and go as deep as a decision needs.

**What it has to do** (the user, on seeing the parts and rules as a page of cards): "a giant list of rules and other facts isn't useful to me right now. I want to see events and
data moving through the diagram of the app and see the rules in action, how they determine what happens and where." So a page shows an event on its way. At each step first what is
**asked** (who goes now?), who could, what decides, which part decides and by which rule; then what comes of it moves. Fields and rules are looked up from there, and are never the page.

## 1. Decisions

| Question | Decision | Why |
|---|---|---|
| What is the source | **Data in the repository, `map/`**, and not a picture. The demo's pages are drawn from it | A picture cannot be checked. An agent can read, change and review data in the same commit as the code |
| How it stays true | `tests/map.test.ts`: each part names its place in the code, and a struct that is described has **every** field described. A field that is added to the code fails the test until it is explained | A document that nobody has to touch is wrong after a week |
| What flows show | **Recorded values**, from a test that runs the real engine and worker, as for "How an update moves between Rust and JavaScript" | Made-up values say what the author thinks happens |
| What is agreed | **Rules** in the same data: what is always so, why, the code that sees to it, the test that would notice. Each is `built`, `agreed` or `open` | This is where a decision is made: an `open` rule becomes `agreed`, and then `built` |
| One picture or many | **Many, one inside another.** The whole shows the subsystems. Each opens as a page of its own, in the same document, with the same parts and the same marks | One canvas with everything is a wall. A page for each keeps every page checkable by script, and lets one be redrawn without the rest |
| Layout | **First, before anything new is drawn** (§3). Not before the content, which does not depend on it | Today's 13 blocks are placed by hand, twice, and hold one line a row. The edge alone has 13 parts with 82 fields in sentences that wrap. That is what a flex layout is for |

## 2. Steps

| Step | What | Done when |
|---|---|---|
| `MP-1` | The data and its test, with one subsystem whole: the edge between Rust and JavaScript | the test fails for a new field; the user has read it and says what is missing |
| `MP-2` | `ui.layout` (§3) | a card in a program and the same card in a document stand alike, by a test that compares them |
| `MP-3` | **Before `MP-2`:** the edge as a page that moves, "how programs run", with the modules there are: four recorded stories, 40 steps, each with its question. Built 29 December. Then the library that draws (§4) | every step checked by `iron.trial` (`diagram.mjs`); the user understands the edge better by it |
| `MP-3b` | The recording made by a test in the repository, and not once by hand | a change of the engine that changes a story fails the test |
| `MP-4` | From a part to its source (§5) | a press opens the editor at the line, on the web in development and in the app |
| `MP-5` | The other subsystems: graph, inside a program, document and undo, 2D picture, panels and passes, frames and hosts, 3D, feeds, layout, text, hands, agents, saving. Then the first page is drawn from `whole.js` | each reviewed against the code by someone who did not write it |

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
