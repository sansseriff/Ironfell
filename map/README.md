# The map of Iron

One canvas on which Iron can be watched at work, and texts that walk through it. It is the agreement about how Iron works: what is decided about memory, data
structures and boundaries is decided from here. In the demo: the page "iron", and the narratives beside it ("a slider is dragged", …). Two regions so far: the graph with its programs, where it goes over into JavaScript and back; and under it the inside of `reactive`.

**The language of the canvas**

- A **box** is a thing of the source: a struct, a class, a map. Its name, file and number of fields are read from there ([index.mjs](index.mjs)).
- A **line** between cells or signals is who reads whom. An **arrow with words on it** is a message or a call, with what is in it.
- A **rule** is never written on the canvas. It is seen: who runs, who waits, what is sent and what is not. The narrative says why.
- What moves was **recorded**: what is held after each step, what ran and in what order, and each message. That a change went along a line is worked out from who reads whom and what ran,
  and how long a thing takes on the canvas says nothing: no time was measured ([told.ts](told.ts)).

| File | What |
|---|---|
| [recorded.json](recorded.json) | what the engine did, moment by moment, for a small document, with every byte that went to the worker and back. Written and checked by `the_picture_of_iron_shows_what_iron_does` (`src-native/src/programs_cases.rs`): the test fails when Iron does something else. `RECORD=1` writes it anew |
| [replay.ts](replay.ts) | the same bytes given to the worker's own code once more, with every signal watched. It throws if the answers differ |
| [told.ts](told.ts) | both, as events in time: a value is set, a cell runs, a change goes along a line, a message is sent |
| [inside.json](inside.json), [inside.ts](inside.ts) | the same for the inside of the graph: what it put into which bucket, marked and ran, one thing after another. Written and checked by `the_picture_of_the_graph_shows_what_it_does` (`core/iron_document/src/graph/shown.rs`); `inside.ts` throws if what it tells does not come to what the graph then holds |
| [stories/](stories) | the narratives, in the markdown that Iron imports. `:go[words]{drag="A is told" focus="Programs HeldA"}` takes the recording `drag` to that moment and brings things into sight |
| `src-ui/demo/how-iron-works/` | `iron.ts` puts it all into the demo; `edge.page.js` and `inside.page.js` draw the two regions, `places.module.js` and `rooms.module.js` say where things stand, `in-time.module.js` what holds at a moment |
| [edge.js](edge.js), [whole.js](whole.js) | the older data: fields of the parts at the edge with a sentence each, and the subsystems. `tests/map.test.ts` holds them against the code |

**After a change of the engine** that makes the recording fail: `RECORD=1`, look at the canvas, read the narrative again (it says numbers), then
`bun src-ui/demo/how-iron-works/iron.ts` and `bun .claude/skills/run-iron/iron-map.ts`.
