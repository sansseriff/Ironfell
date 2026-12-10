# Blind design critique

The comparisons below describe the visible states. Controls, method labels and data are evidence of the interface's intent. A still image cannot establish their behavior, numerical correctness or implementation.

## Pair 01 · Five- and seven-row BGA fanout

### What each side built

**Left.** A shared control rail drives two staggered arrays with densely populated, layer-coded fanouts. Each array has an adjacent clearance table. The main figure is the pair of board drawings, and a large amber report directly beneath them records the batch of via shifts.

**Right.** A clearance workbench makes the two board drawings and a shared clearance-versus-pitch plot the principal figures. The five-row board is the detailed editing view. The seven-row board is marked auto and is presented as a comparison, with a five-row inspector and model documentation in a separate rail.

Both are comparative studies, but their routing assumptions and editing scope diverge. Left routes many signals across multiple layers and presents changes across both variants. Right routes fewer signals, uses a stated coplanar clearance model, and presents the seven-row array mainly as an automated reference. Left more directly demonstrates the requested batch override and per-variant audit. Right better supports topology inspection and repeated rule checks. At the displayed pitch of 1.10 versus 1.30 mm and with different routing, the sign of the delta cannot establish which is the better layout.

### Information inventory

| Left | Right |
| --- | --- |
| • Pitch 1.10 mm, via 0.300 mm, eight columns, pad 0.50, drill 0.15 and trace 0.10 mm. Shared-drive, detent and persistence instructions. Reset Overrides.<br>• Signed seven-minus-five delta +0.1875 mm, equality reference 0, minima −0.1125 and 0.075 mm, 0.10 mm limits, delta at optimum 0, and 17/46 results below 0.10.<br>• Five-row L2 and surface allocation, seven-row L2/L3 and surface allocation. Pitch brackets, 1 mm scale bars, escape edges, top copper/ground/signal/removed-via/violation key, row colors, dashed amber halos and individual red values. Limiting pairs P1_1 ↔ G1 and V3_7 ↔ EV1_7.<br>• Both tables give row, via Y and minimum clearance. They show manual asterisks, ranges where relevant, two removed vias, surface rows without via Y, all-row minima and definitions. Five-row medians 0.412/0.672/0.672/0.672 mm, seven-row 0.412 then mostly 0.672 with 0.526 in row 5.<br>• Five-row row-1 objective, clearance in mm against via Y below pad row in mm, own pad, other top, L2, selected optimum and 0.10 reference. Visible y ticks 0/0.5 and x tick 1.<br>• Amber report gives threshold 0.15 mm, +0.05 mm Y, pass conditions, 62 flagged (22/40), 0 better/62 unchanged/0 worse, and exact ID rows with before → live values. Visible entries repeat 0.075 → 0.075. | • Pad Ø0.50, drill Ø0.15, 0.10 mm rule, ball pitch 1.30 mm, via Ø0.300 mm and trace/neck 0.100 mm. Derived pad/drill/annular ring/pad gap 0.500/0.150/0.075/0.800. Reset (1), Apply overrides, Undo/Redo, counts by variant and type.<br>• Five-row 8 signals/3 edits, seven-row 14 signals/auto. A–E/A–G rows, ball IDs, pitch brackets, 1 mm scales, removed Xs, ground-offset outline, trace arrows and escape edges. C4 selected, ΔY 0.380 and clearance 0.281. Yellow limiting-gap locations.<br>• Five-row per-row cards give numeric and letter rows, IDs, removed/auto state, via ΔY, minimum 0.281 per row, clearance bars and red rule ticks. Detailed five-row signal table gives ball, current/optimal ΔY, net minimum and mode, with 29 ground vias home and one offset. Separate C4 objective gives detent, optimum 0.380 → 0.313, clearance and ΔY in mm, window approximately 0.40–1.10 and 0.00–0.30, red 0.10 line and failing zone.<br>• Global minima 0.281/0.154 mm, identified copper pairs, signed −0.127 mm/−45.2%, unedited five-row baseline, 0 vs 0 gaps below 0.10, lane split 0.142 mm. Pitch plot has two variant keys, current markers and delta, 0.80–1.80 mm x ticks, 0.00–0.50 mm y ticks, red rule and estimated crossing pitches 0.897/1.118 mm.<br>• Batch card states threshold, offset and pass settings, explains which copper is considered, reports zero eligible signal vias and closest 7-row E3 at 0.184 mm, and offers rerun and hide controls. Legend and visible model notes explain signal/ground/violation/global-minimum colors and coplanar checks. Footer gives edit, restore, undo and persistence instructions. |

**Meaningful differences.** Left supplies a two-variant row audit and a visible ID-by-ID batch log. Right supplies individual five-row placements, closest copper pairs, a pitch envelope, rule crossings and a reason the listed seven-row global minimum can be lower than the smallest qualifying signal-via clearance. Left's report of unchanged gaps is valuable evidence about the shift itself. Right's zero-result report is equally valuable at its stated settings.

### Layout

**Left.** The rail, two boards and two matching tables share a clear top alignment. The report sits beneath the left board/table and leaves most of the space beneath the right side open. Individual 0.075 labels collide visually with nearby traces and reach the next panel at the right edges. The objective's optimum label runs into its chart edge. The five visible columns would need to stack in board/table groups at narrower widths.

**Right.** Cross-variant comparison is strong because the two boards occupy one row and the lower pitch plot uses their common baseline. The seven-row panel has no corresponding row audit. The low-clearance note sits far from the board details it refers to, and dense documentation continues at the bottom of the inspector rail. Cards could stack, but board labels and the five-row card column need minimum readable widths.

### Colour and type

**Left.** Copper orange and distinct layer colors define the topology. Amber dashes and red values encode different thresholds appropriately, but putting both on nearly every signal leaves the unique violation hard to pick out. Green on the positive delta can imply a safe result even with a negative minimum. Mixed three- and four-decimal clearance readouts also make comparison less direct.

**Right.** Teal ground and amber signal traces remain legible through the bends. Yellow identifies the actual minimum, red identifies the rule, and blue/lilac distinguish the variants in the pitch plot. The golden delta reads as a caution. Compact monospaced values scan well, while common muted labels are small.

### Three biggest problems per side

**Left**

1. Repeated warning text obscures copper at the points under review. Keep all halos, put one label on the worst gap, and reveal other values when their vias are selected.
2. A large positive delta dominates two unsafe absolute minima. Give both minima equal top billing with explicit PASS/FAIL labels and make the delta secondary.
3. The batch note consumes width while most entries report the same result. Keep the full ID audit and use a paired, expandable table with columns for ID, applied offset, before, after and change.

**Right**

1. Seven-row clearance lacks the row-level visibility given to five-row. Provide the same compact audit next to either selected board.
2. The batch note and global minimum use different clearance scopes. Put “eligible via clearance” and “all-copper minimum” side by side with their limiting pair or ID.
3. The layouts are difficult to compare visually when the inspector and plot compete for attention. Keep them on a common scale, anchor the minimum callouts consistently, and collapse the single-via diagnostic when no via is selected.

## Pair 02 · Five-row BGA fanout and manual edits

### What each side built

**Left.** A board drawing, a compact row summary and a control rail form an annotated routing study. The board shows the two removed vias and a retained ground override. An inset explains the clearance tradeoff behind an optimal via Y.

**Right.** A large board shows individually named pads, two empty sites and a retained ground offset, with a nearby row audit and a right-hand diagnostic stack. Its figure treats copper identity, the escape path and the limiting pair as first-class features.

Both capture the requested edit state. Left presents a dense, separate-layer breakout and the consequences of encroachment. Right shows sparse signal escapes and makes individual editing and diagnosis more discoverable. Left's layer allocation matters when reviewing a real multilayer escape. Right's individually named geometry and override status better serve the edit-and-verify request. The pitches and copper models differ.

### Information inventory

