# Round 2: blind design critique (Opus)

Scope: `pairs.md` and the 22 `pair-NN-left/right.png` screenshots only. Grey rectangles are masked and ignored. Nothing is said about the masked areas' contents.

**A note on the two canvases.** The screenshots come in two sizes. One setup's apps are 1580×774 px, light theme, Inter type, white outlined buttons, with masks at the top-right corner and bottom centre. The other setup's apps are 1600×1000 px, mostly dark (light for the optics pairs), with monospace numerals and card panels. They are consistent within each setup, so the patterns section calls them **Setup S** (small canvas, 1580×774) and **Setup L** (large canvas, 1600×1000). Per pair:

| Pair | Left | Right |
|---|---|---|
| 01, 02, 05, 07, 08, 10 | S | L |
| 03, 04, 06, 09, 11 | L | S |

The large canvas has about 31% more pixels, and the small canvas loses two masked blocks, one of them over the bottom centre where plot x-axes often sit. I've tried not to count raw density or "more stuff fits" in L's favour for that reason alone.

---

## Pair 01: BGA fanout, 5-row + 7-row, after request 5

### 1. What each side built

**Left (S).** A light-theme study with a narrow left sidebar for the pitch and via-diameter sliders, the min-clearance readouts (Δ 7-row − 5-row = 0.1875, 5-row min −0.1125, 7-row min 0.075), a layer legend, a "Reset Overrides" button and an "Optimizer objective" plot. The main area places the 5-row figure and the 7-row figure side by side, each with its own per-row table (Row / Via Y / Min clr). Under the 5-row figure is a large amber "callout note" listing 62 flagged signal vias with before → after clearance. Every non-ground ball is escaped: rows 1–3 go to L2 (5-row) or L2/L3 (7-row), and the last row routes on the surface. The state is **pitch 1.10 mm**, where almost every via is in violation and the 5-row minimum is negative (copper overlap).

**Right (L).** A dark three-column dashboard. On the left are per-row clearance cards with mini bar gauges. In the centre are the 5-row and 7-row figures with ball IDs (A1…G8), orange signal balls, teal GND balls and zig-zag escape traces. Under them sit a "Global minimum" block, the request-5 callout and a large "Optimized min clearance vs pitch" plot comparing both arrays. The right column holds the parameters (pitch, via pad, trace width sliders, derived-value tiles), Reset Overrides (1) with an "Apply overrides" toggle and Undo/Redo, a "clr vs ΔY" detent plot for one via, a signal escape-via table, and a legend/model text. Only about one ball in four is a signal (8 in the 5-row, 14 in the 7-row). The state is **pitch 1.30 mm**, where everything passes (0.281 / 0.154 mm).

**Same thing?** No. They differ in two places:
- **Which balls are signals.** Left escapes every non-ground ball through layers, which is a real full-array fanout. Right uses a sparse 1-in-4 signal pattern, so the clearance problem is much easier. An engineer doing a BGA fanout study would expect the left reading, with all signals escaped and layer assignment shown.
- **Request 5's outcome.** Left found 62 vias under 0.15 mm, shifted them all by +0.05 mm, and reports "0 better, 62 unchanged, 0 worse": every row reads 0.075 → 0.075. Right found none at its pitch and says "nothing was shifted. Closest: 7-row E3 at 0.184 mm". Both are honest. Left's result is a wall of identical numbers. Right's sentence is clearer, but its state never exercises the halo/override path.

### 2. Information inventory

| Left (S) | Right (L) |
|---|---|
| Pitch 1.10 mm, via Ø 0.300 mm sliders with values | Ball pitch 1.30, via pad 0.300, trace/neck 0.100 sliders with values |
| — | Derived tiles: pad Ø 0.500, drill Ø 0.150, annular ring 0.075, pad gap 0.800 |
| Title line with pad/drill/trace and an instruction sentence | Title line with pad/drill/rule ≥ 0.10 |
| Δ min clearance (7 − 5) 0.1875, "equal 0" | Δ = 7-row − 5-row −0.127 mm (−45.2 %), plus Δ vs 5-row baseline without edits |
| 5-row min −0.1125, 7-row min 0.075, "limit 0.1" | 5-row 0.281 mm (GND ball D4 ↔ trace C4), 7-row 0.154 mm (trace B3 ↔ trace E3) |
| Δ at optimum 0; count of vias < 0.10 (17 / 46) | "0 vs 0 gaps below 0.10 mm", lane split s = 0.142 mm |
| Per-figure min-pair label ("min −0.113 mm: P1_1 ↔ G1") | Min marker on figure ("MIN 0.281", "MIN 0.154") |
| Per-row table ×2: row, via Y (with range, * = manual), min clr, All rows, footnotes | Per-row cards: row, two signal IDs, ΔY, auto/removed, min clr, gauge with 0.10 tick |
| — | Per-via table: ball, ΔY now, ΔY opt, net min clr, mode (auto/removed) |
| Per-via clearance label on every via in the figure | Single inspect label on the hovered via (C4 ΔY 0.380, clr 0.281) |
| Optimizer objective plot (own pad / other top / L2, optimum 0.62, 0.10 line) | Clearance vs ΔY plot for via C4 with detent and red < 0.10 zone |
| — | Optimized min clearance vs pitch, 5-row vs 7-row, Δ bracket at current pitch, min pitch for 0.10 (0.897 / 1.118) |
| Layer legend (top copper, L2, L3, GND, signal by row, removed pad, < 0.10) | Legend (signal, GND, < 0.10, global min gap) + model description text |
| Callout: 62 IDs with before → after | Callout: rule, method, "nothing was shifted", closest via; Run again / Hide buttons |
| Scale bar, pitch dimension, escape-edge label | Scale bar, pitch dimension, escape edge, row letters A–G |
| Removed vias as dashed rings | Removed vias as ⊗ markers; "removed" rows in tables |
| — | Override count, Undo/Redo, keyboard hints in the footer |

**Only on the left:** a clearance number on every via, layer-coded traces (L2 purple, L3 cyan), and an explicit per-via before/after list. The layer coding matters: it shows the escape strategy. The per-via numbers would matter if they could be read, but they collide (see layout).

**Only on the right:** the clearance-vs-pitch curves for both arrays, the minimum passing pitch for each, which copper pair sets each minimum, the per-via ΔY opt vs ΔY now, and the override state. The pitch sweep and "min pitch for 0.10 mm" are the most decision-relevant numbers in either screenshot: they answer "what pitch do I need".

### 3. Layout

**Left.** The sidebar plus two figure+table pairs read cleanly left to right, and each table sits beside its own figure, as requested. Problems:
- Per-via labels "0.075" overlap the neighbouring via and trace on every row ("0.0750.075"). In the 7-row figure they run off the panel's right edge (row 1's last label is clipped at "0.07").
- The callout box takes the whole lower-centre band and runs past the bottom of the viewport (into the mask). Its 4-column grid of 62 identical entries is the largest element on the page and carries almost no information.
- A dashed amber leader line runs from the callout up the 7-row figure's left edge. It reads like a stray border.
- The sidebar's readout block mixes three label styles ("Δ min clearance", "5-row min (mm)", "Δ at optimum") with a free-floating "equal 0" that has no label.
- About 300 px of white space sits to the right of the 7-row table.

**Right.** A real grid: three columns, card panels and consistent gutters. Problems:
- The two figures are top-aligned but different heights, so a dark void sits under the 5-row figure, between it and the "Global minimum" card.
- The right column overflows. The "Legend & model" text is cut off at the bottom edge.
- The footer hint wraps to two lines and competes with the bottom cards.
- The per-row cards duplicate the right column's per-via table.

### 4. Colour and type

**Left.** Copper is orange-brown, L2 purple, L3 cyan, GND green, signal vias coloured by row. The table's row dots match the row colours, which is a nice link. Red marks clearance < 0.10. At pitch 1.10 nearly every trace is red, so the alarm colour floods the figure and stops distinguishing anything. Amber dashed halos ring 62 vias, so the "highlight" covers most of the figure. The headline Δ 0.1875 is large and **green**, though both arrays are in violation. Green signals "good" for a difference between two failures. Number formatting is inconsistent: −0.1125 in the sidebar against −0.113 in the table and figure label.

**Right.** Signal = orange, GND = teal, red = < 0.10 zone (shaded band on both plots), yellow = global-minimum marker, green = passing numbers, amber = the Δ and the callout. Each colour has one meaning across views. Monospace numerals keep table columns aligned. Section headers are small uppercase. Body text in the model notes is small (about 11 px) and low-contrast grey on near-black. The 5-row and 7-row lines on the pitch plot are blue and lavender, which are close in hue; adding a dash to one would help.

