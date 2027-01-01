# Winding a signal round a circle

::view{show=fourier-winding}

Here is the plan. :go[We build a small mathematical machine]{@151.7-151.8 winding=1.55} that is indifferent to most frequencies, and :go[reacts strongly to one of them.]{@153.7-156.8 winding=matching} Once it can do that for one note, it can pull a chord apart.

Start from nothing but :go[a clean signal]{@159.7-160.3 plane=0 wound=0 speed=0 turns=0 label=0 drawn=0} :go[that goes up and down]{@160.3-161.7 drawn=4.4} :go[three times each second,]{@161.8-163.5 braces=3 edges=1 label=1} slow enough to draw every beat. :go[That is its name from here on.]{@164.6-165.4 braces=0 edges=0 label=2}

We only look at :go[a piece of it,]{@168.3-170.2 portion=1} :go[no more:]{@170.5-171 portion=2} :go[from zero]{@171.7-172.8 bound=first until=between}:step{@172.8-173.6 as=between} :go[to about four and a half seconds.]{@173.7-174.9 bound=last until=seen}:step{@174.9-175 as=seen}

Now the one idea that everything else grows from. Take the graph, :go[lay a plane with a circle beside it,]{@178.2-179 plane=1} and :go[bend the whole graph round that circle.]{@179.2-181.9 bend=1}:step{@181.9-181.9 wound=1 winding=0.17} :go[Wind it a little tighter.]{@182-185.4 winding=half}

What exactly is being drawn? :go[Dim the curve for a moment.]{@186.7-187.1 rest=0.35} Picture an arrow that turns steadily, and :go[at each moment is as long as the graph is high.]{@187.1-190.6 hand=1.01} :go[Where the graph peaks, the curve swings far out,]{@190.6-194.9 hand=2.26} :go[and where it dips]{@194.9-198.8 hand=3.4} :go[the curve comes back in close to the middle.]{@198.8-202.3 hand=4.4 rest=1}

At this speed :go[two seconds of signal]{@203.1-206.3 ray=2.15} :go[make one whole turn.]{@206.3-209.7 ray=4.4 turns=1} So the arrow :step{@210-210.1 rest=0 speed=1}:go[goes round at half a turn a second.]{@210.15-215.1 hand=8.8}:step{@215.1-215.2 rest=1}

Keep two frequencies apart here, because they are easily mixed up. One :go[belongs to the signal:]{@219.5-221 boxed=signal until=counted} :step{@221-221.5 as=counted}:go[beat after beat, three to each second.]{@221.6-224.5 beats=13}:step{@224.6-225 beats=14} The other :go[belongs to the winding,]{@225.9-227 boxed=winding until=wound}:step{@227-227.1 as=wound} and :go[says how often the graph goes round the circle in a second.]{@227.15-232.7 ray=8.8}

That second one is ours to choose. :go[Wind faster,]{@234.7-237.8 winding=1.23} :go[or slower,]{@239.6-242.7 winding=slow} and the picture is another one each time. :go[Some are plain,]{@244.6-247.8 winding=0.79} :go[some are intricate,]{@248.8-249.2 winding=1.23} and a few are lovely. :go[None of them is anything more]{@251.5-254.5 winding=half} than :go[the same signal,]{@256.6-257 speed=0 turns=0 rest=0.35 hand=9.57} :go[wrapped round a circle.]{@257-260.2 hand=10.47}:step{@260.3-260.8 winding=0.79 speed=1 turns=1 rest=1 hand=13.2}

The dashed lines on the signal help to keep count: :go[each marks one full turn.]{@262.8-269 ray=11.35} When they are :go[closer together, a turn takes less of the signal.]{@269.2-272.3 winding=1.55 line=false}

You may already suspect that something happens :go[when the winding keeps step with the signal,]{@277.2-280.4 winding=matching} at three turns a second. Follow the arrow once more. :go[Every peak is drawn on the right,]{@282.9-289.9 hand=15.2} :go[and every valley on the left.]{@289.9-297.9 hand=17.45}

How could a machine notice that? :go[Say the graph is a piece of wire,]{@297.9-298.6 winding=1.03 arrow=false hand=17.6; compact=true until=held} :go[with some weight to it,]{@299.1-299.9 creature=1 wire=0.5} :go[bent into this shape.]{@303.3-304.3 wire=1 as=held} It balances :go[about one point,]{@304.4-305.5 center=1 pointer=1} :go[its centre of mass.]{@305.5-307 named=1} :go[That is the red dot.]{@307-307.6 creature=0 pointer=0}

Turn up the winding, and :go[the dot fidgets, but never goes far:]{@307.6-337.4 winding=matching} the peaks and valleys are spread all round, and cancel out. Only when the winding :go[meets the beat of the signal]{@337.4-341.9 hand=19.15 arrow=true} do all the peaks gather on one side, and the dot is pulled away to the right.

That is worth writing down. :go[Move things aside,]{@342-343 corner=1 arrow=false} and :go[make room for a plot]{@343.3-344.6 plot=1} of where the dot is for each winding frequency. :go[It moves in two directions,]{@349.2-353 wander=1} but for now :go[we only keep how far to the right it is.]{@353.2-354.3 title=1}

:go[Begin with no winding at all.]{@354.8-358.1 winding=0} All the wire lies on one line to the right, and so does its centre. :go[Wind it a little,]{@364.2-373.2 winding=0.2 swept=0.2} and the dot falls back to the middle. :go[It stays near there,]{@373.3-381.9 winding=1.5 swept=1.5} trembling slightly, :go[until the winding reaches three.]{@382.2-390.8 winding=matching swept=3} There is a spike! Past it :go[everything spreads out again]{@391.1-398.8 winding=4 swept=4} :go[and the line goes flat.]{@399.2-406.9 winding=5 swept=5}

These three pictures are the heart of it, so take them one at a time. :go[First the signal,]{@407.6-408.4 looking=signal} :go[how strong it is at each moment.]{@408.4-409.8 glow=1}:step{@411.9-412 looking=none} :go[Then the same signal wound up in the plane,]{@412.4-412.8 looking=winding glow=0} :go[at some speed we choose.]{@413.2-414.8 glow=1}:step{@416.4-416.5 looking=none} :go[And last the plot:]{@416.7-416.9 looking=plot glow=0} :go[for every speed, where the centre of the wound up signal is.]{@417.2-418.8 glow=1}:step{@422.4-422.7 looking=all glow=0 compact=true}

What about the tall part at the very beginning? :go[Go back there.]{@423.1-425.4 winding=0.03} It comes from the signal never going below zero. :go[Slide it down until it wavers about zero]{@430.9-432.9 lift=0} and the tall part is gone; :go[lift it up again]{@433.1-435.2 lift=1} and it returns. :go[With the signal down there,]{@436.1-437.7 lift=0} :go[try all the windings once more:]{@438.5-450.3 winding=matching} the spike at three is the only thing left.

A signal with negative strength is an odd thing to picture, so :go[we keep the raised one,]{@454.2-456.3 lift=1} and remember that :go[raising or lowering it]{@456.5-458.2 lift=0} :go[only changes the part near zero.]{@459.8-462 lift=1} For telling frequencies apart, :go[look at the bump at three.]{@466-468 light=1}

This plot deserves a name. For now it is :go[the “almost Fourier transform” of the signal.]{@471.5-473.8 almost=1}