| Left | Right |
| --- | --- |
| • 5 × 8 stagger, pitch 1.10 mm, via Ø0.300 mm, pad 0.50, drill 0.15, trace 0.10. Minimum −0.1125 mm, limit 0.10, at optimum 0.075 mm, annular ring 0.075 mm, 17 pairs below rule. Reset Overrides and drag/detent instructions, including GND home at 3p/8.<br>• Board's P1_1 ↔ G1 pad–via minimum −0.113 mm, red 0.075 labels, 1 mm scale, pitch bracket, escape edge, top copper/dogbone/row-4 trace, L2, GND, row-colored signals and two dashed removed-via rings.<br>• Table row, role, via Y and min clearance in mm, GND row 0 0.412 manual with range 0.41–0.81, row 1 two vias removed and 0.623 with 0.62–0.77 range, rows 2/3 0.623 and 0.075, row 4 surface and 0.231, all rows −0.113. Median, range and threshold key.<br>• Objective for row 1 column 3, own pad web, other pads/dogbones, L2 traces, optimum 0.623 mm, 0.10 reference. Clearance y ticks 0/0.5 and via-Y x ticks 0.5/1, both axes in mm. | • Five-row stagger, pad Ø0.50, drill Ø0.15, rule ≥0.10 mm Cu–Cu, row E at escape edge. Global 0.281 mm, GND ball D4 ↔ trace C4, no sub-rule gaps.<br>• Pitch 1.30, via pad 0.300 and trace/neck 0.100 mm. Pad, drill, ring and pad-gap values 0.500/0.150/0.075/0.800. Reset (1), Apply overrides, Undo/Redo and 0 signal/1 GND override status.<br>• A–E rows, individual ball IDs, A2/B3 removed, ground offset dashed home, C4 ΔY 0.380 and clearance 0.281, yellow minimum, 1.30 mm pitch bracket, 1 mm scale, escape edge at Y 6.80 mm and trace arrows.<br>• Five row cards with row IDs, named signals, current ΔY 0.380–0.835 mm, auto/removed states, 0.281 mm margins, rule ticks and limiting pairs. Row scope and keyboard/restore/persistence notes. Visible signal table repeats current/optimum Y, net minimum, mode and selected C4.<br>• C4 clearance-vs-ΔY curve with optimum 0.380 mm → 0.313, detent, rule shading and axes in mm (0.40–1.10 ΔY, 0–0.30 clearance ticks). Minimum clearance vs pitch, current point and rule line, 0.80–1.80 mm and 0–0.50 mm ticks, click-to-set and ≈0.897 mm crossing. |

**Meaningful differences.** Left identifies routing layers, explicitly explains the objective's competing copper and shows a visible failed case. Right identifies every pad, gives individual overrule state and a pitch operating envelope, and explains the exact row minimum. Those additions help locate and recover from edits.

### Layout

**Left.** The board sits high beside its table, and the inset fits beneath related settings. The right and lower expanses of the page are mostly empty. Labels around the densely packed rows are tight and the outermost red values sit near the frame edge. The drawing and its table could remain paired in a stacking layout.

**Right.** The main board is centered vertically with a large blank strip above it. The same strip could bring the complete via table into view, since it now continues below the bottom edge in a separate column. Row cards are aligned and visually adjacent to the board, although they duplicate part of the detailed table. At smaller widths the board and cards need a deliberate ordering.

### Colour and type

**Left.** Orange and purple identify layers, green identifies GND, and red consistently signals sub-rule clearance. The oversized red global value creates the right visual priority. Dense red labels run at smaller type than the equally important pad/via identities.

**Right.** Amber and teal make net type legible even before reading the labels. Green carries a clear passing meaning in the card stack. Yellow around the selected minimum is distinct from the green pass state. Muted text for auto/removed status and limiting pairs is small against dark cards.

### Three biggest problems per side

**Left**

1. The grounds and signals lack persistent IDs on the drawing. Show the selected via and its limiting neighbor by ID in both drawing and row table.
2. A range and an asterisk do little to quantify the retained override. Display current, detent and signed override for the edited GND via.
3. The row annotations consume copper space. Keep a single leader for the worst violation and put per-via readouts in the related row inspector.

**Right**

1. The empty strip over the main figure and the cut-off detailed table use space unevenly. Top-align board and inspector and collapse duplicate row detail.
2. The selected C4 card shows 0.281 while the objective header gives 0.313 at the same ΔY. Name both scopes beside their values and identify each limiting object.
3. The original task is an escape-routing study. Explicitly identify which copper layer the angular traces occupy and what other layers, if any, participate in the modeled rules.

## Pair 03 · Breakout with inspection, inner plane and thermal rings

### What each side built

**Left.** An equal-width top-down and 3D pair sits over a multi-series clearance plot and a derived-geometry/DRC panel. The final additions appear as a labeled tight via, copper at mid-board, and labeled thermal rings.

**Right.** A large top view with a plain-language stack-up summary sits beside a smaller 3D preview, a compact readout rail and one overall clearance plot. Its inspection label and mounting rings are prominent in the drawing.

Both visibly incorporate the additions at 1.8 mm board thickness. Left emphasizes design-rule diagnosis and explicit layer inspection. Right emphasizes a concise report of the requested geometry. Left's DRC exposes a negative internal ground web that a single overall clearance number would leave in a passing state. The displayed values follow different geometry rules, so 0.164 and 0.169 mm are not a precision comparison.

### Information inventory

| Left | Right |
| --- | --- |
| • Pitch 1.03 (range 0.80–2.00 mm), thickness 1.80 (0.8–2.4 mm), eight pins (4–12), Undo/Redo/Reset. Via snap 0.05 mm with free modifier, one/stagger/all drag targets. Board about 17.5 × 8.0 mm, 1 mm grid, pitch bracket and J1 pins 1–8.<br>• V1 callout 0.635 mm to pad 2 and Δ(+0.00, −0.90), global clearance 0.164 between pads 1 and 2. MH1/MH2 ground Ø1.12, 8 × Ø0.30 at R1.21. Legend for PTH/pin, via, 0.20 trace, housing, violation and thermal rings.<br>• X-ray on, ghost and section off, Fit, orbit/pan/zoom/linked hover instructions. J1 pin 1, MH1/MH2, thermal Ø0.30, L2 GND at t/2 = 0.90, t 1.80 and minimum 0.164 on model.<br>• Plot x 0.8–2.0 mm by 0.2, y 0–1 mm by 0.10, current p=1.03 → 0.164, p≥1.005, 0.15 rule, overall min and pad–pad/via–pad/via–via/trace/mount/by-thickness key, thickness-insensitive annotation and drag-to-set prompt.<br>• Derived formulas and values for pin 0.330, PTH drill/pad 0.566/0.866, via drill/pad 0.300/0.600, housing 8.24×1.13×1.50, mount Ø1.12 at ±6.28, thermal ring and board 17.48×8.0×1.80. DRC copper 0.164, hole–hole 0.464, PTH 3.18:1 and via 6.00:1 aspect, tightest via 0.635, L2 web −0.136 warning, thermal spacing 0.626, 0 vias under housing and minimum pitch 1.005. Edge-distance and persistence notes. | • Pitch 1.03 mm, boardThickness 1.8 mm, pinCount 8 pins and Reset via offsets. Blue drag handles and dashed defaults, pitch bracket, J1 row indices 1–8, dashed 9.04 × 2.63 mm housing. V1 callout 0.652 mm to pin 2 pad, via pad Ø0.425/drill 0.225. MH1 and MH2 each 8 thermal.<br>• PTH pad Ø0.86, drill 0.56, pin Ø0.36 and ring 0.15. Via pad Ø0.43, drill 0.23 using max(0.20, t/8), ring 0.10. Two Ø1.00 mounts, pad Ø1.60 and 8 Ø0.30 ground thermal vias at R1.20. Board 1.8 mm, inner ground at 0.90 mm, antipads +0.25 mm, traces 0.20 mm.<br>• Minimum 0.169 mm between pad5/pad6, rule ≥0.15 mm, smallest passing pitch 1 mm, PTH pad Ø0.861, via drill 0.225. Copper, draggable via, minimum, violation and housing legend. 3D title identifies inner GND at mid-thickness.<br>• Overall minimum clearance vs pitch at current thickness/count/offsets, purple curve and “now” dot, vertical current-pitch line, red dashed 0.15 mm rule, axes in mm. Visible x ticks 1.2–2.0 in 0.2 steps and y tick 0.5. |

**Meaningful differences.** Left identifies the limiting mechanism, shows formulas, compares clearance constraints and flags the L2 web. Right gives antipad allowance and separates an uncluttered overall plot from the geometry. Both distinguish an inspected via from the overall minimum in text. Left gives that distinction a second visual cue by labeling the measured pad gap directly.

### Layout

**Left.** The top views share gutters and height. The plot spans about two-thirds below, and the DRC panel packs formulas, values and results together without dominating the drawing. The row of plot keys is dense and the explanatory footer is very close to the bottom edge. Responsive-looking card groups would still require the DRC to follow the plot when stacked.

**Right.** The drawing and its spec list are comfortably grouped. The inner-plane header sits above its own frame while the top-view header sits inside its card. Plot and legend align to the right group, with considerable air below the 2D notes. The independent metric rail is easy to move but could become detached from the views at lower widths.

### Colour and type

**Left.** Gold identifies plated features, white the total clearance curve, mint a pass/current reading, and amber the highlighted via and ground warning. The highlight and warning have different shapes and belong to different views. Small formula text and dim geometrical variants place a high reading burden on the DRC reader.

