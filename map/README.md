# The map of Iron

What Iron is made of, what each part holds, what may never happen, and why. It is the agreement about how Iron works: a change of the design is a change
here first. The diagrams in the demo are drawn from it, and `tests/map.test.ts` holds it against the code.

| | Says |
|---|---|
| `systems` ([whole.js](whole.js)) | the subsystems, one inside another, and which of them are described so far |
| `parts` | a thing in the code: where it runs, how long it lives, why it is there, and what it **holds**, field by field |
| `links` | what goes from one part to another, in what form, and which code sends it |
| `rules` | what is always so, why, the code that sees to it and the test that would notice. `is: 'built'`, `'agreed'` (not built yet) or `'open'` (not decided) |
| `flows` | what happens, step by step. The values come from a recording of the engine and are not made up |

**`code: 'path#Name'` or `'path#Name.member'`** names a place in the source. Never a line number: that is looked up when it is asked for (`code.js`).

**What the test sees to:** every place exists; a part with `all: true` names every field of its struct and none besides, so a field that is added to the
code fails the test until it is explained here; every link and step goes between parts that there are; a rule that is built names its code and its test.
**What it cannot see:** whether a sentence is true. That is what reviews are for.
