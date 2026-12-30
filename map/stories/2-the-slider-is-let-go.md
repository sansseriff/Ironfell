# The slider is let go

::view[The same page, right after the drag.]{show=iron recording=drag drag="the frame is drawn"}

The picture is as it should be, but nothing is written down: in :e[the document]{Document}, `pitch` is still 2, and there is nothing to undo.

:go[The hand lets go.]{drag="it is written down" focus="Document History pitch.let.value"} Now 3 is written into the document, as one transaction, however many steps the drag had. One undo takes all of it back. The preview is taken away.

:go[What reads `pitch` runs again]{drag="what reads it runs 4" focus="pitch.let.value ruler.size.w A.query.input"}, though 3 it was and 3 it is. The preview goes before the value is written, so for a moment the graph has the old one. This is work for nothing, and it is on the list of what is to be mended.

:go[So A is told once more: `pitch = 3`.]{drag="A is told 2" focus="A.query.input Programs HeldA"} :go[Its signal has a 3 already. Nothing runs.]{drag="A works 2" focus=HeldA}

:go[“Nothing is new”, in 29 bytes.]{drag="A has answered 2" focus="HeldA A.query.value B.query.input"} :e[`A.query.value`]{A.query.value} stays as it is, so B is not asked, and no frame is drawn. A change goes only as far as something is different.
