# Where does the recording end?

::view{show=fourier-bounds}

:go[We can now read the integral]{@1106.5-1107 winding=2.104} :go[as a picture of a signal winding around a circle.]{@1107-1107.52 expand=1 winding=2.17} :go[But look again]{@1107.52-1108.03 winding=2.238} :go[at the two small labels on the integral sign.]{@1108.04-1109.9 scene=aside reaction=1}

:go[Suppose you record a single note.]{@1111.46-1112.5 scene=signal} You press a button to start the recording and press it again to stop. :go[Only the sound in between]{@1112.55-1113.38 interval=2} goes into the calculation. :go[The first press gives us the lower limit,]{@1113.67-1114.32 boxed=1} :go[the second the upper one.]{@1114.54-1115.38 boxed=2}

## Listening for longer

:go[Open a maths book,]{@1116.78-1117.3 boxed=3} though, and you might find :go[two infinity signs]{@1117.63-1118.31 limits=infinite} in those places. :go[They ask us to take in the whole signal,]{@1118.68-1120.32 interval=7.11} however far back it began or far ahead it continues.

Here is a way to make sense of that request. :go[Come back to our short recording.]{@1123.07-1124.77 interval=2} :go[Put zero in the middle, with two seconds of sound on either side.]{@1125.13-1125.73 limits=numeric}

:go[Keep the winding frequency fixed.]{@1126-1127 scale=0.978} :go[Start a little earlier and stop a little later,]{@1127-1129 scale=0.844} :go[then do the integral again.]{@1129-1130.5 scale=0.69} :go[Keep moving both ends out.]{@1130.5-1131.8 scale=0.54} :go[For this note, the extra turns are tiny.]{@1131.8-1133.2 scale=0.318} :go[The sum settles down.]{@1133.2-1134.4 scale=0.142} :go[Its limit is the value of the transform]{@1134.4-1135.02 scale=0.076} :go[at that frequency.]{@1135.02-1135.68 scale=0.05 more=0.5}

:go[Does that finish the story?]{@1135.68-1136.16 more=1} :go[Hardly!]{@1136.7-1137.15 emphasis=1}

## How short can a note be?

:go[Try stretching a bell-shaped pulse.]{@1139.11-1140.35 scene=pulse stretch=1.825} The red curve below shows its Fourier transform. Both curves are drawn to the same peak height. :go[Make the pulse longer still, and its frequencies bunch together.]{@1141.41-1142.62 stretch=3.16}

:go[That trade-off is a glimpse of the uncertainty principle.]{@1143.04-1143.5 inset=0.8} :go[Now squeeze the pulse.]{@1143.5-1143.84 inset=1 stretch=1.414} :go[For a pulse half as long,]{@1143.84-1144.57 stretch=0.707} the spread in frequency is twice as great. :go[A quick tap]{@1145.78-1146.92 stretch=0.316} :go[can cover a whole range of pitches.]{@1148.03-1149.19 stretch=0.114}

## One last question

:go[Could we do better with a different pulse shape?]{@1149.44-1150.34 choice=1} :go[For more, subscribe to 3Blue1Brown,]{@1150.73-1151.18 subscribe=1} or :go[pick another lesson]{@1152.51-1153.16 binge=1} :go[and see where it leads.]{@1153.16-1159.93 players=39.27}

:go[This lesson follows “But what is the Fourier Transform? A visual introduction” by 3Blue1Brown.]{@1161.12-1168 scene=credits rows=7.91} :go[The words and programs were made anew in Iron.]{@1168-1175 rows=15.96} :go[Thank you for following along.]{@1175-1180.62 rows=22.42}
