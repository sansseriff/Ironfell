# Blind visual judging: pairs

Each pair shows two independent apps built from the same prompts by two different agent setups. Requests so far are listed oldest first; the screenshot is the state after the last one.

## Pair 10

Images: `pair-10-left.png`, `pair-10-right.png`

Requests:
1. Build an interactive optical bench for a two-element imaging lens: a collimated input beam (diameter 2–20 mm, field angle 0–5°) passes through two thick spherical lenses (lens 1 of N-BK7, lens 2 of N-SF5; use the Sellmeier equations for their refractive indices) and focuses onto a detector plane. Trace real rays with exact Snell refraction at every spherical surface (not paraxial) at three wavelengths, 486.1, 587.6 and 656.3 nm, drawn in blue, green and red. Let me drag each lens along the optical axis, and drag a handle on each surface to change its radius of curvature. Show a live spot diagram at the detector plane for all three wavelengths, the polychromatic RMS spot radius in µm, and the paraxial effective focal length.
2. Add a plot of longitudinal chromatic focal shift (best-focus position vs wavelength from 450 to 700 nm), and an 'Optimize' button that adjusts lens 2's rear-surface radius and the detector position to minimize the polychromatic RMS spot radius. Show the RMS before and after.
3. Animate the field angle sweeping smoothly from −5° to +5° and back over 4 seconds, with a play/pause control, so I can watch the ray fan and the spot diagram change live.
4. Add a 3D view of the lens train — both lenses as solid glass elements, the detector, and a bundle of the traced rays as lines — kept in sync with the 2D bench as I drag things.

## Pair 11

Images: `pair-11-left.png`, `pair-11-right.png`

Requests:
1. Build an interactive optical bench for a two-element imaging lens: a collimated input beam (diameter 2–20 mm, field angle 0–5°) passes through two thick spherical lenses (lens 1 of N-BK7, lens 2 of N-SF5; use the Sellmeier equations for their refractive indices) and focuses onto a detector plane. Trace real rays with exact Snell refraction at every spherical surface (not paraxial) at three wavelengths, 486.1, 587.6 and 656.3 nm, drawn in blue, green and red. Let me drag each lens along the optical axis, and drag a handle on each surface to change its radius of curvature. Show a live spot diagram at the detector plane for all three wavelengths, the polychromatic RMS spot radius in µm, and the paraxial effective focal length.
2. Add a plot of longitudinal chromatic focal shift (best-focus position vs wavelength from 450 to 700 nm), and an 'Optimize' button that adjusts lens 2's rear-surface radius and the detector position to minimize the polychromatic RMS spot radius. Show the RMS before and after.

## Pair 01

Images: `pair-01-left.png`, `pair-01-right.png`

Requests:
1. Build an interactive 2D BGA fanout study for a 5-row staggered pad array (pitch = 1.30 mm, pad diameter = 0.50 mm, via diameter = 0.30 mm, via drill = 0.15 mm). Place ground vias and signal escape vias with routing traces to the bottom edge. Write an optimizer that automatically places each signal via's Y position to maximize minimum copper-to-copper clearance from adjacent pads and traces. Expose live controls for pitch (0.8–1.8 mm) and via diameter (0.20–0.45 mm), display the global minimum clearance in mm, and color any clearance under 0.10 mm in red. Let me drag any signal via vertically with a snap-to-optimal detent.
2. Make ground vias draggable vertically too (keeping manual offsets when I change pitch), and add a clean per-row clearance readout table beside the diagram showing row index, signal via Y, and minimum clearance.
3. Remove the two vias I marked with red X's, keep my manual ground-via offset, and add a 'Reset Overrides' button/toggle that clears all manual via drags back to optimal.
4. Add a 7-row BGA variant right next to the 5-row figure, driven by the exact same pitch and via-diameter sliders, and show a live delta readout comparing 5-row vs 7-row minimum clearance.
5. Find every signal via across both the 5-row and 7-row figures whose clearance is below 0.15 mm, highlight them with a dashed amber halo, shift them by +0.05 mm in Y as a manual override, and add a callout note listing their exact IDs and before/after clearances.