**Right.** Copper, blue drag handles and purple clearance form a clear key. Thin gray references and small gray type on white are hard to read. Drill 0.225 in the inspection and 0.23 in the note are visibly rounded versions of the same value, with no precision convention stated.

### 3D

**Left.** The board fills the frame, with clear gold pins, a dark housing and a quiet background. The X-ray view and leaders locate the mid-plane and board thickness. The shallow angle stacks several layers visually; the section control would aid inspection, but its result is outside this frame.

**Right.** The slab, through features, housing and several thermal features are visible, but small. The dense, glittering perspective floor is higher contrast than the transparent assembly and competes with the buried plane. The view title carries information that is hard to recover from the geometry itself.

### Three biggest problems per side

**Left**

1. The negative L2 web can disappear amid green results. Give it a prominent warning tied to a marked section or plane location.
2. The top view has two competing clearance readings near pin 1. Use explicit “tightest via” and “overall minimum” annotations with separate endpoints.
3. The plot keys promise categories that are hard to trace where curves overlap. Direct-label the limiting envelope and let optional constraints be toggled from the legend.

**Right**

1. The 3D floor makes the most recent addition hard to see. Enlarge the assembly, fade the grid and label or section the inner plane.
2. Housing/pin labels and the pad IDs in the minimum statement appear offset by one. Use the same numbering in the geometry and the clearance report, including both endpoints.
3. The graph's “now” dot leaves the engineer to connect it to two separate readouts. Label the marker with pitch and clearance and mark the passing-pitch intersection directly.

## Pair 04 · Three linked breakout views

### What each side built

**Left.** The top view and 3D model get equal prominence. A large clearance envelope and a calculation panel under them make this a parameter-and-rule workbench, with several visible options for editing and inspecting.

**Right.** A large top-view editor anchors an asymmetrical layout, with 3D, a main clearance plot, and headline design values on the right. The simpler plot illustrates the specific relationship requested.

The core interpretation is the same. Left goes further in connecting drag modes, plot cursor, defined rules and derived dimensions. Right gives the data at a glance, although the user has fewer visible routes from the clearance curve back to the responsible copper and geometry. Both use pitch 1.27 mm, thickness 1.60 mm and eight pins, but different pad and drill dimensions plausibly explain the different minima.

### Information inventory

| Left | Right |
| --- | --- |
| • P/T/N 1.27/1.60/8, ranges 0.80–2.00 mm, 0.8–2.4 mm and 4–12. Undo/Redo/Reset. Via drag snap 0.05 mm, free modifier, one/stagger/all and stagger selected.<br>• Board 13.2 × 8.0 mm, grid 1 mm, pitch 1.27, J1 pins 1–8, p=1.27 bracket, 0.295 mm gap between pads 2/3. Legend for PTH/pin, via, 0.20 trace, housing and <0.15 mm violation.<br>• Ghost housing, pin-row section, Fit, orbit/pan/zoom and linked hover help for 3D. Pin 1, 0.295 minimum and thickness t=1.60 on model.<br>• Plot axes in mm, x 0.8–2.0 by 0.2, y 0–1.00 by 0.10. Current marker 1.27 → 0.295, dashed 0.15 rule, failed zone, p≥1.005 crossing, thickness note and keys for overall min, pad–pad, via–pad, via–via, trace and minimum at t=0.8/2.4.<br>• Derived formulas and values: square pin 0.406, PTH drill/pad 0.675/0.975, via drill/pad 0.267/0.567, housing 10.16×1.27×1.59, board 13.16×8.0×1.60. DRC checks and counterparts: copper 0.295, hole–hole 0.595, aspect 2.37:1 and 6.00:1, no untented vias under housing, smallest passing pitch 1.005. | • Pitch 1.27 mm, boardThickness 1.6 mm, pinCount 8 pins, Reset via offsets. Blue handles and dashed home positions, pitch bracket, pins 1–8, housing 10.96 × 2.87 mm and a purple pad-gap marker.<br>• PTH pad Ø0.94, drill 0.64, pin Ø0.44, ring 0.15. Via pad Ø0.40, drill 0.20 via max(0.20, t/8), ring 0.10. Trace 0.20 mm, board 1.6 mm, minimum 0.325 between pad4/pad5 with rule ≥0.15 mm.<br>• Right rail: minimum 0.325 mm, rule 0.15, smallest passing pitch 1 mm, PTH pad Ø0.944 and via drill 0.2. Copper/handles/minimum/rule/housing legend. 3D title describes slab, barrels, vias and housing as sharing parameters.<br>• Plot at current thickness, count and via offsets, purple overall curve, “now” point, gray current-pitch marker, red dashed 0.15 mm rule, axes in mm. Visible x ticks 1.2–2.0 by 0.2, y tick 0.5. |

**Meaningful differences.** Left provides input bounds, DRC, selectable edit scope and an explicit plot threshold crossing. Right brings the overall current minimum to a higher level of visual prominence and lists drill, ring and trace dimensions in prose-like rows. Left's derived data is more useful when deciding why the board clears and what to adjust.

### Layout

**Left.** The matching top panels support side-by-side reading. The chart is wider than the DRC table, appropriately giving more area to the curve. The DRC explanation under the bottom table edge is partially cut. Headers above the 2D modes and 3D controls are full enough that a narrower view would need to wrap controls or stack the panels.

**Right.** The board, diagram notes and sparse mini-dashboard read clearly. The lower-left card has substantial unused height. 3D and the readout rail share the upper-right row, so the model gets less space than its image frame suggests. Cards could reflow, although there is little visual relationship between the detached legend and the plot.

### Colour and type

**Left.** The mint numeric gap and annotated white overall curve stand out on a dark, faintly ruled plot. The other series are more difficult to identify. Blue has a consistent role for active input/markers and red for failing clearance. Precise aligned numbers are useful; the formula column is small.

**Right.** Purple ties the gap to the metric and chart. Orange copper and blue handles have good separation, and red remains the rule color. The large 0.325 is legible. The gray explanatory labels are much quieter, and 1, 0.2 and 0.944 use visibly different precision without a shared convention.

### 3D

**Left.** Large, sharply framed board and pins, strong green/gold/dark material separation and on-model thickness show the connector pose well. With opaque board and housing, plated barrels are not apparent in the default state. The visible ghost and section controls address exactly where they are hidden.

**Right.** Transparency shows some barrels and the pins through the housing at the initial angle. The assembly is small against a high-frequency grid and the hardware fades into the gray. There is no visible thickness dimension or view fitting control.

### Three biggest problems per side

**Left**

1. The default 3D state emphasizes tall pins while the requested barrels are largely hidden. Start with a labeled section or a small section inset.
2. The chart has several visually coincident traces but still devotes a long row to their legend. Label the active constraint and optional traces at their distinct segments.
3. The plot's endpoint at 1.0 mm cuts an auxiliary curve and the DRC note is clipped at the viewport. Use explicit out-of-window continuation and let the bottom content scroll or grow.

**Right**

1. Too much of the 3D frame is devoted to the floor. Fit the model, lower grid contrast and add a thickness leader.
2. The board numbering and stated “pad4 ↔ pad5” are ambiguous against a gap drawn around the displayed fifth and sixth positions. Use one indexing convention throughout.
3. A readout of “1” leaves the threshold precision and active constraint unclear. Mark the crossing in the plot with units and the limiting pair.

## Pair 05 · Live Ising lattice

### What each side built

**Left.** A large lattice with a status strip sits beside simple controls and two wide time-series charts. The screenshot shows a mature run near critical temperature, with enough history to see small fluctuations.

**Right.** A larger lattice and a denser control/telemetry column make the simulation a real-time dashboard. It shows an early run below critical temperature, with little recorded history yet.

The same requested simulation is recognizable on both sides. Left foregrounds the evolving lattice and raw history, and right makes the experimental state and equilibrium references easier to inspect. The difference in domain patterns and curve occupancy reflects both temperature and elapsed sweeps.

### Information inventory