### 5. 3D

None.

### 6. Three biggest problems

**Left**
1. **Label collisions in both figures.** Every via carries a "0.075" label overlapping its neighbour. *Change:* label only the worst via per row (or on hover), and move the per-via values into the table that already exists.
2. **The request-5 callout is a 62-row dump of identical values** and runs off the page. *Change:* summarise as "62 vias < 0.15 mm, all limited by pad–via at 0.075 mm; +0.05 mm shift changes nothing", and put the IDs in a collapsible list.
3. **The page sits at a pitch where everything fails,** with alarm red and amber halos everywhere and a green headline Δ. *Change:* colour the Δ neutrally (or by sign of the worse array), and add a clearance-vs-pitch view so the failing state has context.

**Right**
1. **The sparse 1-in-4 signal pattern** makes the study easier than a real fanout and is never stated as an assumption up front. *Change:* expose the signal ratio as a parameter, or escape every signal ball as the left does.
2. **The right column overflows** (legend text clipped), and the five panels in that column compete with the figures. *Change:* fold the legend into the figure headers, and make the per-via table collapsible or merge it with the per-row cards.
3. **A dead band under the 5-row figure,** with the 5-row and 7-row lines in near hues on the pitch plot. *Change:* bottom-align or scale the two figures to equal height, and make the 7-row line dashed.

---

## Pair 02: BGA fanout, 5-row, after request 3

### 1. What each side built

**Left (S).** The same design language as the left of pair 01, with a single figure. A left sidebar holds the sliders, global min −0.1125 mm (red), at-optimum 0.075, annular ring 0.075, pairs < 0.10 = 17, the legend, Reset Overrides, and a "Why the optimizer picks Y" plot. Next to the figure is a table: Row / Role (GND via, SIG → L2 via, SIG surface) / Via Y / Min clr / All rows. Pitch is 1.10, and every signal row is in violation. Two removed vias are drawn as dashed rings.

**Right (L).** The same dark design as the right of pair 01. The figure is in the centre-left, five per-row cards sit beside it, and the right column holds the global minimum (0.281 mm, "No gaps below 0.10 mm"), parameters, Reset Overrides (1), a clearance-vs-ΔY plot, a clearance-vs-pitch plot and a signal-via table. Pitch is 1.30. Removed vias are shown as ⊗.

**Same thing?** They differ in the same way as pair 01: left escapes every ball through L2, right uses a sparse signal set and sits at the nominal pitch. Both did the table "beside the diagram" and the removal. For "clean per-row clearance readout table", the left table is closer to literal: one row per row, with role and Y. Right's cards are richer but list two vias per row, which isn't what was asked.

### 2. Information inventory

| Left (S) | Right (L) |
|---|---|
| Pitch, via Ø sliders | Pitch, via pad, trace width sliders + 4 derived tiles |
| Global min −0.1125 (red), limit 0.1 | Global min 0.281 mm, GND ball D4 ↔ trace C4, "No gaps below 0.10 mm" |
| At optimum 0.075, annular ring 0.075, pairs < 0.10 = 17 | — (annular ring in tiles) |
| Min pair annotation "−0.113 mm: P1_1 ↔ G1 (pad–gvia)" | MIN 0.281 marker on figure; per-card "trace A6 ↔ GND ball B6" |
| Per-row table with role, Y range, manual star, All rows | Per-row cards with signal IDs, ΔY, auto/removed, gauge, limiting pair |
| Per-via labels in figure | Inspect label on one via |
| Optimizer explanation plot | Clearance vs ΔY plot (C4) with detent |
| — | Clearance vs pitch with min pitch for 0.10 (0.897) |
| — | Per-via table (ΔY now / opt, mode) |
| Legend | Footer instructions; legend not visible in viewport |
| Pitch dimension, scale bar, escape edge | Pitch dimension, scale bar, row letters, ball IDs, escape-edge y = 6.80 mm |

**Only on the left:** the role column (GND / SIG → L2 / surface) and the layer legend, which matter for understanding the escape. **Only on the right:** the limiting copper pair per row, the pitch sweep, and ball IDs. Of the three, the limiting pair per row matters most: it tells the engineer what to change.

### 3. Layout

**Left.** Compact top-left cluster (sidebar, figure, table). Below it is a dead zone from about y = 460 to the bottom and from x = 900 to the right edge: roughly 40% of the canvas is empty. The per-via labels collide as in pair 01, the right-most label "0.075" overhangs the figure border, and the "−0.113" label overlaps a trace. The table is well aligned. The global-min annotation sits above the figure, outside its frame, as a floating red line.

**Right.** About 175 px of empty dark band sits above the board and about 130 px below it. The figure is vertically centred in a tall cell, so the board floats. The per-row cards align with the board's rows only loosely. The right column again overflows: the signal-via table is cut at row C8. The footer hint is legible but long.

### 4. Colour and type

**Left.** The same palette as pair 01. The red headline −0.1125 is correct use of alarm red, since it is a violation. In the figure, red traces plus red labels plus red via rings make the lower three rows uniformly red. Values in the table are red or green by threshold (good). Precision is inconsistent (−0.1125 vs −0.113).

**Right.** Teal GND and orange signal on a dark green board read well. Green for passing numbers, red for limit lines. The ⊗ removed markers are low-contrast grey on dark green and easy to miss. Ball IDs inside the balls are about 7 px.

### 5. 3D

None.

### 6. Three biggest problems

**Left**
1. **Overlapping per-via labels.** *Change:* show values on hover, or only the row-minimum label.
2. **Large dead area bottom-right.** *Change:* let the figure scale to fill the main area, or put the optimizer plot under the table.
3. **Alarm red saturates the figure** at this pitch. *Change:* draw red only on the specific offending segment (the gap) instead of whole traces and via rings.

**Right**
1. **The board floats in a tall empty cell.** *Change:* top-align the figure with the cards and use the freed height for the pitch plot.
2. **The sparse signal pattern** (see pair 01). *Change:* state it or parameterise it.
3. **Removed-via markers are hard to see,** and the right column overflows. *Change:* draw removed vias with a visible dashed outline, and trim the right column.

---

## Pair 03: PCB-to-connector breakout, after request 3

### 1. What each side built

**Left (L).** A dark four-panel dashboard. Across the top are three parameter sliders with numeric boxes and range labels, plus Undo/Redo/Reset. Top-left is a top-down 2D layout with a drag-mode switch (One via / Stagger pattern / All vias), a yellow monospace INSPECT callout on via V1, mounting holes MH1/MH2 drawn as gold discs with 8-via thermal rings, and dimension and annotation labels. Top-right is a 3D view with x-ray, ghost-housing and section toggles, in-scene labels (J1 pin 1, MH1, MH2 8× thermal Ø0.30, L2 GND @ t/2 = 0.90, min 0.164, t 1.80) and a thickness dimension. Bottom-left is a clearance-vs-pitch plot broken out by clearance type (pad–pad, via–pad, via–via, trace, mount) with the overall min, the rule band, the current-pitch marker and the passing-pitch line. Bottom-right is a "Derived geometry & DRC" table with formulas and pass/warn checks.

**Right (S).** A light page. Sliders run across the top, with "Reset via offsets". Left is a large "Top view" card with an INSPECT callout and a definition list below (PTH pad, via pad, mounting, stack-up, min clearance). Centre is a 3D view with a grey gradient and a dashed grid floor. Right is a stack of readouts (min clearance 0.169, smallest pitch meeting rule "1", PTH pad Ø 0.861, via drill 0.225) and a legend. Bottom-right is a single-line clearance-vs-pitch plot.

**Same thing?** Yes, structurally. Both have three linked views, an inspect label on the tightest via, t = 1.80, a mid-plane GND layer and thermal rings. Left goes further with the decomposed curves and the DRC. The readings differ in one place: left's inspect label points at V1 and separately reports the overall min (pad 1 ↔ pad 2, 0.164). Right's inspect points at via 1 (0.652 mm) while the min clearance is pad5 ↔ pad6 (0.169). Both treat "tightest via" as via-specific, which matches the request.

### 2. Information inventory

