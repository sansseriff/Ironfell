# A slider is dragged

::view[What Iron holds while a small page is open. All values were recorded from Iron.]{show=iron}

The page is on the right. It has a slider for :e[`pitch`]{"pitch.let.value"}. A formula makes the ruler 40 times as wide. Program A works out `v = pitch * gap` and draws the bar. Program B reads A's `v`, and writes the label. The dot stands at `total`, a formula that reads B.

So one line of the graph stays in Rust, from `pitch` to :e[`ruler.size.w`]{"ruler.size.w"}. The other goes over into JavaScript and comes back, twice, before it gets to :e[`dot.x`]{"dot.transform2d.x"}. Read on, or press the words that are underlined.

## Rust does what it can

:go[The hand pulls the slider from 2 to 3.]{clip="drag: the hand moves" focus="Document pitch.let.value ruler.size.w A.query.input"} The new value goes into `gesture_preview` and covers the one that is written down. In :e[the document]{"Document"}, `pitch` is still 2.

:go[Two cells read `pitch`, and both run.]{clip="drag: what reads it runs" focus="pitch.let.value ruler.size.w A.query.input"} Each cell has a list of its readers, so nobody looks for them. The ruler is a formula, and with 120 it is done. The other cell holds what program A reads. Rust cannot go on from there, so it notes A in `due`.

## Over to JavaScript

:go[A is taken from `due`, and told what is new.]{clip="drag: A is told" focus="A.query.input Programs HeldA"} That is `pitch` and nothing else, 54 bytes. `out` says that a batch is under way. There is one at a time, so an answer always belongs to the question that was asked last.

:go[On the other side the graph goes on.]{clip="drag: A works" focus="HeldA given"} `v` reads `pitch` and becomes 15. The width of the bar reads `v`, and what draws the bar reads the width. `gap` and `clicks` did not change, and nobody asks them. The engine sleeps meanwhile, for 8 ms at most.

:go[The answer comes back.]{clip="drag: A has answered" focus="HeldA A.query.value bar.size.w"} It has the new width in it. Of `v` it says only that it is another one, and that it is kept in :e[`given`]{"given"}. Were `v` a list of a million numbers, the answer would have 70 bytes all the same.

## And once more

:go[B reads A's `v`, so it is due now, and not before.]{clip="drag: what reads it runs 2" focus="A.query.value B.query.input Programs"} Had both been sent together, B would have worked with the old `v`.

:go[B is told where to look]{clip="drag: B is told" focus="B.query.input Programs HeldB"}: in the same worker, one step away. :go[It takes the 15 from there]{clip="drag: B works" focus="given HeldB"}, works out `w`, and writes the label.

:go[This answer has a number in it: `w = 16`.]{clip="drag: B has answered" focus="HeldB B.query.value label.text.content"} It has to, for the one who reads `w` is a formula, and formulas are Rust's.

:go[`total` runs, then `dot.x`.]{clip="drag: what reads it runs 3" focus="B.query.value total.let.value dot.transform2d.x"} Each cell runs after all that it reads. That is what the order of the graph is for.

## One picture

:go[Only now a frame is drawn.]{clip="drag: the frame is drawn" focus="total.let.value dot.transform2d.x Canvas"} The ruler was ready long ago. It waited for the others, so that no frame shows a new ruler beside an old bar.
