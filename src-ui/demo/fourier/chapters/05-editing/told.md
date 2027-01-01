# Taking a whistle out of a recording

::view{show=fourier-editing}

:go[Imagine playing back a recording. The speaker comes on,]{@643.5-645.6 recording=1} and :go[there’s a shrill, steady whistle over everything you wanted to hear.]{@645.6-649.6 listen=1} Where could you cut it out?

:go[Look at what the speaker gets.]{@650.45-650.95 scowl=1} :go[The blue line gives the voltage that drives the cone, moment by moment.]{@652.25-658.5 trace=1} The whistle is there at every instant. Cutting out a stretch of time would leave a hole in the recording.

## A cut in frequency

There’s another place to make the cut. :go[Lay out the same sound by frequency.]{@664.1-665.6 transform=1} Now the whistle has :go[a little patch all to itself,]{@667.1-669.1 highlight=1} far to the right. :go[Take in the small ripples on either side of its peak]{@670.15-671.15 width=1.6} and :go[turn that tone all the way down.]{@671.15-673.05 gain=0}

The four lower tones still have their old strengths. What would the speaker do if we played just those four together?

:go[The inverse Fourier transform takes us back to the speaker’s instructions.]{@681.8-683.45 inverse=1} :go[Build a wave from each remaining peak and add them.]{@684.2-685.22 reconstruct=1} Compare the new blue line with the faint one behind it. The broad rises and falls survive. The quick little shiver has gone.

## Can the machine run backwards?

:go[How does that inverse work?]{@688.9-690.6 scene=class question=1} :go[What if we used the very same machine twice?]{@691.55-692.5 ponder=1}:step{@693.3-693.72 blink=1}

:go[Start with a single wave, two beats to the second.]{@694.95-695 scene=machine} :go[Take the red plot it produces and put that in the input slot.]{@695-696 exchange=1} :go[Clear away the old winding]{@696.06-696.92 clear=1} and :go[wrap the spike around the circle.]{@697.12-698.22 bend=1}

The spike sits at two. :go[As we raise the winding speed by one, it goes round twice.]{@698.263-701.663 winding=1} :go[Its pull on the centre swings right and left twice too.]{@701.663-705.063 winding=2} :go[There’s the rhythm of our starting wave!]{@705.063-708.463 winding=3}

There’s a catch. :go[We’ve changed the scale and kept only the horizontal part of the balance point.]{@708.463-714.5 winding=4.776} To see what it really takes to recover a signal, we need the rest of the transform.