| Left | Right |
| --- | --- |
| • 128×128, periodic boundaries, Metropolis, one sweep per frame. T 2.27 J/k_B, h 0.00 J, Onsager T_c = 2/ln(1+√2) ≈ 2.269. Pause at 52.6 s, Step 1 sweep, Randomize/hot start and All up/cold start.<br>• Spin +1 yellow / −1 navy, sweep 1573, T/T_c=1.000, “disordered phase,” m=0.302.<br>• m=Σs/N, y ticks −1/0/1, sweep axis visible roughly 1200–1550 by 50, dashed m₀=0 for T>T_c. Energy equation with coupling and field terms, e in J, visible y ticks 0/−1 and sweep ticks, dashed Onsager u(T) at h=0. Blue and orange data respectively. | • Metropolis one sweep as N random-site trials per frame, 128×128 = 16,384, periodic, J=1, k_B=1, orange +1/navy −1.<br>• T 2.000 J/k_B with range 1.0–4.0 and field h 0.000 J with ticks −1.0/−0.5/0/+0.5/+1.0. Marked T_c ≈2.2692 and equation. Pause, Step, Randomize, All up, T→T_c, h→0, T/T_c=0.881 ordered and keyboard/reset help.<br>• Sweep 75, m=M/N −0.0245, e=E/N −1.5459, window mean |m| 0.0153, acceptance 14.4%. Amber m and cyan e, x ticks −400/−300/−200/−100/now, m y ticks −1 to 1 in 0.5 steps, e y ticks −2 to −0.50 in 0.25 steps. Exact dashed ±m₀=0.9113 and e=−1.7456 with h=0, N→∞. |

**Meaningful differences.** Left supplies the energy definition, elapsed time and absolute sweep labels. Right provides enough live telemetry to recognize early relaxation, reports acceptance and |m|, states the conditions for both exact references, and lets the reader jump to T_c and h=0.

### Layout

**Left.** A clear two-column composition places the large square beside aligned charts, and the lattice footer combines status and spin legend. Compact sliders and buttons fit above the charts. The fixed-looking horizontal rows would need wrapping on a narrower viewport.

**Right.** Cards align down the control column, the two plots share a width, and the spin legend is immediately beneath the image. A strip under the lattice is empty while the right side continues farther, but the square remains the main figure. One evidence-bearing control group would wrap better than a single row of six buttons and a phase note.

### Colour and type

**Left.** Yellow/navy spin domains are immediately distinguishable, with colored data and muted analytical guides in the charts. Red occupies the temperature track up to its handle, which gives a normal input undue alarm weight. The rounded T/T_c=1.000 and phase claim need compatible precision.

**Right.** Orange/navy domains have strong contrast. Blue means primary action, amber/cyan distinguish measurements, and pink-red marks the critical temperature and equilibrium guides. The distinct purposes are recoverable from labels, though the guide lines read more like thresholds at first glance. Monospaced statistics scan quickly despite small labels.

### Three biggest problems per side

**Left**

1. A reader cannot see current energy without estimating it from the graph. Show live m, e and sweep together beside the plots.
2. A rounded critical ratio of 1.000 reads inconsistently with a categorical phase. Display a few more digits or use “near T_c” within the final displayed increment.
3. The field and temperature slider bounds are invisible. Add endpoint values and give T_c a dedicated tick with a neutral base track.

**Right**

1. The two time series are almost empty at sweep 75. Let the initial window fit available data and expand to the full fixed history as it fills.
2. Units and time reference take inference in the charts. Label the x-axis “sweeps before now” and put e's chosen units in the energy axis or title.
3. At a glance the equilibrium guides can read as alarm thresholds. Keep their explicit conditions and use a quieter, consistent theoretical-reference style.

## Pair 06 · Ising quench, spin painting and temperature sweep

### What each side built

**Left.** The square lattice shares its column with the temperature-sweep results, while transport, painting-related shortcuts, sweep configuration, live metrics and histories form the other column. The screenshot shows an idle sweep and a running ordinary simulation.

**Right.** A square lattice and its paint instructions occupy the left, with a compact 2×2 chart grid on the right under straightforward transport and sweep commands. The screenshot is paused near initialization, with reference guides visible but no plotted run.

Both frame the requested experiment, but left exposes the measurement protocol as configurable and makes space for previous, live and uncertainty marks. Right treats the specified protocol as a fixed, readable procedure and gives four plots equal status. Right makes “21 steps” explicit. Left offers more control for engineering an experiment and gives the unstarted heat plot a theoretical comparison. The captured output cannot establish progressive updates.

### Information inventory

| Left | Right |
| --- | --- |
| • 128×128 periodic, Metropolis, N random-site trials per frame; +1/−1 legend, paint drag up/Shift down, brush radius 3. T 2.000 J/k_B across 1.0–4.0, h 0.000 J across −1 to 1, T_c equation ≈2.2692, T/T_c 0.881 ordered.<br>• Pause, Step, Randomize, All up, Quench (T=1.5), T→T_c, h→0, shortcuts and undo/reset help. Sweep T 1.5→3.5, equilibrate 200, measure 800 sweeps/step, speed 10 sweeps/frame, idle progress.<br>• Sweep 75, m +0.0259, e −1.5378, window mean |m| 0.0101, acceptance 14.2%. History x −400 to now by 100, m y −1 to 1 by 0.5, e y −2 to −0.50 by 0.25, exact ±m₀ 0.9113 and e −1.7456 for h=0, N→∞.<br>• Sweep results prompt, run ±1σ/previous/live key, c=N·var(e)/T² and χ=N·var(abs(m))/T. Both temperature axes tick 1.5–3.5 by 0.5, c y ticks 0/1/2, χ 0/2/4, red T_c markers and theoretical heat-capacity curve labeled exact, N→∞. | • 128×128 periodic Metropolis, one sweep/frame. T 2.87 J/k_B, h 0.00 J, Onsager equation and 2.269 marker. Play at 0.0 s, Step 1 sweep, Randomize hot, All up cold, Quench to 1.5, Sweep and Stop. Fixed T scan 1.5→3.5 in 21 steps, 500 equilibration +1500 measurement sweeps each.<br>• Sweep 1, T 2.87, T/T_c=1.265/disordered, m=−0.002, two spin colors and drag/Shift-paint instructions.<br>• Magnetization and energy across sweeps with m ticks −1/0/1, e ticks −2/−1/0, gray equilibrium references m₀=0 (T>T_c) and u(T) (h=0). Specific heat C=N·var(e)/T² in k_B and susceptibility χ=N·var(abs(m))/T in 1/J against T (J/k_B), y ticks 0/0.5/1 where exposed, T ticks 2/3 where exposed, vertical Onsager T_c guides. Curves have no visible samples in this frame. |

**Meaningful differences.** Left gives brush size, an explicit sweep progress slot, adjustable sample budgets and a heat reference. Right tells the experimenter the number of steps and supplies units for both sweep responses. Both calculate susceptibility using fluctuations of the magnitude of magnetization as labeled, which should be disclosed distinctly from the signed-m fluctuation definition when comparing physical results.

### Layout

**Left.** Brush radius is in direct reach under the lattice. Plot areas align well within their separate columns, but the small sweep charts could become cramped once live and previous runs are plotted together. The configuration strip has several tightly coupled controls on one line.

**Right.** Four congruent frames make the chart roles easy to anticipate, and the full protocol is visible next to Sweep and Stop. The control row nearly spans the available width and is wider than the right-hand chart group. There is little hierarchy within the four blank charts, so the requested temperature experiment recedes into the same visual weight as the histories.

### Colour and type

**Left.** Amber m, cyan e, violet heat and mint susceptibility make four observables separable. Red dashed critical/equilibrium references are identifiable by labels. The purple Quench and green Sweep buttons distinguish different experiment actions. Plot labels are small, especially in the scan cards.

**Right.** Spin colors are high contrast, and a blue border frames the editable lattice. Gray dashed references are appropriately subdued but nearly disappear in places. Red in the filled T slider does more visual work than the critical tick. The main buttons have equal visual weight whether they initiate or terminate a procedure.

### Three biggest problems per side

**Left**

1. The scan header omits the 21-step count and the chart axes omit units. Put “21 temperatures” beside the range and label both measured axes and T.
2. The histories spend most of their width on unrecorded sweeps. Expand the historical window as samples arrive so the quench response is readable from its first frames.
3. The experimental plots are much smaller than the history plots. Promote them while a scan is active and show step, temperature, equilibration and measuring status together.

**Right**

1. No visible cue tells a reader whether the four empty plots are waiting for Play, waiting for Sweep or drawing the first sample. Give each plot a state-specific empty message and show live sweep progress.
2. The long fixed protocol lacks a visible tradeoff between speed and precision. Expose a pace control and show the completed step count without obscuring the advertised sampling protocol.
3. Current energy is absent from the status line and painting gives no visible brush feedback. Add a compact m/e status and a brush cursor at the lattice.

## Pair 07 · Three-stage RC ladder

### What each side built

**Left.** A conventional ladder schematic over a simple Bode plot is the main figure. R/C sliders, a cutoff readout and an explanation of loading occupy a spare left column.

**Right.** A matching schematic and Bode plot are paired with a stacked parameter, cutoff and ABCD inspector. This makes the stage/cascade relationship explicit in both the circuit and its evaluated complex numbers.

