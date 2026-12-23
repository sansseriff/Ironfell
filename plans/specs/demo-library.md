# What the seven demos still build by hand

22 December 2026 · iron_engine WebGPU · [Demo](demo.md) and
[standard component catalogue](../../core/iron_document/src/standard.rs)

## Start with the value people drag

Every page draws a draggable numeric value. Three models contain the
same 2,068-character `control` function. Each wires a pill and a slider
thumb to the same input at different drag sensitivities. Copying that
code also copies the responsibility for snapping and keeping the number
and thumb together.

Extend [std:slider](../../core/iron_document/src/std/slider.component.js).
It already has a typed level, range, step, unit, label, readout, suffix,
precision and colors. Give the readout a horizontal drag and allow the
track to be hidden. Add numeric snap values, an optional labeled mark,
a fill origin and drag sensitivity in units per pixel. Snaps must override the normal
step so that the default 0.1 grid can still reach Tc near 2.2692.
The Ising field and doublet angle fill from zero in either direction.

Test the Ising temperature first. Drag either surface across Tc, cancel, then commit and undo once.
Both surfaces and the simulation must agree. Then try the beam
and the filter's linear Q pill with no track.
The cutoff needs a logarithmic mapping. The trade-off's nearest-curve
search and the lens's inverse curvature remain model actions.

## Second priority · numeric readouts

All seven pages draw these too. Start with controls because every one
also has to preserve reversible gestures. Then cover the 25 readouts
with one composable value, inline unit, one or two notes, a warning
color and an optional fraction bar. The beam needs a threshold marker.

| Page | Model | Readouts |
| --- | --- | ---: |
| Heatsink | `#1L` | 3 |
| Beam | `#2y` | 3 |
| Filter | `#4G` | 6 |
| Solar | `#5b` | 4 |
| Ising | `#6P` | 4 |
| Doublet | `#7q` | 3 |
| Coax | `#8s` | 2 |

## Evidence by page

The IDs identify model sources in the
[demo document](../../src-ui/demo/demo.json), under `facets.query`.
The suggestions below are opportunities. They have not been implemented.

| Page | Hand-built today | Library opportunity and boundary |
| --- | --- | --- |
| Heatsink | `#1E` draws paired controls. `#16` makes a 120-cell raster key and two flow arrows. `#1S` measures each legend entry. | A continuous color scale could take stops, limits, unit and ticks from the same data as the field. Use `ui.labels` for the operating-point tag. Keep pin temperature sampling in the model. |
| Cantilever beam | `#2c` draws two scrubbers. `#2q` draws stress bands, a yield label and a moving maximum. `#2R` poses three boxes per segment. | Support discrete thresholds and a value marker on the color scale. A later repeated-section component could take a list of keyed poses and colors. Keep the load handles and 168 segment parts independently addressable. |
| Achromatic doublet | `#7q` copies controls and readouts. `#7x` adds spot clouds and RMS and diffraction rings to the square plot. `#7c` constrains the lens while dragging. | Reuse a point layer with an equal scale on both axes and radii in data units. Keep Sellmeier coefficients, refraction, vignetting and the surface constraints in JS. |
| Ising model | `#6P` copies controls and readouts. `#6I` paints a periodic lattice and draws its two-color key. | Use the slider mark at Tc and ordinary legend swatches. The raster and stroke actions already exist. The brush's periodic boundary, scan and Monte Carlo steps belong to this model. |
| Low-pass filter | `#3v` couples a cutoff pill, Q pill and vertical hit strip to the log plots. `#4U` builds resistor zigzags and capacitor plates. `#49` lays out a horizontal key. | Link cutoff to the plot domain and try `ui.labels` for the −3 dB tag. Reusable schematic symbols need terminals and label slots. The component choice, E24 rounding and transfer function are code. |
| Solar + battery | `#5b` draws four measured summary cards with progress tracks, a nine-entry legend, two scrubbers and event labels. | Compose a readout with an optional fraction and note. Keep the existing `ui.labels` collision handling. Preserve the distinct 0.1 kW and 0.5 kWh steps. |
| Cryogenic coax | `#8z` copies controls. `#8s` lays out readouts and two horizontal budget bars. `#9E` still builds helical strands around the sleeves. | A new stacked bar layer is low priority given one use. The current stack draws areas. A swept profile along a path could share strand construction if a second use appears. Keep the opening mask, heat solver and material choice in code. |

## Reuse what already exists

- [std:readout](../../core/iron_document/src/std/readout.component.js)
  has a value, label and reference. The same 758-character `tiles` helper
  in `#6P`, `#7q` and `#8s` adds measured inline units, notes and
  dividers. Try a row of readouts with a unit and a note slot. Check long
  values at both pixel densities. Keep dividers and headers in the parent.
  Eleven models also share the same `card` helper. One local definition
  with a content slot can own this demo's radius, spacing and title.