## Pair 02

Images: `pair-02-left.png`, `pair-02-right.png`

Requests:
1. Build an interactive 2D BGA fanout study for a 5-row staggered pad array (pitch = 1.30 mm, pad diameter = 0.50 mm, via diameter = 0.30 mm, via drill = 0.15 mm). Place ground vias and signal escape vias with routing traces to the bottom edge. Write an optimizer that automatically places each signal via's Y position to maximize minimum copper-to-copper clearance from adjacent pads and traces. Expose live controls for pitch (0.8–1.8 mm) and via diameter (0.20–0.45 mm), display the global minimum clearance in mm, and color any clearance under 0.10 mm in red. Let me drag any signal via vertically with a snap-to-optimal detent.
2. Make ground vias draggable vertically too (keeping manual offsets when I change pitch), and add a clean per-row clearance readout table beside the diagram showing row index, signal via Y, and minimum clearance.
3. Remove the two vias I marked with red X's, keep my manual ground-via offset, and add a 'Reset Overrides' button/toggle that clears all manual via drags back to optimal.

## Pair 03

Images: `pair-03-left.png`, `pair-03-right.png`

Requests:
1. Build a parametric PCB-to-connector breakout study with shared parameters: `pitch` (0.8–2.0 mm), `boardThickness` (0.8–2.4 mm), and `pinCount` (4–12). Show three linked views simultaneously: (1) a 2D interactive top-down pad/via layout with draggable via offset handles, (2) a 3D view showing the PCB slab, plated through-hole cylinders, and connector housing extruded from the exact same parameters, and (3) a live 2D plot of minimum clearance vs. pitch across 0.8–2.0 mm with a vertical marker at the current pitch.
2. Add an inspection label on the 2D view pointing to the tightest via, increase `boardThickness` to 1.8 mm, and add a second stacked ground plane layer in the 3D view at mid-thickness.
3. Add a thermal-via ring around the connector mounting holes in both 2D and 3D without disturbing any existing manual overrides, labels, or slider positions.

## Pair 04

Images: `pair-04-left.png`, `pair-04-right.png`

Requests:
1. Build a parametric PCB-to-connector breakout study with shared parameters: `pitch` (0.8–2.0 mm), `boardThickness` (0.8–2.4 mm), and `pinCount` (4–12). Show three linked views simultaneously: (1) a 2D interactive top-down pad/via layout with draggable via offset handles, (2) a 3D view showing the PCB slab, plated through-hole cylinders, and connector housing extruded from the exact same parameters, and (3) a live 2D plot of minimum clearance vs. pitch across 0.8–2.0 mm with a vertical marker at the current pitch.

## Pair 05

Images: `pair-05-left.png`, `pair-05-right.png`

Requests:
1. Build an interactive 2D Ising model: a 128×128 spin lattice with periodic boundaries evolving live by Metropolis Monte Carlo (one sweep per frame), with sliders for temperature T (1.0–4.0, in J/k_B) and external field h (−1 to 1), a play/pause control, and live plots of magnetization per spin and energy per spin over the last few hundred sweeps. Mark the Onsager critical temperature on the temperature slider.

## Pair 06

Images: `pair-06-left.png`, `pair-06-right.png`

Requests:
1. Build an interactive 2D Ising model: a 128×128 spin lattice with periodic boundaries evolving live by Metropolis Monte Carlo (one sweep per frame), with sliders for temperature T (1.0–4.0, in J/k_B) and external field h (−1 to 1), a play/pause control, and live plots of magnetization per spin and energy per spin over the last few hundred sweeps. Mark the Onsager critical temperature on the temperature slider.
2. Add a 'Quench' button that randomizes all spins and sets T to 1.5, and let me paint spins up by dragging across the lattice (hold Shift to paint spins down).
3. Add a temperature sweep: when I press 'Sweep', step T from 1.5 to 3.5 in 21 steps, equilibrating at each, and progressively fill plots of specific heat and magnetic susceptibility vs T, so the peak near the critical temperature shows up while I watch.