Both show the requested loaded and unloaded responses. Right is closer to what an engineer auditing the cascade would want because the stages' individual ABCD results and their product are exposed at the cutoff. Images alone cannot establish that either cascade consumes independent reusable stage outputs internally.

### Information inventory

| Left | Right |
| --- | --- |
| • Shared R 10.0 kΩ and C 10.0 nF. Cascade −3 dB 0.3092 kHz, schematic output 309.216 Hz, single stage 1/(2πRC) 1.592. Note explains coincident unloaded curves, ABCD multiplication, ≈0.194× single-stage cutoff versus 0.51× for buffered stages.<br>• Three stage blocks, Vin/Vout, ideal source/open output, R1–R3 at 10.000 kΩ and C1–C3 at 10.000 nF, each f_c=1.592 kHz. Series resistors and shunt capacitors to return.<br>• Bode magnitude in dB (0 to −100 by 20) and frequency in Hz, decade labels at 10, 100, 10,000, 100,000 and 1e+6 where visible. Three unloaded keys, loaded M1·M2·M3, coincident dashed stage response, solid red cascade, dashed −3 dB guide and marked crossing. | • R 10 kΩ, slider ticks 1/10/100 kΩ, C 10 nF, 0.1/1/10/100 nF. Log sliders, editable-looking numeric boxes and undo/redo help.<br>• Circuit shows AC input, open Vout, series R/shunt C, color-coded stage boxes, R=10 kΩ/C=10 nF per stage and H=1/A_total. Four matching plot keys and coincidence note.<br>• Cascade 308.5 Hz, definition relative to DC, single stage 1.592 kHz, ratio 0.1938, unloaded-product cutoff 811.4 Hz, loading shift −62.0%, at 1 MHz −167.9 dB.<br>• ABCD at the cascade cutoff: each stage A=1+j0.1938, B=1.000e+4 Ω, C=j1.938e−5 S, D=1.000. Cascade A=0.8121+j1.156, B=2.962e+4+j7753 Ω, C=−1.503e−5+j5.742e−5 S, D=0.9624+j0.5815. Stage equations and stage-object product explanation.<br>• Bode magnitude y 0 through −120 dB in tens, x 10 Hz–1 MHz in decades. −3 dB line, 308.5 Hz crossing and single-stage 1.592 kHz vertical reference. |

**Meaningful differences.** Right exposes the intermediate matrices, numeric slider limits, the no-loading comparison in Hz, a single-stage marker and actual 1 MHz attenuation. Left gives the per-stage f_c right at each component. The two cutoff readings differ by about 0.7 Hz at the same displayed components. The visible precision on left suggests more certainty than the chart and calculation method establish.

### Layout

**Left.** Good schematic/plot alignment and a dedicated left column. The long loading explanation sits well below its cutoff, separated by a blank strip. Inside the Bode frame the upper-right legend intersects the −3 dB guide. A narrative below the plot could reflow separately from the controls.

**Right.** The rail contains three coherent tasks, and the plot's legend gets a shallow row outside the data. The schematic, legend and plot align along both edges. The matrix has enough width in this state, but splitting A/B and C/D across two lines makes comparison more work than a compact four-column table.

### Colour and type

**Left.** Tinted green, orange and purple stage panels match the curve key. Red distinguishes the loaded response, yet also looks like an alarm on a valid cutoff. Dashes and wording help with coincident lines, although the single visible purple trace can still be mistaken for just stage 3. Three-decimal schematic values compete with simpler slider values.

**Right.** Cyan, green and lilac consistently identify stages, with amber for the loaded output. The reference guides are fine but readable. Hz, kHz and MHz are formatted more legibly than raw scientific tick notation. The large amber cutoff yields a clear reading order.

### Three biggest problems per side

**Left**

1. The loaded trace exits the plot near the high-frequency end. Extend the magnitude range or state the continuation and the 1 MHz value at the boundary.
2. The design gives no evaluated stage/cascade matrix to audit. Add a small expandable ABCD table at the marked cutoff.
3. The in-plot legend overlaps a reference and the cutoff appears in two units at different precision. Move the key out of the data and use a shared cutoff display in Hz.

**Right**

1. The loaded curve also exits well before 1 MHz. Fit the full range or indicate that the annotated endpoint is below the plotted window.
2. Four complex matrix elements are compressed into a two-column arrangement. Give A/B/C/D named columns, with B and C units in the header.
3. Dashed colors alone make the three coincident unloaded traces hard to interpret. Direct-label the common trace “stages 1–3” in the equal-components state.

## Pair 08 · Two cascades and Monte Carlo tolerance

### What each side built

**Left.** Two parallel columns show controls, schematics and Bode plots, with the B tolerance band, histogram and Resample action under the right-hand figure. Red and blue make the cascades visually distinct.

**Right.** A summary strip precedes two closely matched circuit-and-plot stacks. The lower row puts a selectable ABCD table beneath A and a self-contained tolerance dashboard beneath B.

Both implement the same visible study including the 4.7 nF override. Left makes A and B easier to track by color across columns. Right better supports an engineer comparing distributions and inspecting the model because it shows the component matrix, nominal and mean, spread, percentiles and seed together. Samples and cutoff readings differ across the screenshots.

### Information inventory

| Left | Right |
| --- | --- |
| • Independent A/B R 10.0 kΩ and C 10.0 nF. A 309.2 Hz, B 375.4 Hz, B−A 66.2 Hz, 21.4% of A. Stage-1 single-pole reference 1592 for both.<br>• Two three-stage schematics with Vin/Vout, R1–R3 10 kΩ, C1/C3 10 nF in both and C2 at 10 nF A / overridden 4.7 nF B. Individual f_c=1.59 kHz except B2 3.39 kHz.<br>• Matched magnitude charts y 0/−50/−100 dB, x 10–1e+6 Hz by decade. Three unloaded stages, loaded nominal in own color, other cascade in gray, −3 dB crossing and dashed guides. B adds light blue min–max envelope at R±5%, C±10%.<br>• Method note specifies 200 independent uniform part perturbations, scaling ABCD outputs and multiplying M1·M2·M3, parameters shared with nominal study, and nominal marker. Histogram title gives count 200; visible x ticks 360/380/400 Hz and nominal guide. Resample, min–max width 78.04 Hz and σ 17.31. | • A 308.5 Hz, B 374.5 Hz, B−A +66.05 Hz, +21.41%, ratio 1.2141, B 5–95% 347.7–401.3 Hz. Ideal source/open load H=1/A_total and undo/redo help.<br>• Independent 10 kΩ/10 nF controls with slider ranges/ticks, A follows inputs, B stage 2 fixed C=4.7 nF in both header and schematic. Stages 1–3 identified, open output. Stage cutoffs A all 1.592 kHz, B 1.592/3.386/1.592 kHz. Cutoff ratios 0.1938/0.2353 and 1 MHz attenuation −167.9/−161.3 dB.<br>• Four response keys plus other cascade, matched decade axes 10 Hz–1 MHz and 0 through −120 dB by 20, annotated −3 dB crossing per cascade. B min–max envelope legend for 200 samples, R±5%, C±10%.<br>• ABCD table tabs for A/B, shown at 308.5 Hz. A stage rows each 1.000+j0.1938, 1.000e+4 Ω, j1.938e−5 S and 1.000. A product 0.8121+j1.156, 2.962e+4+j7753 Ω, −1.503e−5+j5.742e−5 S and 0.9624+j0.5815. Formula and stage-output note.<br>• B study includes override in uniform perturbations, nominal 374.5 Hz, mean 373.2 Hz, σ 16.5 Hz (4.42%), min–max 341.6–406.9 Hz, 5–95% 347.7–401.3 Hz, Resample and seed 584250904. Histogram x 340–400 Hz by 20, y 0–20 by 4, mean/nominal markers and mean ±σ shading. |

**Meaningful differences.** Left exposes the method in a longer explanation and keeps the two nominal cascades visually separate. Right gives a repeatable sample identifier, bounds as well as width, distribution references, matrix inspection and per-cascade high-frequency readings. These make the band and distribution interpretable without estimating endpoints from the figure.

### Layout

**Left.** The A/B columns share a regular rhythm through the Bode figures. The top delta floats in B's column rather than labeling the comparison. At the bottom the protocol explanation and histogram live in different columns, and the histogram's lower card edge is outside the captured height. Schematic and chart groups could stack as units, but the tolerance method should stay with B.

**Right.** Strong shared gutters from inputs through plots and lower panels. The plot key stays outside each plot, leaving more space for data. The B histogram shares its panel with the study settings and summary. On a narrow screen, keeping that panel with B would retain the meaning of the two-column layout.

### Colour and type