| Left (L) | Right (S) |
|---|---|
| Pitch 1.03, thickness 1.80, pin count 8 (numeric boxes + ranges) | pitch 1.03 mm, boardThickness 1.8 mm, pinCount 8 pins |
| Drag scope switch; snap hint | "Drag the blue via handles; grey dashed = default position" |
| Inspect: V1 0.635 mm to pad 2, Δ(+0.00, −0.90) | Inspect: via 1 0.652 mm to pin 2 pad, pad Ø0.425 / drill 0.225 |
| Board size 17.5 × 8.0, grid 1 mm | Housing outline 9.04 × 2.63 mm; pin numbers 1–8 |
| MH labels: Ø1.12, 8×Ø0.30 @ R1.21 | MH labels: "MH1 · 8× thermal" |
| Min 0.164 mm tag in 2D and 3D | Purple dashed ring at pad5/pad6 pair |
| 3D labels: J1 pin 1, MH1, MH2 thermal, L2 GND @ t/2 = 0.90, min, t 1.80 | 3D: unlabelled |
| 3D toggles: x-ray, ghost housing, section | — |
| Plot: overall min + 5 component curves, t = 0.8/2.4 envelope, rule ≥ 0.15 shaded, p ≥ 1.005 passes, current-point tag | Plot: one min line, rule 0.15 dashed, current-pitch line with "now" |
| Derived table: pin, PTH drill, PTH pad, via drill, via pad, housing L×W×H, mount hole, thermal ring, board, each with formula | Definition list: PTH pad, via pad, mounting, stack-up, min clearance (with formula fragments) |
| DRC: 9 checks with values (one ⚠ L2 GND web −0.136) | — |
| Legend under 2D | Legend on right |
| Undo/Redo | — |

**Only on the left:** the decomposition of the clearance by type, the DRC list, the formulas, 3D labels and toggles, and the passing pitch as a plotted line. The DRC warning (the L2 GND web between pins is negative) is a real engineering finding that the right never surfaces.

**Only on the right:** the via pad/drill in the inspect label, and the antipad note in the stack-up line. These are minor.

The right shows "Smallest pitch meeting rule (mm): 1", formatted as an integer next to 3-decimal values. The left shows the same quantity as 1.005. An engineer cares about the difference.

### 3. Layout

**Left.** A clean 2×2 grid with consistent card headers. Problems:
- The 2D board is drawn at modest size inside a large card, leaving dark margins.
- The bottom-right panel's footnote runs to the bottom edge.
- In the DRC table, the formula column is tiny monospace and hard to read.

**Right.** Problems:
- The top-view card has about 60 px of empty space between the board and the info list.
- The 3D view and the readout column float with no card around the readouts.
- The plot card sits under the 3D view but is wider than it and starts further right, so the left edges don't align.
- The readout column has big gaps between items.
- There is no x-axis tick at 0.8–1.0 (masked area aside), and the y-axis has a single tick, "0.5".

### 4. Colour and type

**Left.** Gold copper on a dark-green board, yellow for inspect, green for min/pass, red for violation, blue for the current-pitch marker. In the plot legend, **pad–pad and trace are both orange**, so the two curves can't be told apart. The 3D housing is dark grey on a near-black background and loses its silhouette. Monospace for all numbers keeps the DRC table aligned. Small text (about 10 px) in the DRC formulas is at the edge of legibility.

**Right.** The palette is semantic and consistent: orange copper, blue breakout vias, purple min clearance, red rule. Readouts reuse the same colours (min clearance purple, PTH pad orange, via drill blue), which ties the numbers to the drawing. The readout numbers are large and the labels small grey, so the hierarchy is clear. Number formatting is uneven ("1", "1.8 mm", "0.861").

### 5. 3D

**Left.** The model fills about 60% of the panel and is framed at a three-quarter view. The translucent board shows the mid-plane copper layer and thermal vias. Labels are attached with leaders. The dark housing on the dark background is the weak point, and pins are drawn as square posts. Lighting is flat but adequate.

**Right.** The model fills under a third of the panel. The rest is a bright dashed white grid on a grey-to-white gradient floor, which is the highest-contrast thing in the view and competes with the board. The board is translucent green with an orange inner plane, and the housing is a translucent grey box. Thermal vias are visible as small orange cylinders. There are no labels, no thickness dimension, and no link back to the 2D (such as pin numbers).

### 6. Three biggest problems

**Left**
1. **Duplicate orange in the plot legend** (pad–pad vs trace). *Change:* give trace its own hue or a dash pattern.
2. **The 3D housing disappears on the dark background.** *Change:* lighten the housing or add a rim light or edge lines.
3. **DRC formulas are tiny and dense.** *Change:* move formulas to a hover tooltip and keep name / value / status.

**Right**
1. **The 3D view is dominated by the grid floor** and the model is small and unlabelled. *Change:* zoom to fit, drop the grid to a faint solid floor, and label MH1/MH2, the GND plane and t.
2. **The single-curve plot with one y tick** gives little to read. *Change:* add y ticks at 0.1 steps and mark the passing pitch with a number.
3. **Readouts float without structure, and number formatting is uneven** ("1" next to "0.861"). *Change:* put readouts in a card with fixed decimals, and show the smallest passing pitch as 1.005.

---

## Pair 04: PCB-to-connector breakout, after request 1

### 1. What each side built

**Left (L).** The pair-03 layout before the later requests: 2D layout with stagger-pattern drag, 3D with ghost-housing and section toggles, the decomposed plot (only overall min, trace and pad–pad curves visible in range), and the derived geometry & DRC table. Pitch 1.27, t 1.60, 8 pins.

**Right (S).** The pair-03 right layout before the later requests: top view with alternating up/down vias, an unlabelled 3D view, a readout column and a single-line plot.

**Same thing?** Yes. Both read the request identically: a single-row header with alternating breakout vias, a slab, PTHs, a housing and a clearance-vs-pitch plot with a current marker.

### 2. Information inventory

| Left (L) | Right (S) |
|---|---|
| Sliders with numeric boxes and ranges | Sliders with values |
| Board 13.2 × 8.0, grid 1 mm, p = 1.27 dimension | Pitch 1.27 dimension, housing 10.96 × 2.87, pin numbers |
| Min 0.295 mm tag (pad 2 ↔ pad 3) | Purple ring and min clearance 0.325 (pad4 ↔ pad5) |
| 3D labels: J1 pin 1, min 0.295, t 1.60 | 3D unlabelled |
| Plot: overall, pad–pad, (via–pad, via–via, trace in legend), t-envelope, rule band, passing pitch 1.005, current tag | Plot: one line, rule, "now" |
| Derived table: 7 quantities with formulas; DRC: 6 checks | Definition list: PTH pad, via pad, trace, min clearance; readouts: smallest pitch "1", PTH pad 0.944, via drill 0.2 |
| Undo/Redo/Reset, drag scope switch | Reset via offsets |