## Pair 07

Images: `pair-07-left.png`, `pair-07-right.png`

Requests:
1. Build a reusable RC low-pass filter stage component: inputs R (kΩ) and C (nF); it computes its own ABCD (two-port) matrix and its unloaded frequency response from 10 Hz to 1 MHz. Then build a reusable 'cascade' component made of three of these stages in series whose overall response is computed from its stages' computed ABCD outputs (so each stage's loading by the next is included), not recomputed from R and C directly. Show one cascade with sliders for R (1–100 kΩ) and C (0.1–100 nF) driving all three stages, a Bode magnitude plot (log frequency, dB) with each stage's own unloaded response and the cascade total, and a readout of the cascade's −3 dB frequency.

## Pair 08

Images: `pair-08-left.png`, `pair-08-right.png`

Requests:
1. Build a reusable RC low-pass filter stage component: inputs R (kΩ) and C (nF); it computes its own ABCD (two-port) matrix and its unloaded frequency response from 10 Hz to 1 MHz. Then build a reusable 'cascade' component made of three of these stages in series whose overall response is computed from its stages' computed ABCD outputs (so each stage's loading by the next is included), not recomputed from R and C directly. Show one cascade with sliders for R (1–100 kΩ) and C (0.1–100 nF) driving all three stages, a Bode magnitude plot (log frequency, dB) with each stage's own unloaded response and the cascade total, and a readout of the cascade's −3 dB frequency.
2. Place a second cascade beside the first, with its own R and C sliders. In the second cascade only, override stage 2's capacitor to 4.7 nF (its other stages still follow its sliders), and show a readout of the difference between the two cascades' −3 dB frequencies.
3. Add a tolerance study that reads the second cascade's stage outputs: 200 Monte Carlo samples with each R ±5% and each C ±10% (uniform), drawn as a translucent min–max envelope behind that cascade's nominal curve, plus a histogram of the sampled −3 dB frequencies. A 'Resample' button draws a fresh set of samples.

## Pair 09

Images: `pair-09-left.png`, `pair-09-right.png`

Requests:
1. Build an interactive optical bench for a two-element imaging lens: a collimated input beam (diameter 2–20 mm, field angle 0–5°) passes through two thick spherical lenses (lens 1 of N-BK7, lens 2 of N-SF5; use the Sellmeier equations for their refractive indices) and focuses onto a detector plane. Trace real rays with exact Snell refraction at every spherical surface (not paraxial) at three wavelengths, 486.1, 587.6 and 656.3 nm, drawn in blue, green and red. Let me drag each lens along the optical axis, and drag a handle on each surface to change its radius of curvature. Show a live spot diagram at the detector plane for all three wavelengths, the polychromatic RMS spot radius in µm, and the paraxial effective focal length.
2. Add a plot of longitudinal chromatic focal shift (best-focus position vs wavelength from 450 to 700 nm), and an 'Optimize' button that adjusts lens 2's rear-surface radius and the detector position to minimize the polychromatic RMS spot radius. Show the RMS before and after.
3. Animate the field angle sweeping smoothly from −5° to +5° and back over 4 seconds, with a play/pause control, so I can watch the ray fan and the spot diagram change live.
4. Add a 3D view of the lens train — both lenses as solid glass elements, the detector, and a bundle of the traced rays as lines — kept in sync with the 2D bench as I drag things.
5. Add an editable prescription table (surface, radius, thickness to the next surface, glass) where I can type new values that stay in sync with the drag handles, and show the computed EFL and back focal length beside it.

Grey rectangles are masked areas; ignore them.