**Left.** Red A and blue B carry through value, controls and nominal chart. Green/orange/purple mark stages. Red marks both A and the B override, creating a semantic conflict. The blue envelope can be picked out around the nominal blue line, although they approach the same weight around cutoff.

**Right.** Stage color and dashes are consistent, and orange consistently identifies the local loaded response. The same orange on both charts makes cross-panel comparison rely on panel headings and gray “other” keys. Override red and the star are conspicuous, but a manual setting need not read as a fault. Aligned summaries and engineering prefixes aid scanning.

### Three biggest problems per side

**Left**

1. The tolerance outcome has a width and σ without visible bounds or quantiles. Put the actual range and central 90% interval beside the histogram.
2. The B override uses the same red as A. Use an explicit lock/override marker in B's own visual language.
3. The histogram and settings compete for limited bottom height. Give the histogram more vertical room, explicit count/bin labeling, and move the method and Resample into its card.

**Right**

1. Matching orange nominal curves are ambiguous when judging A against B. Give each cascade a stable line identity in both charts and keep the envelope tied to B.
2. The tolerance band is thin and close in color to the nominal curve, and both loaded curves run out of the y window. Use distinct lightness for the band, plus full-range scaling or endpoint annotations.
3. The histogram y ticks lack an explicit count label and nominal overlaps the mean near the top. Label the axis and place the two markers in a small keyed row or separate label lanes.

## Pair 09 · Optical bench with editable prescription

### What each side built

**Left.** A large 2D bench and 3D model share the top row. The lower row combines a surface-by-surface editor, spot diagram, per-wavelength diagnostics and two focus plots. The prescription is an explicit editing surface with glass selectors.

**Right.** The 2D bench remains the largest figure, with an enlarged right-hand spot chart. Prescription, chromatic plot and smaller 3D preview form a lower band. Right puts the optimizer's status immediately alongside its action.

Both show an editable prescription in the required form. Left better integrates it with first-order outputs, focus curves and camera operations. Right gives a convenient side-by-side read of spot and ray fan and clearer feedback on whether an optimization run exists. Their captured beam diameters, field angles, surface radii and focus conventions differ, so the spot radii are properties of separate setups.

### Information inventory

| Left | Right |
| --- | --- |
| • Banner states exact 3D Snell trace, Sellmeier glass and F/d/C wavelengths 486.1/587.6/656.3 nm. Bench key gives n for N-BK7/N-SF5 (1.52238/1.68750, 1.51680/1.67270, 1.51432/1.66664), field 1.00°, 15 meridional rays per λ. Axial z mm grid in 10 mm steps, height markings from −20 to +30, stop Ø12.0, labeled S1–S4 radii +61.60/−44.60/−45.00/−129.60, lens f≈51/−104 and thickness 6/3, detector z=100.76 auto and paraxial F′ marks.<br>• Field sweep ±5°, Fit, Zoom to focus and 3D buttons; drag, zoom, pan and undo hints. Model has orbit/pan/zoom, fan only, reset, 37 rays × 3 wavelengths with hexapolar pupil, field and detector z.<br>• Prescription columns surface, radius/thickness mm, glass and n_d. OBJ, STO, S1–S4 and IMG. Stop-to-S1 4.000, successive distances 6.000/1.000/3.000/90.763, N-BK7/air/N-SF5/air, flat/auto-focus rows, Enter and nudge instructions, radius convention. EFL 97.101, BFL 91.030, f/8.09 and track 100.76 beside it. Beam Ø12.0, field +1.00°, clear Ø28.0, autofocus checked, paraxial jump, Optimize R4+detector, Undo/Redo/Reset.<br>• Spot center y=1.6917 mm, ±20 µm box, 5 µm grid, wavelength dots and Airy/RMS circles. Cards show 5.23 µm polychromatic RMS, EFL/BFL 97.101/91.030, working f/8.09 and Airy r 5.8 µm.<br>• Per λ material indices, EFL 97.006/97.101/97.207 mm, paraxial z 100.922/101.030/101.140 mm, RMS 5.70/3.79/5.92 µm, geometric radius 16.74/11.04/8.40 µm, centroid y 1.6917/1.6916/1.6917 mm and 0/377 vignetted. Axial −0.217 mm, lateral 0.06 µm, EFL difference −0.202 mm.<br>• Through-focus curves by color plus overall black, Δz from detector −0.4 to +0.4 mm, RMS 0–50 µm, detector at 0, best focus Δ+0.000 and paraxial markers. Chromatic Δz relative to d, 450–700 nm at 50 nm steps, −200 to +300 µm at 100 µm steps, real vs paraxial/detector, spectrum, F/d/C points, spread 275.2 µm and F−C −203.8 µm. | • Beam Ø16.0 mm, nominal field 1.5°, paused play at 3.5 s and current field −2.3°, Sweep ±5°, focus jumps and Reset lens. Drag/typing hints. Headline RMS 24.4 µm, paraxial d EFL 100.22 mm and Airy r 4.5 µm.<br>• Bench z in mm with visible numbered ticks 0 through 140 by 20 and intermediate ticks, N-BK7/N-SF5 shapes, four handles and R values 50.3/−53.3/−51.4/−230.8, optical axis and detector z=133.52 mm at paraxial focus.<br>• Spot ±100 µm, 50 µm grid, centered about centroid. F/d/C short wavelengths 486/588/656 and RMS 27.1/25.2/20.4 µm. y=−4.039 mm, f/6.26, no vignetting, RMS and Airy rings, best focus z=133.14 mm.<br>• Editable prescription: input z=0 and 30.64 mm to next; S1–S4 radius, 6/1/3/92.88 mm next thicknesses, material, n_d and V_d for glass 1.51680/64.2 and 1.67271/32.3. Glass arrows, Enter/flat convention and S4 detector distance hint. Adjacent EFL 100.22 mm, BFL 92.88 mm and C−F focus 152 µm. Optimize R4+focus, method and “Not run yet · current RMS 24.4 µm.”<br>• On-axis focal shift Δz vs d-best-focus in µm, visible y ticks 100/200/300 and wavelength up to 700 nm, real and paraxial curves, detector/d lines and wavelength marks. Live-with-bench 3D and drag-to-orbit hint. |

**Meaningful differences.** Left includes a clear stop, lens aperture, named field/pupil ray counts, detailed wavelength metrics and a through-focus plot. Right shows Abbe numbers, first input distance, dedicated best-focus jump and persistent run status. The labels “BFL” and “S4 to next” on right show the same 92.88 in this state; a lab user needs to see their definitions independently when the detector is moved.

### Layout

**Left.** The input table, spot and analysis read coherently beneath the two top views. Early surfaces fit tightly together in the 2D view, and the field animation appears as both a top action and a small play control near the field input. The focus charts at bottom right have crowded legends and titles; the spot plot and all four analysis cards hold their own. The three lower cards are natural stacking units if the viewport narrows.

**Right.** The spot, its metrics and the 3D preview align down one column. A few ambiguities result from placing global stats alongside the focus controls and plot header. The separate timer, sweep button and actual angle sit in a sparse strip above the ray fan. Prescription, focal-shift chart and 3D have different header treatments and bottom extents, which makes the lower band feel less cohesive.

### Colour and type

**Left.** Blue/green/red identify wavelength in the bench, spot and table. Near-coincident ray traces appear green in the bench. Cool translucent glass, blue controls and orange radius handles are otherwise distinct. Red on the polychromatic RMS looks like a fail signal without a criterion. Small label text mostly earns its space through aligned numbers and explicit units.

**Right.** Orange indicates RMS, bend handles and the RMS ring. Blue/purple identify glass in the drawing and prescription, while blue/green/red dots identify wavelengths. The color of the full bench fan reads predominantly as green. Large first-order metrics and quieter captions create hierarchy but chart axes and table help are faint.

### 3D

**Left.** A close camera fills the panel with glass, stop, bundle and detector. The faint floor orients the assembly without obscuring optics. Glass profiles are visible through translucent surfaces. The rear detector face and several dense rays retain good contrast. At the default scale the entry bundle starts outside the frame.

**Right.** A small optical train sits on a dark rail over a bright, dense perspective grid. The detector silhouette is clear, but the two adjacent glass volumes and wavelength rays are harder to separate. The empty foreground emphasizes the floor more than the train.

### Three biggest problems per side

**Left**

1. The optimizer has no visible run state or before/after slot. Put current, baseline and optimized RMS together by the button and name whether the field was held fixed.
2. The narrow prescription and bottom-right charts compete for small labels. Widen the prescription fields and move focus legends outside the plotting data.
3. Two sweep affordances and an auto-focused detector make control ownership unclear. Use one play/pause group with the instantaneous angle, and state which detector setting remains active during a sweep.

**Right**