- [std:legend](../../core/iron_document/src/std/legend.component.js)
  has line, dash, dot and area swatches. Try a horizontal layout with
  wrapping and an outlined point before adding another legend. A
  continuous or threshold scale needs positions and values, which this
  list of categories cannot express. Existing `std:dimension` and
  `std:callout` cover plain dimensions and leader notes.
- Heatsink color stops are literal RGB in `#f` and `#AW`, while the
  key in `#16` uses theme tokens. Changing those tokens could separate
  the key from the field. Share stops across the body, cut and key.
- Seven filter models repeat the same 1,032 characters from `trimNum`
  through `inertAll`. Share engineering notation and unit formatting
  in code. Keep filter-specific labels with the circuit.
- The 2,220-character `simulate` function appears identically in `#5U`
  and `#5b`. Keep the scrub action with its handles. It currently returns
  `set` only on release. A move can preview proposed values in that
  model and its consumers, but `#5U` is upstream and reads the authored
  parameters. Test splitting out the handles as a producer, passing
  previewed peak and capacity into the single simulation, then drawing
  the result downstream. Avoid a dependency back to the controls.
  Hold the domain for the stroke. At 10 kWh the lower bound changes
  from −6 to −8 kW at 6.4 kW peak. Check pointer alignment through that
  transition, the 29 displayed steps, Escape and one undo before deleting
  the second copy. Keep the energy solver in the model.

Counts compare each named function through its closing brace,
including whitespace. They measure source duplication. Start with one
control and measure worker requests as well as pixels and undo. A shared
definition that runs once per mark can make a busy page slower.

## Drag results in iron_engine

M5 Mac, fast WebGPU build, headed Chrome, 1680 × 1000 CSS px at 2×.
[Before](../../benchmarks/render/demo/d100ad80.txt) and
[after](../../benchmarks/render/demo/2883ad37.txt) used the same original
`fps.mjs` on port 5385, one 1.5 s out-and-back gesture each. The
[checked-in driver](../../.claude/skills/run-iron/fps.mjs) also allows
500 ms for undo to settle, identifies the engine and handles zero draws
separately. In both recorded runs the cut answered during the gesture.
The raw logs label KiB as KB. Counts are draws requested per second,
including other page motion. Small differences need repeated runs. Ignore the original rim's
per-draw costs since its denominator was zero.

| Drag | d100ad80 | 2883ad37 | Worker observation |
| --- | ---: | ---: | --- |
| Doublet rim | 0 | 56 | All six models answered 55 times/s while held. |
| Heatsink airflow | 30 | 42 | 61 dropped heatsink answers fell to zero. The field now sends 290 KiB. Uploads rose from 510 to 608 KiB/draw. |
| Heatsink cut | 48.7 | 50.7 | Section reply fell from 1,842 to 96 KiB. Collection fell from 11.2 to 1.3 ms/draw. |
| Beam load | 37.3 | 40.7 | Beam and physics both answered 40 times/s. Previously 73 and 37. |
| Filter cutoff | 46 | 42.7 | Bode and design both answered 58 times/s. Previously 69 and 35. See the cache hits below. |
| Solar peak | 19.3 | 19.3 | 29 draws. Reply grew from 56 to 78 KiB. Graph time rose from 8.6 to 10.3 ms/draw, including model waits of 4.9 and 6.0 ms. |
| Coax dot | 60.7 | 60.7 | Only the trade-off and clocked signal answered while held. Readouts and thermal plots change on release. Live linked updates remain unmeasured. |
| Ising temperature | 52 | 56.7 | Both placed histories answered once per simulation answer. |

The [instrumented transport and peak trace](../../benchmarks/render/demo/transport-and-peak.txt)
recorded the intermediate cut costs and the solar peak sequence before
binary transport. The peak visits 15 settings from 5 to 6.4 kW and
back. Removing consecutive repeats leaves 29 steps across 88 results.
The 19.3 draws/s follow that step size.

A separate [cutoff trace](../../benchmarks/render/demo/filter-trace.txt)
used the same gesture and counted `eval` events by node, consecutive
changes in `inputHash` and memo hits. For both design and Bode, 88
requests included 24 cache hits, leaving 64 changed inputs and 64 draws.
The drag snaps within five pixels of a marked frequency and rounds to
three significant digits. Only the stateful control receives raw drag
events. Its input hash excludes those events. These counts explain how
answers can exceed draws. They do not establish why the baseline drew
more often. Compare identical pointer samples before changing scheduling.

[Geometry evidence](kernel-geometry.md#binary-columns-in-iron_engine) and
[plot checks](plot.md#fixed-panels-and-annotated-plots) separate worker
and GPU costs from the redraw count. Measure solar area encoding and
repeat the cutoff drag with fixed input samples. No demo required a
general solid boolean.
