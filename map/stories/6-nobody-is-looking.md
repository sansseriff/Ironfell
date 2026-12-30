# Nobody is looking

::view[The same graph. `far` and `further` are on a page that is not shown.]{show=iron inside=unseen}

A document can have a hundred pages, and one is looked at. The cells of the others are **asleep**. They keep their last value, and here that is 6 and 7.

:go[`a` becomes 3.]{unseen="a is 3" focus="graph.a graph.another graph.buckets"} `far` reads it, and gets the mark `CHANGED`. What reads `far` gets `MAYBE`: something further up may have changed it. Neither runs.

:go[The drag goes on to 4]{unseen="a is 4" focus="graph.a graph.another graph.buckets"} :go[and to 5.]{unseen="a is 5" focus="graph.a graph.another graph.buckets"} The marks are there already, so nothing at all happens on the other page. However long a drag is, a sleeping page is marked once.

:go[Now the other page is shown.]{unseen="another page is shown" focus="graph.another graph.buckets"} Both cells wake. Only the one with `CHANGED` goes into a bucket.

:go[`far` runs, and is another]{unseen="far runs" focus="graph.another graph.buckets"}, so :go[`further` runs as well.]{unseen="further runs" focus="graph.another graph.buckets"} Each ran once for three changes. Had `far` come to the same value, `further` would have woken for nothing, and not have run.