1. The 3D optics are too small to verify synchronization visually. Fit the train, soften the floor and label L1, L2 and the detector.
2. Three adjacent controls/readouts express field or time with different meaning. Label set angle and instantaneous angle, show the sweep duration, and use one transport.
3. The editable prescription has strong geometry data but its focus outputs are easy to confuse. Define EFL, optical BFL and current S4-to-detector distance beside the editor and keep optimization changes there.

## Pair 10 · Optical bench with 3D and field sweep

### What each side built

**Left.** A broad section view with a dedicated animation strip drives a right-hand spot plot and a compact 3D preview. A read-only surface/material table and an on-axis chromatic plot are placed beneath the bench.

**Right.** The 2D and 3D views are paired at equal height. Numeric lens, stop and detector fields sit below with spot and focus analyses. The visible angle is the ordinary field setting while the sweep button is ready to start.

Both embody the optical bench request. Left makes the paused sweep angle explicit and provides a clear optimizer baseline. Right better serves the new 3D inspection request with a view that exposes glass thickness, rays and detector, and through-focus makes refocus behavior easier to inspect. The displayed optical designs and field states are different.

### Information inventory

| Left | Right |
| --- | --- |
| • Beam 16.0 mm and field setting 1.5°, detector best/paraxial focus and Reset lens. Play at 3.5 s, separate sweep ±5°, instantaneous angle −2.3°. Drag instructions. RMS 24.3 µm, Airy r 4.5 µm, EFL(d) 100.22 mm.<br>• Axial z in mm, labeled 0–140 in 20 mm steps, two glass profiles, four curvature handles and labeled radii 50.3/−53.3/−51.4/−230.8, axis and detector 132.88 mm at paraxial focus.<br>• Centroid-relative ±100 µm spot/50 µm grid, F/d/C 486/588/656 with RMS 27.0/25.1/20.3 µm, y −4.039 mm, f/6.26, no vignetting, RMS/Airy circles and best focus z=132.50 mm.<br>• S1–S4 table, radii, following distances 6.00/1.00/3.00/92.88 mm, glass/air and F/d/C indices for N-BK7 1.52238/1.51680/1.51432 and N-SF5 1.68750/1.67271/1.66664. EFL by λ 100.19/100.22/100.31 mm, BFL 92.88 mm, C−F axial color 152 µm.<br>• Optimize R4+focus, method and “Not run yet” with 24.3 µm current value. On-axis chromatic best and paraxial focus, detector and d reference, y in µm with 0–300 labels, x in nm to 700 where visible and colored markers. Live 3D/orbit caption. | • Banner states real exact 3-D Snell, Sellmeier, both glasses and three exact wavelengths. Key lists indices 1.52238/1.68750, 1.51680/1.67270, 1.51432/1.66664 and 15 meridional rays per λ at 1.00°. Bench z ticks −10 to 100+ by 10 mm and height ticks −20 to +30, stop Ø12.0, radii +61.60/−44.60/−45.00/−129.60, lens f≈51/−104, thicknesses 6/3, detector 100.76 auto and paraxial markers. Field sweep ±5°, Fit, Zoom to focus, 3D, drag/zoom/pan/undo hints.<br>• 3D orbit/pan/zoom, fan only, Reset view, 37 rays × 3 λ with hexapolar pupil at 1.00°, detector z=100.76.<br>• Beam Ø12 mm, field +1.00° and second play control, clear aperture Ø28.0, lens thicknesses 6.00/3.00, numeric radii and lens z 0.00/7.00, lens f 51.04/−103.96 mm, stop −4.00, detector 100.76, auto-focus checked, paraxial jump, optimize, Undo/Redo/Reset and radius/thickness conventions.<br>• Spot ±20 µm/5 µm grid, y=1.6917 mm and 1.00°, Airy and RMS circle key. Poly RMS 5.23 µm, EFL/BFL 97.101/91.030 mm, f/8.09, Airy 5.8 µm. Per λ n indices, EFL 97.006/97.101/97.207, paraxial z 100.922/101.030/101.140 mm, RMS 5.70/3.79/5.92 and GEO radius 16.74/11.04/8.40 µm, centroid 1.6917/1.6916/1.6917 mm, 0/377 vignetted. Longitudinal −0.217 mm, lateral 0.06 µm and F−C EFL −0.202 mm.<br>• Through-focus RMS with per-color and overall curves, 0–50 µm, −0.4…+0.4 mm relative to detector, detector guide/best Δ+0.000 and paraxial markers. Chromatic best/paraxial/detector, Δz rel. d −200…+300 µm, wavelength ticks 450–700 by 50 nm, wavelength strip/FdC markers, spread 275.2 µm, F−C −203.8 µm. |

**Meaningful differences.** Left gives a separate instantaneous angle and current optimization status. Right gives explicit numeric geometry fields, more detailed focus and vignetting data, an aperture stop, camera controls and a larger 3D view. Neither screenshot establishes the stated 4-second sweep schedule or shows a completed optimization.

### Layout

**Left.** The upper controls span into the spot-column territory, and the animation strip is visually detached above the bench. The focus chart below the bench starts on a different boundary from the compact surface table, while the vertical spot-to-3D stack reads well. Large open zones above the 2D rays and at its right put the small 3D view lower than needed.

**Right.** Paired top panels organize the major figures well. Below them, controls, spot and charts align in cards. The right edge of the bench's z scale crowds the 2D/3D divider. Small labels in the metric and curve grid can get busy, but interactive geometry fields are clearly grouped by component.

### Colour and type

**Left.** Glass blue/purple and orange rim handles are easy to identify, and orange RMS has a corresponding ring. The spot legend differentiates wavelengths distinctly; the overlaid rays have far less color separation. Light gray explanatory text is hard to read against white in places.

**Right.** Blue playing/active controls and muted glass fills distinguish actions and geometry. Exact wavelength labels provide a stable key in bench, spot and metric table, but overplotting again combines rays visually. Red RMS has no explicit threshold, while the close-packed optical output is otherwise readable through good unit labels.

### 3D

**Left.** The glass/detector/rays can be found within the view, but are small against a dark rail and a dense perspective-floor texture. Very little panel area is used to communicate the optical stack itself.

**Right.** The two glass bodies and stop are visibly separated by outlines and fill, the detector has a readable silhouette, and the grid is quiet. The close camera keeps the beam convergence legible. A clipped entry bundle and near overlap of the front components remain at the current angle.

### Three biggest problems per side

**Left**

1. The 3D preview does not show the lens profiles clearly enough for an engineering inspection. Zoom to the train, reduce floor contrast and add fixed component labels.
2. The play timer and separate sweep button divide the same workflow. Use a single labeled transport with elapsed/period and instantaneous angle.
3. Rays in the section view visually collapse into one color. Provide wavelength visibility controls or offer a magnified focus comparison.

**Right**

1. Auto-focus and a sweep can change the meaning of the spot reading in tandem. Show current sweep phase, angle and detector mode together.
2. The optimizer has no visible baseline/result area. Reserve a compact before/after line next to the action, retaining the current value until it runs.
3. The crest of the through-focus figure and the chromatic legend are cramped. Give them larger axis text and an external legend, while keeping color-coded data and detector guides.

## Pair 11 · Optical bench and chromatic optimization

### What each side built

**Left.** A full-width ray-trace section sits above precision geometry inputs, a spot chart, a diagnostic table and two focus plots. The bench makes draggable surfaces, the aperture stop and the detector the primary figure.

**Right.** The 2D bench and an unusually large spot chart stand side by side with headline RMS and EFL. A lower strip holds a read-only prescription, an explicit optimization status and a single focal-shift plot.

Both serve the same experiment. Left makes manual lens/detector positions and the through-focus behavior easier to inspect. Right gives the spot more visual prominence and directly tells the user the optimizer has yet to run. The left autofocus and right paraxial-focus states, as well as beam size, surface shapes and field, mean their spot sizes cannot be used as a head-to-head result.

### Information inventory

