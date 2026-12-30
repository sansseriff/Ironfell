# A change goes through the graph

::view[The inside of `reactive`, with another small page in it. It has no programs, so nothing leaves Rust.]{show=iron inside=change}

:e[`a`]{graph.a} and :e[`b`]{graph.b} are params. The other cells have a formula each. A cell stands in the column of its **height**: one more than the highest formula it reads. Below each column is :e[the bucket]{graph.buckets} for that height. At the bottom is :e[the list]{graph.cells} all cells are in, and there a link is just a number.

## Who has to run

:go[Someone drags `a` to 3.]{change="a is 3" focus="graph.a graph.buckets graph.another"} The cell has a list of its readers, so nobody looks for them. Three of them go into the bucket of their height. The fourth is on a page nobody sees: it is marked, and that is all.

## The lowest goes first

:go[`big` runs, and it is 0 as before.]{change="big runs" focus="graph.big graph.colour graph.buckets"} So nothing is said to :e[`colour`]{graph.colour}. It is not even put into a bucket. This is where most changes end.

:go[`twice` runs and is another.]{change="twice runs" focus="graph.twice graph.both graph.buckets"} It tells its reader, and :e[`both`]{graph.both} goes into the bucket for height 1.

:go[`sum` runs and tells the same reader.]{change="sum runs" focus="graph.sum graph.both graph.buckets"} `both` is in its bucket already, and stays there once.

:go[Only now does `both` run.]{change="both runs" focus="graph.both graph.buckets"} All that it reads stands lower, so all of it is done. It runs once, and never sees a new `twice` beside an old `sum`.

Four cells ran of the seven. How many cells the document has makes no difference: nobody went through :e[the list]{graph.cells}.
