# A program is slow

::view[The same page. This time A needs longer than a frame.]{show=iron}

:go[The hand moves to 3]{clip="late: the hand moves" focus="Document pitch.let.value ruler.size.w A.query.input"}, :go[the ruler and A's input follow]{clip="late: what reads it runs" focus="pitch.let.value ruler.size.w A.query.input"}, and :go[A is told.]{clip="late: A is told" focus="A.query.input Programs HeldA"} So far all is as before.

:go[A works, and works.]{clip="late: A works" focus="HeldA given"} The engine sleeps until the answer is there, :go[but never longer than 8 ms.]{clip="late: 8 ms are over" focus="StoreCore"} Then it goes on without. A page with a slow program in it still moves with the hand.

:go[The hand is at 4 by now.]{clip="late: the hand moves 2" focus="Document pitch.let.value ruler.size.w A.query.input"} :go[The graph follows]{clip="late: what reads it runs 2" focus="pitch.let.value ruler.size.w A.query.input Programs"}, and A is due again. But a batch is out, and there is one at a time: A has to wait in `work`.

:go[The frame is drawn with what there is.]{clip="late: the frame is drawn" focus="Canvas"} The ruler is where the hand is. The bar, the label and the dot are from before: old, but all from the same moment.

:go[Then the answer comes, to a question that is no longer the newest.]{clip="late: A has answered" focus="HeldA A.query.value bar.size.w Programs"} It is taken all the same. If only the newest counted, a hand that never rests would never see the bar move.

:go[B is due.]{clip="late: what reads it runs 3" focus="A.query.value B.query.input Programs"} A has work too, and it is A's turn that would make B's stale. Yet `above` says who just answered, and :go[those behind it go first]{clip="late: B is told" focus="B.query.input Programs HeldB"}. So :go[B works on the 15]{clip="late: B works" focus="given HeldB"}, :go[it answers]{clip="late: B has answered" focus="HeldB B.query.value label.text.content"}, and :go[the end of the line gets its turn]{clip="late: what reads it runs 4" focus="B.query.value total.let.value dot.transform2d.x"}. Otherwise a slow program at the front would hold up the end for good.

:go[Now A goes again, with 4.]{clip="late: A is told 2" focus="A.query.input Programs HeldA"} There is no 3½ to catch up with: what the hand passed on the way was never sent. :go[It works]{clip="late: A works 2" focus="HeldA given"}, :go[answers]{clip="late: A has answered 2" focus="HeldA A.query.value bar.size.w"}, and :go[B]{clip="late: what reads it runs 5" focus="A.query.value B.query.input Programs"} :go[follows]{clip="late: B is told 2" focus="B.query.input Programs HeldB"} :go[as]{clip="late: B works 2" focus="given HeldB"} :go[before.]{clip="late: B has answered 2" focus="HeldB B.query.value label.text.content"}

:go[The last formulas run]{clip="late: what reads it runs 6" focus="B.query.value total.let.value dot.transform2d.x"}, :go[and the page is whole again.]{clip="late: the frame is drawn 2" focus="total.let.value dot.transform2d.x Canvas"}
