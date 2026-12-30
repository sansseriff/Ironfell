# The same animated diagram, in Iron and in SVG

2026-12-27. "How Iron works" is a page of the demo: 13 blocks, the links between them, and nine flows of up to nine steps, on the web and native,
which one can play, step, drag and press. An Opus 5.6 agent wrote it in Iron, another wrote the same from the same description as a web page with SVG
and no library. One try each, so this says something of the size and little of which is better.

| Tokens | Iron | SVG and HTML |
|---|---:|---:|
| What it says: blocks, places, flows | 2,301 | 2,596 |
| What holds at each step | 519 | 1,758 |
| Routing, blocks, packets, motion | 7,078 | 9,163 |
| The page: buttons, slider, playing, look | 1,950 | 5,725 |
| Together | 11,848 | 19,242 |

38% less in Iron. The SVG page's style sheet alone is 3,128 of its tokens; what Iron spares is what lies round the diagram (controls, theme, saved
state, undo), and most of the tweening, which `std:motion` does. **Routing the links costs both the same**, some 3,000 tokens, and nothing in Iron
helps with it: the first candidate for a `std:` module, once a second diagram wants it.

Source: [`src-ui/demo/how-iron-works`](../../src-ui/demo/how-iron-works/); `put-in.mjs` writes it into the demo. The test
(`.claude/skills/run-iron/diagram.mjs`) asks `iron.trial` at all 73 steps, so that the picture says what the content does, and then uses the page by hand.

What making it found in Iron, and is mended: a program's clock that began with an answer stood still until the pointer moved, and the check of programs
gave an action the shape's `meta`, where the engine gives it the keyboard's.
