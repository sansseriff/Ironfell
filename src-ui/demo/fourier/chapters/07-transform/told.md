# The transform itself

::view{show=fourier-transform}

One formula now holds the whole machine. :go[Take it apart once more]{@942.1-942.15 centred=0 listeners=1}:step{@942.4-942.9 built=1 teller=showing} and see how little there is to it: a turning arrow, :go[driven by time,]{@943.2-943.8 built=2}:step{@943.8-944.5 attending=1} :go[as fast as we like,]{@945.3-946 built=3} :go[stretched by the signal,]{@947.3-947.9 built=4} and :go[averaged over a stretch of time.]{@949.4-949.9 built=5}

That is almost the Fourier transform. :go[One thing still has to change,]{@953.1-954.1 raised=1 saying=0.55 teller=speaking}:step{@954.1-954.9 saying=1} and it makes the formula shorter.

:go[Strike out the division]{@959.5-960.4 machine=1 listeners=0 struck=1} by the length of time. :go[What is left, the integral alone,]{@961.6-962.3 boxed=1} is :go[the real thing.]{@962.7-963.4 called=1}

## A sum, and no longer an average

What does that do to the picture? :go[The centre of mass]{@965.6-967.65 spot=1} is :go[an arrow from zero.]{@967.7-968.3 vector=1} Without the division :go[the arrow is longer,]{@969.5-970.6 scaled=1} by as many times as there are seconds in the signal.:step{@971.8-972.2 scaled=0}:step{@972.45-972.5 taken=0}

So :go[wind up three seconds of it,]{@972.5-973.5 taken=3} and the transform is :go[three of these arrows, one behind the other.]{@976.2-977 copies=1}:step{@978.2-978.9 room=6 copies=2} :go[Wind up six,]{@979.3-980.9 taken=6} and it is :go[six of them.]{@982.3-983.4 copies=3}

:step{@984.2-984.35 lit=0}:go[Make room for more,]{@984.4-985.3 opened=1 copies=4} and :go[wind in step with the signal,]{@985.6-988 winding=matching saying=0 attending=0} at two turns a second. However long :go[the signal goes on,]{@988.2-989.8 taken=12} the centre does not move at all. :go[But the transform grows with every second]{@992.3-994.5 scaled=1} that the note is held.

Why does it stay put? The signal has :go[two beats in each second,]{@995.6-996.2 beats=1} and :go[two is how often we wind.]{@1002.7-1003.9 matched=1} Each turn runs over the one before. :go[The average of them]{@1004.9-1005.9 scaled=0.45} is that of one; :go[only the sum knows how many there were.]{@1005.95-1007 scaled=1}:step{@1008-1008.15 taken=6 scaled=0 beats=0} :go[Hold the note longer]{@1008.2-1009.5 taken=12} and :go[the peak at its frequency is higher.]{@1012.2-1014.4 scaled=1}:step{@1014.4-1014.9 beats=1}

:go[Now miss the beat by a little,]{@1018.4-1022.7 winding=2.107} a tenth of a turn a second or less. With a short signal one could hardly tell. With a long one :go[every turn lands a bit further round,]{@1022.7-1028.85 winding=2.263} until they stand on all sides of zero and cancel. A long signal does two things at once: it raises the peak, and makes it narrow.

## All of it, from the beginning

:go[That was a great deal at once.]{@1028.85-1030.15 corner=1 puzzled=1 teller=waiting asking=0.75 winding=2.296}:step{@1030.15-1030.6 asking=1 winding=2.307}:step{@1030.6-1031.6 winding=2.33}:step{@1031.6-1032.5 puzzled=3 winding=2.35} :go[So let us lay it out quietly,]{@1032.5-1033.85 winding=2.39 teller=smiling} :go[with nothing else on the page.]{@1033.85-1035.1 corner=0 summary=1 winding=2.415}

We begin with :go[a strength that changes over time,]{@1037.3-1038 named=1 guide=showing built=0 machine=0 spot=0} and give it the letter *g*. The transform :go[makes another function of it,]{@1039.6-1040.4 plot=1}:step{@1040.45-1041.5 transformed=1} and this one :go[knows nothing of time.]{@1042.3-1043.9 guide=thinking; framed=time until=asked} :go[It asks for a frequency:]{@1044.2-1045.2 as=asked framed=frequency until=turned}:step{@1045.2-1045.3 as=turned} how often to :go[wind the signal round the circle]{@1046.6-1047.6 wrapped=1 guide=content} in a second.

:go[For every answer there is one value.]{@1047.6-1051.8 reading=0.565} It is written with :go[the same letter]{@1051.8-1053.2 spot=1 reading=0.753}:step{@1053.3-1055.4 reading=1.049; framed=name until=hat} and :go[a small hat on it,]{@1055.4-1057.4 as=hat reading=1.318; framed=hat until=bare}:step{@1057.4-1058.5 as=bare reading=1.466} to say where it came from.

That value :go[does not belong on a line.]{@1058.65-1059.9 given=1 reading=1.627} It is :go[a point of the plane,]{@1060.1-1060.7 center=1 reading=1.762} a complex number, and :go[how far it is from zero]{@1060.7-1062.7 reading=2.037} says :go[how much of that frequency]{@1062.7-1063.3 pointed=1 reading=2.117} :go[the signal has in it.]{@1063.3-1063.95 pointed=0 reading=2.206}:step{@1063.95-1068.9 reading=2.87}

The red curve, then, was only :go[a part of the story:]{@1068.9-1070.6 real=1 reading=3.099} how far to the right the point lies. :go[How far up or down]{@1070.6-1074 reading=3.556} can be :go[a curve of its own,]{@1074-1076.6 imaginary=1 reading=3.906} and the two together say all there is to say.

## The formula, read slowly

:go[One line of writing has all of this in it.]{@1077.5-1078.05 reading=4.035 below=1} :go[Met on its own, it would look forbidding.]{@1078.05-1085.9 reading=4.986} But every piece of it is something you have seen.

:go[The exponential]{@1085.9-1086.9 summary=0 turning=1 rate=time}:step{@1086.9-1087.3 rate=any part=exponential} is :go[an arrow that goes round,]{@1087.7-1090.4 angle=2.02} at :go[the frequency we ask about.]{@1090.4-1091.2 rate=1/10 angle=2.6} :go[Multiplied by the signal,]{@1091.2-1092.2 multiplied=1 part=product hand=2.58 real=0 imaginary=0} :go[the arrow draws the wound up graph.]{@1092.2-1096.9 hand=3.99} And :go[the integral gathers up all of its points,]{@1097-1097.5 sampled=1 over=gathered}:step{@1097.5-1098.1 part=integral}:step{@1098.1-1099.4 as=gathered reading=1.55} which is a centre of mass that counts every second.:step{@1102.7-1103.3 sampled=2}

:go[Put them together]{@1103.3-1104.3 summary=1 reading=1.738} and you can look at the formula and :go[see a graph being wound round a circle.]{@1104.3-1106.5 reading=2.034}
