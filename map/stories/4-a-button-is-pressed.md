# A button is pressed

::view[The same page. “add” belongs to program A.]{show=iron}

What the button does is written in JavaScript. A counts the clicks, which nobody else knows of, and asks for `pitch` to be one more. The clicks are A's own. `pitch` belongs to the document.

:go[The press becomes a call, and waits in `acts`.]{clip="click: a button is pressed" focus="Programs Canvas"} Rust cannot run it. :go[It goes to A as a batch of its own.]{clip="click: A is told" focus="A.query.input Programs HeldA"}

:go[A counts the click.]{clip="click: A works" focus="HeldA"} `clicks` is a signal, so `v` runs, and what draws the bar.

:go[But the answer says nothing of the bar. It says: set `pitch` to 3.]{clip="click: A has answered" focus="HeldA Document pitch.let.value"} A cannot write that itself. The document does, as one transaction, so a click can be undone like any edit.

:go[From here on it is a change like any other.]{clip="click: what reads it runs" focus="pitch.let.value ruler.size.w A.query.input"} The ruler runs, and A is due, :go[for it reads `pitch` as well.]{clip="click: A is told 2" focus="A.query.input Programs HeldA"}

:go[Only now does A draw]{clip="click: A works 2" focus="HeldA given"}: `3 * 5` and the one click make 16. :go[The bar is sent once]{clip="click: A has answered 2" focus="HeldA A.query.value bar.size.w"}, with both changes in it, and never with one of them.

:go[B is due]{clip="click: what reads it runs 2" focus="A.query.value B.query.input Programs"}, :go[is told]{clip="click: B is told" focus="B.query.input Programs HeldB"}, :go[works]{clip="click: B works" focus="given HeldB"} and :go[answers]{clip="click: B has answered" focus="HeldB B.query.value label.text.content"}. :go[The formulas run]{clip="click: what reads it runs 3" focus="B.query.value total.let.value dot.transform2d.x"}, and :go[the frame is drawn.]{clip="click: the frame is drawn" focus="total.let.value dot.transform2d.x Canvas"}
