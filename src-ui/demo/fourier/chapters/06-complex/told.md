# One formula for the whole machine

::view{show=fourier-complex}

So far the machine reports a single number: how far to the right the balance point lies. :go[That was enough]{@714.5-715.3 back=5} to find the notes in a chord. It is also careless. :step{@716.36-716.36 scene=plane}:go[Look at the wound signal once more, large this time,]{@716.45-727.25 winding=beat} and keep an eye on the red dot. It strays upwards and downwards as well, and we never wrote that down.

## Two numbers that behave as one

:go[Clear everything away but the dot.]{@728.1-728.7 lit=0 speed=0 panel=0} A place on a plane takes two numbers, yet there is an old trick for holding both in one hand: :go[call it the complex plane.]{@728.8-730.5 title=1} :go[Count to the right in ones, and upwards in steps of i,]{@731-732 numbers=1} and every place on it :go[is one complex number.]{@734-734.5 value=1} :go[Move the dot about,]{@734.68-744.78 wander=1} and its two parts, the real one and the imaginary one, follow it.

Why go to the trouble? Because these numbers know how to turn. :step{@748.6-748.6 drawn=0 lit=1}:go[Winding is nothing but turning,]{@748.8-752 drawn=1} and :go[in this language it becomes very short.]{@752.1-752.7 lit=0}

:go[Put the dot away]{@754-754.5 point=0}:step{@754.6-754.75 value=0} and :go[take e to the power of a number times i.]{@754.85-755.6 arrow=1} Let that number grow, and the arrow does not get longer: :go[it swings round.]{@755.6-758.7 angle=2} This is Euler’s formula. The number in the exponent is a distance: :go[go that far along the circle,]{@760-760.7 walked=1} beginning on the right and keeping to the left-hand bend. Here it is :go[two units of way]{@760.9-761.6 units=1} on a circle of radius one.

:go[Never mind the two.]{@766-766.6 units=0} How far is it :go[all the way round?]{@766.7-772.7 angle=round} Twice pi, a little over six.

## A hand that keeps time

Now let the distance grow with the clock. :go[Write 2π, then i, then t]{@777-777.7 formula=1} in the exponent, :go[with t for the seconds gone by.]{@778-778.6 way=0} :step{@781.5-781.5 way=1}:go[Each second is worth one full round.]{@781.8-782.4 way=0} :go[Start the clock,]{@783.7-784.03 pointed=time} and :go[the arrow does a turn a second, for as long as you care to watch.]{@784.04-797.04 seconds=13}

That is rather quick. To set the speed ourselves, :go[we put a frequency f in front of the t.]{@797.3-797.7 pointed=frequency f=1} :step{@798-798 rate=tenth}:go[It tells how many turns fit in a second.]{@798.5-801.3 seconds=15.8} :go[Make it a tenth,]{@801.3-801.7 pointed=tenth seconds=16.2} and :go[ten seconds go by before the arrow is home again.]{@801.7-814.1 seconds=28.6}

:step{@814.15-814.15 scene=groups}Why an exponent should turn anything at all :go[is a story of its own.]{@814.16-814.65 groups=1} In short: :go[sliding on one plane]{@815-817.5 slide=0} is :go[turning on the other.]{@819.45-821.9 slide=half seconds=22.3} :go[We leave it there]{@824-824.25 groups=0} and use the result.

:step{@824.27-824.27 scene=question}:go[What is it good for?]{@824.3-825.75 asked=1} :go[A fair question.]{@826.5-826.8 asked=2} It lets us say “wind up this graph” in a handful of symbols.

## The signal climbs on

:step{@829.35-829.35 scene=plane}One habit first. :go[Our arrow goes round against the clock,]{@829.4-838.65 seconds=31.55} while everyone who works with Fourier transforms lets it go with the clock. :go[A minus sign in the exponent]{@838.95-839.45 pointed=nothing minus=1 seconds=30.7} is all it takes, and :go[the arrow goes the other way.]{@839.45-843.65 seconds=26.5} :go[Good.]{@843.7-844.4 arrow=0}

:go[Bring back the signal,]{@845.85-846.4 title=0 panel=1} two even beats a second, and :go[give it a short name, g(t).]{@849.7-850.5 name=1} Now :go[multiply the two.]{@853.2-854.1 scaled=1} :step{@854.1-854.1 hand=0 drawn=1 lit=1 hands=1 winding=flower}The exponential says which way to point, the signal says how far, and :go[the tip of the arrow, growing and shrinking as it turns, leaves the wound up graph behind it.]{@854.12-868.8 hand=end}

Stop here for a moment. :go[Those few symbols]{@870.05-870.7 boxed=formula teacher=here} are :go[the entire winding machine,]{@871.2-871.7 teacher=pointing} with :go[its speed as a letter you can change.]{@873.2-873.8 teacher=delighted} :step{@877.15-877.15 scene=machine winding=0.17}:go[Bending the graph round the circle]{@877.3-879.85 bend=1} and :go[winding it tighter]{@880.05-882.95 winding=0.5}: it is all in there.

## Where it balances

One part is still missing. :step{@884.1-884.1 plot=true winding=slow}:go[We wanted the centre of mass for each speed,]{@884.15-888.2 winding=flower} and it needs a formula too. :step{@889.35-889.35 scene=plane}:go[Go back to the plane,]{@892.6-893.1 boxed=2 teacher=gone hands=0} and :go[let the signal fade a little.]{@893.9-894.6 thin=1}

A rough answer is easy. :go[Pick some moments of the signal,]{@895.2-896.3 sampled=few} :go[find each of them on the wound up graph,]{@896.75-898.75 carried=few thin=2} and take their average. In symbols: :go[a sum, and a division by how many there are,]{@900-900.7 sum=1} with :go[a little k to number the moments.]{@901.1-901.6 index=1} :go[Point after point goes into the sum.]{@901.9-903.6 adding=1}

Twenty points are a coarse net. :go[Take a hundred,]{@909.2-910.4 sampled=more} :go[and the average gets better;]{@910.75-912.65 carried=more} :go[take five hundred,]{@913.2-914.3 sampled=most} :go[and they nearly run together.]{@914.75-916.65 carried=most} :go[Let them become a line,]{@920.4-921 sampled=gone carried=gone} and :go[the sum becomes an integral,]{@921.1-921.8 limit=1} divided by :go[how long we listened.]{@923.15-924 boxed=interval}

:go[An integral of complex numbers]{@927.2-928.3 boxed=4 student=puzzled} can look forbidding, and you need not be able to work one out. Read it as a sentence. :go[All of it together]{@937.15-937.85 boxed=whole} says: :go[the point where the wound up graph balances.]{@938.4-939 student=thinking mass=1}
