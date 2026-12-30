# Another formula

::view[The same graph. This time it is the formulas that change.]{show=iron inside=formula}

:go[`sum` no longer reads `a`. It reads `colour`.]{formula="sum reads others" focus="graph.a graph.sum graph.colour graph.both"} One link goes and one comes. In :e[the list]{graph.cells} two numbers are written in other places.

:go[Now `sum` stands too low.]{formula="it moves up" focus="graph.up graph.sum graph.buckets"} It has to be higher than `colour`, so it goes up by two, and `both` goes up with it. Nothing else moves. Heights are put right only from the cell that changed, onwards.

:go[`sum` runs in its new place]{formula="sum runs" focus="graph.up graph.buckets"}, and then :go[`both`.]{formula="both runs" focus="graph.up graph.buckets"}

:go[And if `big` were to read `both`?]{formula="big is refused" focus="graph.big graph.up"} `both` reads `sum`, `sum` reads `colour`, and `colour` reads `big`. No height would be right for a circle. It is refused before the document has it, so the graph never sees one that is written like this.

:go[Then `a` is dragged again.]{formula="a is 3" focus="graph.a graph.up graph.buckets"} `twice` runs, and `both`. `sum` does not: it has nothing to do with `a` any more.