| Left | Right |
| --- | --- |
| • Exact Snell and Sellmeier banner, N-BK7/N-SF5, λ 486.1/587.6/656.3 nm, and bench legend with n pairs 1.52238/1.68750, 1.51680/1.67270, 1.51432/1.66664. Field 1.00° and 15 meridional rays per λ. Bench z ticks −20 to +120 by 10 mm, height −20 to +20 by 10, stop Ø12.0, radii +61.60/−44.60/−45.00/−129.60 and lens focal lengths/thicknesses ≈51.0/6.00 and −104.0/3.00. Detector z=100.76 auto, paraxial focus markers, Fit/Zoom to focus and drag/pan/zoom/undo guide.<br>• Beam diameter 12.0 mm, 1.00° field and clear Ø28.0. Both thicknesses and radii editable, z 0.00/7.00, lens d-line f 51.04/−103.96, stop z −4.00, detector z 100.76. Auto-focus checked, paraxial jump, Optimize R4+detector, Undo/Redo/Reset, conventions for radius sign and changes in thickness.<br>• Spot ±20 µm/5 µm grid, y centroid 1.6917 mm at 1.00°, F/d/C points and Airy/RMS circle key. Polychromatic RMS 5.23 µm, EFL 97.101, BFL 91.030 mm, f/8.09 and Airy 5.8 µm.<br>• Per-wavelength n, EFL 97.006/97.101/97.207 mm, paraxial z 100.922/101.030/101.140 mm, detector RMS 5.70/3.79/5.92 µm and GEO 16.74/11.04/8.40 µm, centroids 1.6917/1.6916/1.6917 and 0/377 vignetted. Axial F−C −0.217 mm, lateral 0.06 µm and EFL difference −0.202 mm.<br>• Through-focus graph with drag-to-move detector, y 0–50 µm and x −0.4…+0.4 mm, best Δ+0.000, color and overall curves and paraxial markers. Chromatic best vs paraxial vs detector, wavelength 450–700 nm by 50, Δz −200…+300 µm by 100, rainbow strip and F/d/C points, spread 275.2 µm and F−C −203.8 µm. | • N-BK7/N-SF5 title and drag help. Beam 16.0 mm, field 1.5°, detector-to-best/para­xial-focus actions and Reset. RMS 15.9 µm, d-line EFL 100.22 mm and Airy 4.5 µm.<br>• Bench z in mm, labeled 0–140 by 20, optical axis, four radii 50.3/−53.3/−51.4/−230.8, detector 132.88 mm at paraxial focus. S1–S4 table with radius, to-next distance 6.00/1.00/3.00/92.88, glass and n_F/n_d/n_C (1.52238/1.51680/1.51432 and 1.68750/1.67271/1.66664). EFL F/d/C 100.19/100.22/100.31 mm, BFL(d) 92.88 mm, axial color C−F 152 µm.<br>• Spot ±50 µm centered about poly centroid, 25 µm grid, F 486 RMS 18.4, d 588 16.6, C 656 11.8 µm. Centroid x≈0, y=2.621 mm, f/6.26, no vignetting, solid orange RMS and dashed gray Airy rings, best-focus z=132.63 mm and detector text clipped at the right edge.<br>• Optimize R4+focus, “Not run yet” and current RMS 15.9 µm. On-axis shift plot, real and paraxial curves, dashed detector and d focus lines, visible y ticks 0/100/200/300 µm, wavelength axis through 700 nm and marked C. |

**Meaningful differences.** Left supplies stop and clear aperture, numeric geometry, exact wavelength legend, additional diagnostics and a through-focus plot. Right gives clean separate focus commands, current optimizer state and spot-center x/y. The two visible signs used to report chromatic color follow opposite subtraction orders; the method and sign both matter more than a bare number.

### Layout

**Left.** The large bench keeps curves, radii and detector on one continuous axis. Its x labels and drag help sit low, close to the card edge, and the top-left wavelength key crowds a height tick. The control, spot and charts below align well but need distinct widths and stacking behavior.

**Right.** The spot is large enough to see individual wavelength distributions and is clearly separate from the bench. The metrics sit over it, although the focus buttons intrude into the same region at the top. The bench leaves a tall empty zone above the lenses and rays. A long spot caption runs off the right edge, losing part of the detector context. Surface table and chromatic plot share a lower zone but look independently placed.

### Colour and type

**Left.** Colored wavelength text and points tie the bench to the table and graphs. Subtle tinted surfaces and orange handles make the shapes and their controls legible. Rays visually blend in the section view, and red for the main RMS suggests a judgment unsupported by a visible limit. Metric labels are small but clear.

**Right.** Orange repeats on the RMS circle/readout/radius handles, purple and blue identify the glass shapes, and wavelength colors identify spot points and material index columns. Header values command attention. Some of the captions, axes and reference labels use low-contrast gray. The spot wavelength labels favor shorthand over the exact decimals in the request.

### Three biggest problems per side

**Left**

1. The requested before/after optimization is not visible as an output area. Put baseline and result labels beside Optimize with an explicit run state.
2. The main section makes the overlapping colors almost impossible to compare. Add independent wavelength controls and use the focus-zoom view to separate the endpoints.
3. The full-width main plot crowds its own key and guide at the edges while the lower data feels compressed. Keep the legend and instructions in a dedicated margin and allow the analysis panels to claim more area.

**Right**

1. The spot caption truncates the detector reference at the right edge. Wrap or use a short labeled value row beneath the chart.
2. The focus controls and headline values overlap their visual territory while the upper bench has space to spare. Put beam/field/focus on a shared toolbar over the bench and keep spot stats over the spot only.
3. The current and best-focus detector values and the optimizer are visible in different places. Place current z, proposed z and before/after RMS together, with an explicit statement of the reference used for BFL.

## Patterns across all pairs

The recurring styles cross the left/right labels, so the grouping here uses only visible presentation. The dense card-based workbench appears on the right in 01, 02, 05, 07, 08 and 10, and on the left in 03, 04, 06, 09 and 11. The more open white-figure presentation occupies the opposite side in each pair. The optical workbench itself is light-themed in 09–11. Its grouping rests on the cards, controls and diagnostics.

- **Layout.** The workbench usually treats the screen as coordinated rows of panels. Pairs 03–04 use matching 2D/3D frames over a chart/DRC split. Pair 08 aligns two complete circuit-and-plot stacks with an experiment summary above. It does sometimes misallocate height, as in 02's space above the board and incomplete table, or pack too much into a panel header, as in 09–11's optical diagnostics. The white-figure side frequently gives one figure generous room through asymmetric placement. That works for the 11-right spot diagram and 05-left lattice. It leaves awkward residual space in 01–02 and 04 and creates a real edge overflow in 11.
- **Colour and type.** The workbench more often applies colors systematically across data roles, with teal/amber nets in 01–02, violet/mint scan variables in 06 and stable stage colors in 07–08. It commonly adds monospaced numerics and uses units/prefixes well. Its references can be over-signaled in red (05–06 equilibrium, 09–11 RMS), and the same loaded-response amber weakens A/B identity in 08-right. The white-figure side has effective pair-specific devices, particularly violet clearance carried from geometry to plot in 03–04 and A red/B blue in 08-left. It also tends to use small gray ticks and gives ordinary data warning colors, such as the temperature fill in 05–06 and nominal loaded red in 07.
- **Information density.** The workbench often exposes secondary evidence an engineer can verify. Examples include explicit limiting pairs and clearance-vs-pitch thresholds (01–02), derived rules and internal web (03–04), acceptance and stability telemetry (05–06), evaluated ABCD matrices (07–08), and GEO radius, vignetting and through-focus (09–11). This is useful when output is tied to a marked picture and immediately costly when duplicated or tiny. The white-figure layouts excel when a targeted addition is prioritized: the 01-left exact-ID batch audit, 06-right 21-step protocol and 09–11 visible optimizer status are concrete examples the denser side could learn from.
- **Interpretation.** The workbench tends to expose the model and offer extra ways to manipulate or diagnose it. The white-figure side more often turns each incremental request into a directly visible figure, note, setting or table. Both approaches have blind spots. In 01 the supposed “same” comparison uses different route counts/layers and editing scope. In 03–04 the inclusion of calculated DRC auxiliary rules on one side changes what constitutes a comprehensive pass signal. In 09–11 the different detector modes and prescriptions change the displayed spot figures; the request is better served by explicit state than by showing a smaller number.
- **3D.** The workbench typically fits the object to the view, uses a quiet floor and provides camera or sectional controls. In 03–04 its default view is large enough to read material and pose, although opaque defaults conceal the internals in 04. In 09–10 the fitted detector and glass take up meaningful space. The other style consistently has a small object over a dense perspective-grid floor in 03–04 and 09–10. The repeated floor pattern, framing and material treatment across unrelated scenes look like defaults of a common 3D viewport; the screenshots cannot distinguish a toolkit constraint from an unchanged camera/style choice. The transparency itself can be valuable once the object is large enough.
- **Other likely defaults.** Identical white square slider handles, muted axes and axis typography recur across the white-figure interfaces (01–11). Reused panel treatments, data formatting and the opening 400-sweep history recur on the workbench side, even where 75 samples fill less than one fifth of the axis (05–06). Magnitude curves fall below fixed Bode limits in both presentations (07–08). These patterns suggest reusable widgets or plotting defaults. The decisions to leave limits fixed, fit a model loosely or exceed an edge are visible; their cause cannot be assigned from pixels alone.