The min-clearance values differ: 0.295 left vs 0.325 right. These are different via layouts (left staggers vias at the pad's top/bottom near neighbours, right offsets them further), so both can be correct. The rest of the differences are as in pair 03. Right's "Via drill 0.2" and "1" again drop trailing decimals.

### 3. Layout

**Left.** As pair 03. The 2D board fills only about 50% of its panel, and the 3D panel has a large empty area top-left. The DRC footnote is cut at the bottom edge.

**Right.** As pair 03. The top-view card has a large empty band (y ≈ 450–520) under the board. The plot card is indented relative to the 3D card.

### 4. Colour and type

The same as pair 03 for each side. Left's legend shows pad–pad and trace in the same orange. Right's colour-keyed readouts work well.

### 5. 3D

**Left.** A large, well-framed board with a green top, a tan FR-4 edge, a dark housing and gold square pins. The thickness dimension is drawn in-scene. PTH barrels aren't visible through the opaque board (no x-ray here), so "plated through-hole cylinders" can't be checked from this frame.

**Right.** As pair 03: a small model in a dominant grid. Its translucency does show PTH barrels and blue vias going through the board, which the left's opaque board hides. That is a real legibility advantage for "plated through-holes".

### 6. Three biggest problems

**Left**
1. **The opaque board hides the PTH cylinders** that the request named. *Change:* default the board to semi-transparent, or add a section view enabled by default.
2. **Plot legend colour collision** (pad–pad / trace). *Change:* distinct hues.
3. **The board is small in its 2D panel.** *Change:* fit to the panel.

**Right**
1. **The grid floor dominates the 3D view.** *Change:* fit the model, fade the grid, add labels.
2. **The plot's sparse ticks and single series.** *Change:* add ticks, and show the passing pitch as a labelled marker.
3. **Number formatting** ("1", "0.2"). *Change:* fixed decimals per unit.

---

## Pair 05: Ising model, after request 1

### 1. What each side built

**Left (S).** A light page. The lattice is about 640 px square on the left. Top-right has temperature and field sliders, with the T slider marked "Onsager Tc = 2/ln(1+√2) ≈ 2.269" in red. Below the sliders are four buttons (pause · 52.6 s, Step 1 sweep, Randomize (hot start), All up (cold start)) and two stacked plots (m and e vs sweep) with dashed Onsager references. The status line under the lattice reads "sweep 1573 · T/Tc = 1.000 (disordered phase) · m = 0.302". It is running at T = 2.27.

**Right (L).** A dark page. The lattice is about 770 px square on the left. A right column holds the slider card with tick scales (Tc marked on the T scale), buttons including T → Tc and h → 0 shortcuts and keyboard hints, five stat tiles (sweep 75, m, e, ⟨|m|⟩ window, acceptance 14.4%), and m and e plots over −400…now with Onsager exact ±m₀(T) and e(T) references. T = 2.000, sweep 75.

**Same thing?** Yes. Both have the same structure and the same spin colours (orange/yellow and navy). The right adds exact-solution reference values at the current T and acceptance rate. Left labels T = Tc exactly as "disordered phase", which is a debatable label at criticality. Right labels T/Tc = 0.881 as "ordered phase" while m ≈ 0. That is correct for equilibrium but could confuse during coarsening.

### 2. Information inventory

| Left (S) | Right (L) |
|---|---|
| T slider value 2.27, h 0.00 | T 2.000, h 0.000 (3 decimals), tick scales 1.0–4.0, −1.0…+1.0 |
| Tc marker with formula on slider | Tc marker with formula on slider scale |
| Elapsed time in play button | — |
| Status: sweep, T/Tc, phase, m | Tiles: sweep, m, e, ⟨|m|⟩ window, acceptance; T/Tc + phase next to buttons |
| — | Keyboard hints, undo/redo |
| m plot: ticks −1/0/1, sweep axis numbered, "Onsager m₀ = 0 (T > Tc)" | m plot: ticks every 0.5, history axis −400…now, Onsager ±m₀(T) = 0.9113 |
| e plot: "Onsager u(T) (h=0)" reference, ticks 0/−1 (lower part masked) | e plot: ticks every 0.25, Onsager e(T) = −1.7456 |
| Spin legend under lattice | Spin legend + "128×128 = 16 384 spins · periodic · J = 1, k_B = 1" |
| — | Numeric e readout |

**Only on the right:** the numeric e, acceptance, ⟨|m|⟩, and numeric exact references. The exact references with their values let an engineer judge equilibration at a glance, so they matter. **Only on the left:** elapsed time (minor), and a sweep-numbered x axis. Absolute sweep numbers are arguably clearer than "−400…now".

### 3. Layout

**Left.** Lattice left, controls and plots right, aligned to a common top. The plots are wide but only about 250 px tall, and the m trace occupies a thin band. Space right of the buttons is unused. The two sliders sit side by side with values at the far right of each track, so labels and values are far apart.

**Right.** A two-column grid. Below the lattice is about 190 px of empty dark space. The plots fill the column height. At sweep 75 the history plots are 80% empty because the axis is fixed at 400 sweeps. That's a reasonable choice, but it makes early frames look broken.

### 4. Colour and type

**Left.** Yellow/navy spins. Blue m line, orange-red e line. The T slider's **filled track is red**, the same red as the Tc marker, so the whole active slider reads as an alarm. Type hierarchy is plain, with axis tick labels at about 10 px grey.

**Right.** Orange/navy spins. Amber m, cyan e, pink dashed exact lines. The Tc marker is pink-red on the slider. The tiles use large monospace values. Contrast is fine. The exact references being red-pink could suggest a limit, but they are dashed and labelled.

### 5. 3D

None.

### 6. Three biggest problems

**Left**
1. **The red-filled T slider** reads as an alarm. *Change:* use a neutral fill and keep red only for the Tc tick.
2. **Short plots with sparse ticks (−1/0/1).** *Change:* give the plots more height and ticks at 0.5, and autoscale m around the data with the Onsager line kept.
3. **No numeric e readout and no exact value at the current T.** *Change:* add an e readout and the Onsager value to the status line.

**Right**
1. **Fixed 400-sweep history leaves the plots mostly empty** early on. *Change:* let the axis grow until it reaches 400.
2. **Dead space under the lattice.** *Change:* move the stat tiles or the legend under the lattice, or size the lattice to the full column height.
3. **Red-pink for exact references** next to a red Tc marker. *Change:* use a neutral dashed grey for theory lines.

---

## Pair 06: Ising model, after request 3

### 1. What each side built

**Left (L).** The pair-05 right layout plus a Quench (T = 1.5) button, paint controls under the lattice (drag = ↑, Shift+drag = ↓, radius slider), and a sweep row (Sweep T 1.5 → 3.5 button, equilibrate 200, measure 800, speed 10 sweeps/frame, progress bar "idle"). A "T-sweep results" card under the lattice has c and χ plots, Tc markers, an exact N → ∞ curve for c, and a legend (run ±1σ, previous, live). Sweep 75, running, T = 2.0.

**Right (S).** The pair-05 left layout plus Quench, Sweep / Stop sweep buttons and a status line ("T scan: 1.5 → 3.5 in 21 steps · 500 equilibration + 1500 measurement sweeps each"). There are now four plots in a 2×2 grid: m, e, C and χ. Sweep 1, paused, T = 2.87, all plots empty. A paint hint sits under the lattice.

**Same thing?** Yes. The right uses a uniform 2×2 grid. The left puts the sweep results under the lattice. Both screenshots show the sweep plots empty, so neither demonstrates "the peak shows up while I watch". The left at least shows the exact c(T) curve the data will be compared to.

### 2. Information inventory

| Left (L) | Right (S) |
|---|---|
| T 2.000, h 0.000, Tc marker | T 2.87, h 0.00, Tc marker |
| Buttons: Pause, Step, Randomize, All up, Quench (T=1.5), T→Tc, h→0 | play · 0.0 s, Step 1 sweep, Randomize, All up, Quench to T = 1.5, Sweep, Stop sweep |
| Sweep settings editable (equilibrate, measure, speed), progress bar | Sweep settings as fixed text |
| Tiles: sweep 75, m, e, ⟨|m|⟩, acceptance | Status: sweep 1, T, T/Tc 1.265, phase, m |
| Paint: instructions + radius slider | Paint: instructions |
| m, e plots with exact references | m, e plots, no x ticks, Onsager references |
| c plot with Tc line and exact curve; χ plot with Tc line | C plot and χ plot with Tc line, y 0–1 placeholder |
| Legend: run ±1σ, previous, live | Axis titles with units (C (k_B), χ (1/J), T (J/k_B)) |
| Undo/redo scope text | — |

**Only on the left:** the exact c(T) curve, editable sweep settings, error bars, the paint radius and undo. The exact curve gives the sweep result a reference. **Only on the right:** units on the C and χ axes, which the left omits. Units matter.

### 3. Layout

**Left.** The sweep card under the lattice fills what was dead space in pair 05, which is a good use of space. But the c and χ plots are small (about 250 × 190 px), and the χ plot has no legend or curve. The right column is dense but ordered.

**Right.** The 2×2 grid is regular. With nothing running, four empty frames dominate. The top two plots have **no x-axis tick labels**, only "sweep". The lattice's blue focus border suggests the lattice has keyboard focus. That's harmless, but it is a stray artefact in a screenshot.

### 4. Colour and type

**Left.** As pair 05. Purple for c and green for χ titles. The dashed red Tc lines inside the c/χ plots repeat the slider marker, which is consistent.

**Right.** As pair 05. The red T slider fill now extends to 2.87, so more of the slider reads as an alarm. All plot reference lines are grey dashed, which is good restraint.

### 5. 3D

None.

### 6. Three biggest problems

**Left**
1. **The sweep plots are small and empty,** with χ having no reference. *Change:* make the sweep card wider, or move it into the right column when a sweep runs; add a reference or at least the Tc label for χ.
2. **The fixed history axis is mostly empty** (as pair 05). *Change:* grow the axis with the data.
3. **No axis units on c and χ.** *Change:* add units.

**Right**
1. **Four empty plots with no ticks** in the paused state. *Change:* show ticks always, and show a "press Sweep" placeholder in C/χ.
2. **The red slider fill** (as pair 05). *Change:* neutral fill.
3. **Sweep settings are not adjustable,** and there's no progress indication. *Change:* show progress (step k/21, current T) next to Sweep.

---

## Pair 07: RC cascade, after request 1

### 1. What each side built

**Left (S).** A light page. Top-left has R and C sliders, the "Cascade −3 dB frequency (kHz)" readout **0.3092** in large red, "single stage 1/(2πRC) 1.592", and an explanatory paragraph. Top-right has a schematic of three stages in pastel boxes (green, orange, purple) with per-stage fc, R and C labels and "Vout f−3dB 309.216 Hz". Below is a Bode plot from 10 Hz to 1 MHz, 0 to −100 dB, with the three stage curves (coincident, dashed purple visible) and the cascade (red), a −3 dB reference line and the cascade's −3 dB marker.

**Right (L).** A dark page. The left column has R and C sliders with numeric boxes and log-scale ticks; a "Cascade −3 dB frequency" card (**308.5 Hz** large amber, single-stage fc, ratio 0.1938, unloaded 3× product 811.4 Hz, loading shift −62.0%, |H| at 1 MHz); and an "ABCD at cascade f−3dB" table per stage and cascade. On the right are a schematic with a source symbol and dashed stage boxes, a legend strip, and a large Bode plot (0 to −120 dB) with the stage fc and cascade f−3dB markers.

**Same thing?** Yes. Both have the same structure and plot. The right adds a numeric ABCD table and loading metrics, which directly evidences the request's "computed from stages' ABCD outputs". The readouts disagree slightly: 309.2 Hz (left) vs 308.5 Hz (right) for the same R = 10 kΩ, C = 10 nF. For three equal loaded RC sections, |1 + 6x + 5x² + x³|² = 2 gives ωRC ≈ 0.1943, which is about 309.2 Hz. So the left's value matches the closed form, and the right's 308.5 Hz (ratio 0.1938) looks about 0.2% low, likely from sampling on a frequency grid. The difference is small but visible to anyone who checks.

### 2. Information inventory

| Left (S) | Right (L) |
|---|---|
| R 10.0 kΩ, C 10.0 nF (linear-looking sliders) | R 10, C 10 with numeric inputs, log sliders with decade ticks |
| Cascade f−3dB 0.3092 kHz (red) and 309.216 Hz on schematic | Cascade f−3dB 308.5 Hz (amber), plot marker f−3dB = 308.5 Hz |
| Single-stage 1.592 kHz; per-stage fc in schematic | Single-stage 1.592 kHz; stage fc marker on plot |
| Ratio "≈0.194 × 1/2πRC" in prose | Ratio 0.1938, unloaded product 811.4 Hz, loading −62.0%, |H| at 1 MHz −167.9 dB |
| — | ABCD matrices (A, B, C, D) for each stage and cascade at f−3dB |
| R1/R2/R3, C1/C2/C3 values on schematic (3 decimals) | R = 10 kΩ, C = 10 nF on schematic |
| Legend inside plot (4 entries) | Legend strip above plot, note "unloaded curves coincide" |
| Ticks: 10, 100, 1000, 10000, 100000, 1e+6; 0 to −100 every 20 dB | Ticks: 10 Hz … 1 MHz; 0 to −120 every 10 dB |
| Explanatory paragraph | Formula footnote under ABCD table |

**Only on the right:** the ABCD numbers, the loading metrics and the stage fc marker. The ABCD table is the direct evidence the request asked for. **Only on the left:** the per-stage fc labels inside the schematic. The right shows stage fc only once, on the plot.

### 3. Layout

**Left.** The title "RC low-pass ladder — …" and the schematic's caption "Cascade: 3 RC stages in series…" touch: the caption starts right under the title's baseline at x ≈ 440, so the two look collided. The −3 dB dashed reference line runs straight through the legend's second entry ("stage 2 alone" is struck through). The "cascade −3 dB" label sits on top of the dashed stage curve. The left column has a 120 px gap between the readout and the paragraph, and nothing below the paragraph (about 350 px empty). The cascade curve exits the plot's bottom at about 200 kHz.

**Right.** A clean two-column grid of cards. The schematic, legend strip and plot share a left edge. About 130 px of empty space sits under the left column. The cascade curve also exits the bottom at about 150 kHz, a deliberate clip at −120 dB. Schematic labels are small (about 10 px).

### 4. Colour and type

**Left.** Stage colours green/orange/purple link schematic boxes to legend entries, which is a good idea, but only purple is visible in the plot because the curves coincide. The cascade and the headline readout are **red**, which reads as an alarm for an ordinary number. Readout units are mixed: kHz in the headline, Hz on the schematic, 3 and 4 decimals. X ticks mix plain integers and "1e+6" with no unit.

**Right.** Stage colours cyan/green/pink are used consistently in schematic, legend and ABCD table. The cascade is amber. Grid lines are subtle. Units are on ticks (Hz/kHz/MHz). The headline is in Hz with one decimal. Monospace alignment is good in the ABCD table. Minor: "Magnitude (dB)" axis title in small grey.

### 5. 3D

None.

### 6. Three biggest problems

**Left**
1. **The legend is crossed by the −3 dB line,** and the title collides with the schematic caption. *Change:* move the legend outside the plot area or below the curves, and add vertical spacing under the title.
2. **Red used for the cascade and headline number.** *Change:* use a non-alarm accent for the cascade; reserve red for failures.
3. **Tick and unit formatting** (10000, 1e+6, kHz vs Hz). *Change:* use engineering tick labels (10 Hz, 1 kHz, 1 MHz) and one unit for f−3dB.

**Right**
1. **f−3dB is about 0.2% low** vs the closed form, consistent with a sampled grid. *Change:* root-find the −3 dB crossing (bisect between grid points).
2. **Small schematic labels and empty space under the left column.** *Change:* scale the schematic up and let the plot take the full height.
3. **Coincident stage curves show as one line** with no visual cue. The note helps, but in the plot itself only cyan shows. *Change:* draw the stage curves with offset dashes, or label "stages 1–3 (identical)" on the curve.

---

## Pair 08: Two RC cascades + tolerance study, after request 3

### 1. What each side built

**Left (S).** A light page with two columns, Cascade A (red identity) and Cascade B (blue identity, "stage 2: C₂ overridden"). Each column has R/C sliders, a big f−3dB readout (309.2 red, 375.4 blue), a pastel schematic (B's C2 = 4.7 nF in red, stage 2 fc = 3.39 kHz) and a Bode plot with the other cascade in grey. B's plot carries a light-blue Monte Carlo band. The Δ readout (66.2 Hz, 21.4%) floats in the top-right corner. The bottom has a long explanatory paragraph, a short histogram of the 200 sampled f−3dB values, a Resample button and the min–max spread (78.04, σ 17.31).

**Right (L).** A dark page. A summary strip at the top holds A f−3dB, B f−3dB, difference, relative, ratio and the B tolerance 5–95% range. Two columns follow, each with a parameter card (B with a red "override · Stage 2: C fixed at 4.7 nF" badge), a schematic, readouts (cascade f−3dB, per-stage fc in stage colours, ratio, |H| at 1 MHz), a legend and a Bode plot with an MC min–max band for B. The bottom row has an ABCD table with A/B tabs and a tolerance-study card (nominal, mean, std dev, min…max, 5…95%, Resample, seed) with a histogram showing mean ± σ shading and nominal/mean lines.

**Same thing?** Yes. Both read the request identically. The difference is emphasis: right puts the comparison first in a summary strip, while left makes the Δ a corner afterthought.

### 2. Information inventory

| Left (S) | Right (L) |
|---|---|
| A: R, C sliders, f−3dB 309.2, single-stage 1592 | A: R, C inputs + log sliders, f−3dB 308.5, stage fc ×3, ratio 0.1938, |H| at 1 MHz |
| B: same, f−3dB 375.4 | B: same, f−3dB 374.5, stage fc 1.592/3.386/1.592, ratio 0.2353, |H| −161.3 dB |
| Δ f−3dB 66.2 Hz, % of A 21.4 | Difference +66.05 Hz, relative +21.41%, ratio 1.2141 |
| Schematic per cascade with stage fc and override in red | Schematic per cascade, override in red with *, override badge in header |
| Bode A: stages, cascade A, cascade B grey; ticks 0/−50/−100 | Bode A: stages, cascade, other cascade; ticks every 20 dB, f−3dB marker |
| Bode B: + MC min–max band | Bode B: + MC min–max band |
| Histogram: bars, nominal line, x ticks (no y axis visible) | Histogram: bars, y counts, mean and nominal lines, ±σ shading |
| Spread min–max 78.04, σ 17.31 | Nominal, mean 373.2, σ 16.5 (4.42%), min…max 341.6…406.9, 5…95% 347.7…401.3, seed |
| Long method paragraph | One-line method note |
| — | ABCD matrices at f−3dB with A/B tabs |
| — | Undo/redo hint |

**Only on the right:** the percentile range, mean, seed, ABCD table and full-scale ticks. Percentiles are the number a tolerance study is for. **Only on the left:** the explanatory paragraph and a distinct identity colour per cascade. The colour difference matters: the right draws both cascades in amber.

### 3. Layout

**Left.** The two-column structure is clear. Problems:
- The Δ readout sits alone in the top-right corner, outside any column or card, and looks absolutely placed.
- In Cascade B's plot, the legend sits over the plot's lower-left, and the −3 dB vertical dashed line runs through it.
- The histogram card is about 100 px tall. Bars start almost at its title, there is no y axis, and the "nominal" label overlaps the bars.
- The method paragraph runs under the mask at its right end ("light-blue … Re…" is cut).
- The y-axis has only three ticks (0, −50, −100).

**Right.** A grid of cards with an aligned summary strip. The two columns mirror each other exactly. The bottom row splits ABCD (left) and tolerance (right) cleanly. The schematic text is about 8 px and hard to read. The page is dense but ordered.

### 4. Colour and type

**Left.** Cascade A is red: its label, slider fill, readout and plot line. It's an identity colour that reads as an alarm. B is blue. The override C2 is also red, so red means both "cascade A" and "overridden", and the two meanings conflict. The MC band is light blue around blue, which is visible and clear. Readout precision is uneven: 309.2 vs 66.2 vs 78.04.

**Right.** Both cascades' main curves are amber, and the "other cascade" is a thin dashed grey, so the two plots look identical at a glance. The MC band is brown-amber behind an amber line, which is **low contrast** and barely visible. Stage colours are consistent across schematic, readouts and legend. The red override badge and red C2 use red correctly to mean "deviates". Numbers have consistent precision with units.

### 5. 3D

None.

### 6. Three biggest problems

**Left**
1. **The headline comparison (Δ) is orphaned** in the top-right corner. *Change:* put a summary row (A, B, Δ, %) across the top, aligned with the columns.
2. **Red as an identity colour** for Cascade A, also used for the override. *Change:* use neutral identity colours (e.g. slate/blue), with red only for the override.
3. **The histogram is squashed and unlabeled,** and the legend overlaps the plot. *Change:* give the histogram 200 px with a count axis, and move legends outside the plot area.

**Right**
1. **The MC envelope is hard to see** (amber band on amber line). *Change:* use a contrasting translucent fill (e.g. light grey or a lighter tint with an outline).
2. **Both cascades share one colour.** *Change:* give A and B distinct hues and reuse them in the summary strip.
3. **Tiny schematic text.** *Change:* scale up the schematics, or drop the per-component labels in favour of the readouts below.

---

## Pair 09: Optical bench, after request 5

### 1. What each side built

**Left (L).** A light page with card panels. The top half is a wide 2D bench, with a wavelength legend, surface radius labels S1–S4 stacked above the lenses, stop Ø12, lens labels with f and t, detector z = 100.76 (auto), a paraxial F′ marker, and Field sweep / Fit / Zoom to focus / 3D buttons. Beside it is a 3D view (translucent lenses, black stop ring, detector plate, coloured rays) with a "fan only" toggle and Reset view. The bottom row has three panels:
- An editable prescription table (Surf, Radius, Thickness, Glass dropdown, n_d) with EFL 97.101, BFL 91.030, F/# f/8.09 and Track 100.76 beside it, then input-beam sliders, auto-focus, and Optimize / Undo / Redo / Reset.
- A spot diagram (box ±20 µm) with Airy and RMS rings.
- Readout cards (RMS 5.23 µm red, EFL, BFL, F/# with Airy r), a per-wavelength table (n, EFL, F′ z, RMS, GEO, ȳ, vignetting), longitudinal and lateral colour values, a through-focus RMS plot and a chromatic focal shift plot with a spectral bar.

**Right (S).** A light page without panels. The top band has beam and field sliders, Detector → best focus / → paraxial focus / Reset lens buttons, and RMS 24.4 µm (orange) and EFL 100.22 in the top-right corner, with "Airy radius 4.5". Under that are a "play · 3.5 s" clock button, "Play field sweep ±5°" and "field angle now −2.3". The 2D bench has R1–R4 handle labels, lens names and the detector at z 133.52. The bottom-left holds an editable prescription table (Radius, to next, glass with ‹ › steppers, n d, V d) with EFL, BFL and C−F focus beside it, then Optimize R4 + focus with "Not run yet · current RMS 24.4 µm". The bottom-centre has the chromatic focal shift plot (partly masked). The right column holds the spot diagram (box ±100 µm) with per-wavelength RMS and centroid, and a small 3D view at the bottom.

**Same thing?** Yes, in what they compute. They differ in hierarchy. Left gives the 2D bench and 3D equal top billing and makes analysis a dense bottom row. Right makes the 2D bench the main figure and pushes 3D to a small corner thumbnail. Right shows the optimizer's before slot ("Not run yet"); left shows no before/after slot until it runs. The request asked for "RMS before and after", so right's placeholder is closer to the request in this frame.

### 2. Information inventory

| Left (L) | Right (S) |
|---|---|
| λ legend with n(N-BK7), n(N-SF5) per line; field 1.00°, 15-ray fan | — (n in prescription table: n d, V d) |
| Surface radii on bench (S1–S4), stop Ø12, lens f and t | R1–R4 on bench handles, lens names |
| Detector z 100.76 (auto), paraxial F′ marker | Detector z 133.52 · paraxial focus |
| Bench axes: z mm ticks −10…100, y ticks ±20 | z ticks 0…140; no y axis |
| 3D: lenses, stop, detector, rays (37 rays × 3 λ) | 3D: small thumbnail |
| Prescription: OBJ, STO, S1–S4, IMG; radius, thickness, glass dropdown, n_d | Prescription: IN, S1–S4; radius, to next, glass + steppers, n d, V d |
| EFL 97.101, BFL 91.030, F/# 8.09, Track 100.76 | EFL 100.22, BFL 92.88, C−F focus 152 µm |
| Beam Ø, field angle, lens clear Ø sliders; auto-focus | Beam diameter, field angle sliders |
| Poly RMS 5.23 µm, Airy r 5.8 µm | Poly RMS 24.4 µm, Airy 4.5 µm |
| Per-λ table: n, EFL, F′ z, RMS, GEO, ȳ, vignetting | Per-λ RMS (27.1/25.2/20.4 µm), centroid y −4.039, f/6.26, no vignetting |
| Long. colour −0.217 mm, lateral colour 0.06 µm, EFL(F)−EFL(C) | — |
| Through-focus RMS plot (F, d, C, poly) | — |
| Chromatic focal shift plot (real, paraxial, detector, spectral bar, F–C −203.8 µm, spread 275.2) | Chromatic focal shift plot (real, paraxial, detector, C marker) |
| Spot: ±20 µm box, 5 µm grid, Airy + RMS rings, centroid y | Spot: ±100 µm box, 50 µm grid, RMS ring, Airy |
| Optimize, Undo, Redo, Reset | Optimize, "Not run yet · current RMS" |
| — | Field angle now −2.3° (animation state) |

**Only on the left:** through-focus RMS, lateral colour, GEO radius, vignetting per λ, track length, and an OBJ/STO/IMG prescription. Through-focus RMS is useful for an engineer judging focus tolerance. **Only on the right:** the Abbe number V d, C−F focus, the before-optimize placeholder and the live field angle. V d is a standard prescription column, and the live field angle is needed when the sweep is running.

### 3. Layout

**Left.** A 2-over-3 card grid. Problems:
- The 2D bench's y-axis "30" collides with the legend's first line at the top-left corner.
- The surface labels S1–S4 stair-step above the lenses and S1's label crosses its handle's leader.
- "best focus Δ +0.000" overlaps the red detector line in the through-focus plot, and "F–C: −203.8 µm" collides with the red C marker in the chromatic plot.
- The bottom-right panel has about 80 px of empty space at its bottom. The 3D panel has large empty space top-left.
- The bench's bottom hint line and its z tick labels nearly touch.

**Right.** Problems:
- The headline readouts sit in the top-right corner without a container, and "Airy radius (µm) 4.5" crowds the button row right under it.
- The title, instruction line and "beam diameter" label are stacked with almost no spacing.
- The play controls float between header and bench.
- The 3D view is a 400 × 225 thumbnail in the bottom-right corner.
- The chromatic plot sits at mid-height between the table and the right column, with no shared baseline.
- Overall the page reads as a set of loosely placed blocks.

### 4. Colour and type

**Left.** Blue/green/red per wavelength in legend, table swatches, through-focus curves and chromatic markers, which is consistent. Glass colours are pale blue (BK7) and pale lilac (SF5) in both 2D and 3D. The primary RMS readout 5.23 µm is **red**, though it is below the Airy radius shown next to it (5.8 µm): an alarm colour on a diffraction-limited result. The chromatic plot's spectral bar on the x axis is a nice touch. Fonts are hierarchical, with tables at about 12 px.

**Right.** The same wavelength colours in the spot diagram and per-λ readouts. Orange for the RMS readout and handle rings, blue for glass links, grey for axes. The bench rays look almost entirely green: blue and red rays are hidden under green at this scale. That is true of the left too, but the left's 3D and zoom button partly compensate. The typography is plain: large numbers, small grey labels, all in one weight.

### 5. 3D

**Left.** A good-sized viewport (about 600 × 470 px) with a light background and faint floor grid. The lenses are translucent with visible edges, the stop is a black annulus, and the detector is a dark plate. Rays are coloured by wavelength and converge visibly. The model is angled so that both lenses and the focus read. It sits off-centre to the right, leaving the top-left third empty.

**Right.** A 400 × 225 thumbnail dominated by a bright dashed grid floor on a dark gradient. The lens train is a small purple blob at the centre, the detector a dark plate, and the rays barely distinguishable. You can't read lens shapes or ray colours. It works only as a placeholder for "there is a 3D view".

### 6. Three biggest problems

**Left**
1. **Label collisions** in the bench's top-left (y tick / legend), the surface labels, and both analysis plots. *Change:* reserve a legend gutter outside the plot area, and offset labels from data marks.
2. **Red RMS headline for a diffraction-limited spot.** *Change:* colour the RMS against the Airy radius (neutral when below, amber/red when far above).
3. **Optimize before/after is not visible** until run. *Change:* show "before — / after —" next to the button permanently.

**Right**
1. **The 3D view is a tiny thumbnail** in a grid-dominated scene. *Change:* give it a real panel (at least 500 × 350), fit the camera to the lens train, and fade the grid.
2. **The header is crowded and the readouts are unboxed.** Airy text collides with the buttons, and the title runs into the slider labels. *Change:* make a readout card row with padding, and put controls in their own row.
3. **The two play controls** ("play · 3.5 s" clock and "Play field sweep") with a slider that doesn't follow the animated field. *Change:* keep one play/pause, and have the field-angle slider show the animated value.

---

## Pair 10: Optical bench, after request 4

### 1. What each side built

**Left (S).** The pair-09 right layout, but with a read-only prescription table (Surface, R, to next, glass, n F, n d, n C) plus paraxial EFL by wavelength, BFL and axial colour, and "Optimize R4 + focus · Not run yet. Current RMS 24.3 µm". Field sweep controls (play · 3.5 s, Play field sweep, field angle now −2.3) sit inside a blue focus outline. 3D is a bottom-right thumbnail. Spot (±100 µm) and chromatic plot are present.

**Right (L).** The pair-09 left layout, except that the bottom-left panel holds Input beam / Lens 1 / Lens 2 / Stop & detector controls (sliders plus numeric R and z fields) instead of a prescription table. 2D bench and 3D side by side, with spot, readouts, through-focus and chromatic plots.

**Same thing?** Yes, the same divergence as pair 09: left gives 3D a thumbnail, right gives it a half-width panel. For "a 3D view … kept in sync as I drag", the right's reading is closer to useful, because you can see the geometry and rays.

### 2. Information inventory

| Left (S) | Right (L) |
|---|---|
| Beam 16.0 mm, field 1.5° sliders | Beam Ø 12.0, field +1.00°, lens clear Ø 28.0 sliders; ▶ next to field |
| Detector → best / paraxial focus, Reset lens | Fit, Zoom to focus, 3D toggle; auto-focus checkbox, → paraxial focus |
| RMS 24.3 µm (orange), Airy 4.5, EFL 100.22 | RMS 5.23 (red), EFL 97.101, BFL 91.030, f/8.09, Airy 5.8 |
| Field angle now −2.3° | Field +1.00° (paused) |
| Read-only table with n F, n d, n C per surface; EFL per λ; BFL; axial colour 152 µm | Per-lens centre thickness, R1/R2/R3/R4, z fields; per-λ table: n, EFL, focus z, RMS, GEO, centroid y, vignetting; long./lat. colour |
| Spot ±100 µm, per-λ RMS 27.0/25.1/20.3, centroid, f/6.26, no vignetting, best focus z 132.50 | Spot ±20 µm, Airy + RMS rings, centroid y 1.6917 |
| Chromatic focal shift (partly masked) | Through-focus RMS and chromatic focal shift |
| 3D thumbnail | 3D panel, fan-only toggle, ray count caption |
| Optimize + "Not run yet" | Optimize, Undo/Redo/Reset |

The differences that matter are as in pair 09. The left's table of n F / n d / n C per glass is a clear way to show the Sellmeier outputs. The right shows them per wavelength in the λ table instead, which is just as complete.

### 3. Layout

**Left.** As pair 09 right, plus a **blue focus rectangle** around the play controls that looks like a selection outline left on screen. The table block has about 50 px of empty space above it. The chromatic plot card overlaps the bench's x-axis region vertically: its top edge is level with the z ticks.

**Right.** As pair 09 left. The bottom-left control panel is well grouped (Input beam / Lens 1 / Lens 2 / Stop & detector) with consistent row heights. The same collisions as pair 09: the y "30" against the legend, the "best focus Δ" text against the red line, and the "F–C" label against the marker.

### 4. Colour and type

As pair 09 for each side. The left's per-wavelength refractive indices are coloured blue/green/red to match the rays, which is a good link. The right's RMS is red again.

### 5. 3D

**Left.** The thumbnail described in pair 09: grid-dominated and illegible.

**Right.** As pair 09 left: legible lenses, stop and detector with coloured rays. The camera leaves the top-left empty and the ray bundle exits the frame on the left edge.

### 6. Three biggest problems

**Left**
1. **3D is a thumbnail.** *Change:* swap the spot/3D column ratio, or give 3D a half-width row.
2. **Stray focus outline and duplicate play controls.** *Change:* remove the clock button, keep one sweep toggle, and suppress the focus ring on mouse focus.
3. **Unboxed header readouts crowd the buttons.** *Change:* put the readouts in a card row.

**Right**
1. **Label collisions** in the bench and plots (as pair 09). *Change:* add a legend gutter and offset labels.
2. **Red RMS for a good result.** *Change:* colour relative to Airy.
3. **The 3D camera wastes the top-left of the view.** *Change:* fit to the bounding box of the lenses, detector and ray bundle.

---

## Pair 11: Optical bench, after request 2

### 1. What each side built

**Left (L).** Full-width 2D bench (no 3D yet), then the bottom row: controls panel, spot diagram, and readouts with the per-λ table, through-focus and chromatic plots.

**Right (S).** 2D bench across the left two-thirds, with the spot diagram (±50 µm, now centred on the polychromatic centroid) in a right column, a read-only prescription table, the Optimize row ("Not run yet. Current RMS 15.9 µm") and the chromatic focal shift plot.

**Same thing?** Yes. Neither has a sweep or 3D, which is correct for request 2. Left's "Field sweep" button is gone, which is correct.

### 2. Information inventory

| Left (L) | Right (S) |
|---|---|
| λ legend with indices, field 1.00° | n F/d/C in table |
| Surface radii, stop, lens f/t, detector z 100.76, paraxial F′ | R1–R4, lens names, detector z 132.88 (at paraxial focus) |
| Bench y ticks ±20, z −20…120 | z 0…140, no y axis |
| Input beam / lens / stop & detector controls with numeric fields | Beam diameter 16.0, field angle 1.5 sliders; detector buttons |
| RMS 5.23, EFL 97.101, BFL 91.030, f/8.09, Airy 5.8 | RMS 15.9, Airy 4.5, EFL 100.22 |
| Per-λ table (n, EFL, focus z, RMS, GEO, centroid y, vignetted); long. and lat. colour | Paraxial EFL per λ, BFL, axial colour 152 µm |
| Spot ±20 µm, Airy and RMS rings | Spot ±50 µm, per-λ RMS 18.4/16.6/11.8, centroid x/y, f/6.26, vignetting, best-focus z |
| Through-focus RMS | — |
| Chromatic focal shift with spectral bar | Chromatic focal shift (partly masked) |
| Optimize, Undo/Redo/Reset | Optimize + "Not run yet. Current RMS 15.9 µm" |

### 3. Layout

**Left.** Without the 3D, the bench spans the full width. Its 2D height (about 470 px) is generous for an essentially thin horizontal figure, and the upper and lower thirds of the bench are empty. The same collisions as pairs 09–10 at the top-left legend/axis.

**Right.** The bench takes the left 2/3 and the spot diagram fills the right column. The spot caption text **runs off the right edge** ("best-focus z 132.63 mm (detector 132.8…" is clipped). The header readouts are again unboxed, with the Airy line touching the buttons. There is a 100 px gap between the bench's axis and the table.

### 4. Colour and type

As pairs 09–10. In the right's spot diagram, the RMS ring is orange and the Airy ring grey dashed. Per-λ dots are blue/green/red and legible at this ±50 µm scale. This is the clearest spot diagram on the right side across the three optics pairs.

### 5. 3D

None (correctly, at this stage).

### 6. Three biggest problems

**Left**
1. **The bench is too tall for its content,** and the rays occupy the middle third. *Change:* reduce the bench height or add a zoomed focus inset; use the space for the spot diagram.
2. **The legend collides with the y axis.** *Change:* move the legend outside the plot.
3. **Red RMS headline.** *Change:* neutral or Airy-relative colour.

**Right**
1. **The spot caption is clipped past the right edge.** *Change:* wrap the caption, or constrain it to the column width.
2. **Unboxed, crowded header readouts.** *Change:* put the readouts in a card row.
3. **No through-focus or lateral information,** and the bench has no y axis. *Change:* add a y scale to the bench, and add a through-focus curve near the spot diagram.

---

## Patterns across all pairs

Setup S = the 1580×774 light apps (left in 01, 02, 05, 07, 08, 10; right in 03, 04, 06, 09, 11). Setup L = the 1600×1000 apps (the other side).

### Interpretation

- **L adds analysis beyond the request almost every time,** and usually the additions are the ones an engineer would ask for next:
  - min-pitch-to-pass and clearance-vs-pitch curves for both arrays (01, 02);
  - clearance decomposed by type and a DRC table with formulas (03, 04);
  - exact Onsager values at the current T, acceptance rate, ⟨|m|⟩ and the exact c(T) curve (05, 06);
  - ABCD matrices, loading metrics and tolerance percentiles (07, 08);
  - through-focus RMS, lateral colour, GEO radius and vignetting (09–11).

  It also adds Undo/Redo and keyboard hints to every app.
- **S reads requests more literally** and occasionally more faithfully. It shows the optimizer's "before" slot when nothing has run (09–11), puts units on the C and χ axes (06), and per pair 01 escapes every BGA ball through layers instead of L's sparse 1-in-4 signal pattern. In the BGA pairs S's interpretation is closer to a real fanout, while L's sparse pattern makes the problem easier than requested and never flags that.
- **Request outcomes in a hard state.** S's BGA screenshots sit at a failing pitch (1.10) and produce a 62-entry callout of unchanged values (01). L sits at the nominal pitch and reports "nothing shifted" (01). Neither demonstrates the halo/override path in a readable way.
- **Numerical precision.** In the RC pairs, L's f−3dB (308.5, 374.5 Hz) is consistently about 0.2% below S's (309.2, 375.4 Hz). The closed form for three equal loaded sections gives 309.2 Hz, which suggests L reads the crossing off a sampled grid (07, 08).

### Layout

- **L uses card grids** with aligned gutters, section headers and summary strips (01, 02, 03, 04, 07, 08, 09–11). Its failures are overflow (right columns cut off in 01, 02; footnotes clipped in 03, 04), dead bands where content is centred in a tall cell (01, 02, 05) and occasional label collisions inside plots (09–11).
- **S places blocks loosely,** with few containers. Headline readouts float unboxed in the top-right corner (08 Δ, 09–11 RMS/EFL), and there are large empty regions (02 bottom-right, 07 left column, 03/04 top-view card). Text collides with other text or marks: per-via labels (01, 02), title vs caption (07), legend crossed by reference lines (07, 08), Airy text vs buttons (09–11). Captions run past panel edges (01 7-row labels, 11 spot caption).
- **Readout placement.** L tends to put the most decision-relevant comparison first (08's summary strip, 01's Δ card). S tends to tuck it away (08's corner Δ).

### Colour

- **Both setups misuse red for non-alarm values.** S uses red as a series/identity colour and on slider fills: the cascade and headline (07), Cascade A (08), the T slider fill (05, 06). L uses red for the optics RMS headline even when it is below the Airy radius (09–11).
- **L keeps one meaning per colour within an app** (signal orange / GND teal / fail red / pass green in 01–02; stage colours consistent across schematic, readouts, table and legend in 07–08). Its lapses are within-app collisions: two oranges in one legend (03, 04), the same amber for both cascades (08), and an amber MC band on an amber line (08).
- **S's colour-keyed readouts are a strength** where used: 03/04's readout colours match the drawing's legend, and 10's n F/d/C are coloured by wavelength. But S lets alarm colours flood a figure (01, 02 at the failing pitch) and uses green for a delta between two failures (01).
- Both setups use the same orange/navy Ising spins and blue/green/red wavelengths. That looks like shared domain convention, not a toolkit constraint.

### Type and number formatting

- **L uses monospace numerals** for every readout and table, with fixed decimals and units on ticks (Hz/kHz/MHz in 07, 08). Its small text is too small in places: schematic labels about 8 px (08), DRC formulas (03, 04).
- **S uses one proportional font throughout,** with inconsistent decimals ("1" next to "0.861" in 03; −0.1125 vs −0.113 in 01, 02). Tick labels are raw ("10000", "1e+6" in 07, 08). Ticks are sparse (a single "0.5" in 03/04; −1/0/1 in 05; 0/−50/−100 in 08).

### Information density

L shows roughly two to three times as many distinct quantities per app (see the inventories). Its canvas is 31% larger, which explains some but not most of that. L's density is mostly well organised. Its costs are overflow and small type. S's lower density coexists with more dead space, so S is not trading density for breathing room. Its space goes unused.

### 3D

- **S's 3D views share one look in every pair that has one** (03, 04, 09, 10): a dashed white grid floor on a grey gradient, the model small and centred, no in-scene labels, fixed framing. In 09 and 10 the view is shrunk to a 400 × 225 thumbnail. The identical scene style across unrelated apps suggests a toolkit default (floor, background, camera) that the author never overrode. The one advantage is translucency that shows through-holes (04).
- **L's 3D views are larger** (about half a panel row), framed on the model, and carry in-scene labels and dimensions (03, 04: J1 pin 1, MH1, t 1.80, L2 GND @ t/2) and view toggles (x-ray, ghost housing, section, fan only). Its backgrounds follow the page theme. Its weaknesses: a dark housing that vanishes on a dark background (03), an opaque board that hides the PTHs by default (04), and a camera that leaves a third of the viewport empty (09, 10).

### What looks like a toolkit limitation rather than an author's choice

- **S:**
  - The identical 3D scene (grid floor, gradient, small model) across 03, 04, 09 and 10.
  - A global clock/play widget whose label carries elapsed time ("pause · 52.6 s", "play · 0.0 s", "play · 3.5 s") in 05, 06, 09 and 10. In the optics pairs it duplicates the app's own "Play field sweep" button and its time doesn't drive the field-angle slider.
  - Plot defaults with sparse auto-ticks and raw numeric labels (03, 04, 07, 08).
  - Labels placed at fixed offsets with no collision avoidance (01, 02, 07, 08).
  - A focus outline left on a control group (10) and on the lattice (06).

  These recur across unrelated apps, so they look like what the S rendering stack gives by default.
- **L:** no single artefact recurs that looks imposed, apart from the fixed-length history axes that leave early plots empty (05, 06). L's problems vary per app and look like authoring choices: overflow and colour collisions.
