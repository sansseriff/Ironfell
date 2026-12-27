# Optical workbench

A thin lens on a 1 m optical rail, built entirely through the public `iron_run` SDK
(`src-ui/model/code-prompt.ts`): `tx.place` for the std parts, `tx.createCodeModel`, `tx.embed`
and one `tx.commit`. It uses only the SDK surface on `master`, not the `iron.help` /
`scene3d` / `raycast` additions still in flight.

What the person gets on one 1600 × 1000 page:

- **Controls** (left): sliders for lens position, screen position, focal length (quoted at
  587.6 nm, like a catalogue lens), clear aperture, object height, wavelength and the screen's
  circle of confusion. Four buttons: *Focus the screen*, *2f–2f (1:1)*, *Lens: near focus*,
  *Lens: far focus*. And a legend.
- **Ray diagram** (top right): the meridional ray diagram (a fan of rays from the object's
  tip, a fan from its foot, the three dashed principal rays, F/F′/2F marks, the image and the
  spot each fan makes on the screen). A banner gives the verdict and what to do about it, and
  a line of numbers follows. **Drag the lens or the screen** (the shape itself or its carrier
  on the rail): the drag moves the slider, with detents at the in-focus positions (the two
  Bessel lens positions and 2f for the lens, best focus for the screen).
- **3D bench** (bottom left, an embedded 3D composition, orbitable): the rail, carriers, lamp
  house, an N-BK7 glass lens, the screen card, the two ray cones, the image the card catches
  (thin and solid when sharp, thick and faint when blurred) and a green sphere at best focus.
  It is true to scale: no height exaggeration.
- **Through-focus plot** (bottom right): spot diameter against screen position on a log
  axis, with the Airy floor, the "sharp" threshold, best focus and a cursor at the screen.
- **Readouts**: spot on the screen (the headline, read against the sharp threshold), focus
  error, depth of focus, image distance, magnification and working f-number.

Everything reads one analysis model, so all the views agree and every change is one undo step:
a slider drag, a carrier drag or a button.

```
sliders ──► optics (code model: maths, diagnostics, actions) ──► ray diagram (2D code model)
   ▲                 │                                         ├► bench 3d (3D code model, embedded)
   │                 │                                         ├► std:plot + plot_line/axis/legend
   │                 └─ actions: set { screen | lens }         └► std:readout × 6
   └──────── diagram carriers: drag ui.input('lens' | 'screen'), inverted onto the slider level
```

## Files

| File | What |
|---|---|
| `optics.ts` | The physics as plain JS source (`OPTICS_LIB`): N-BK7 Sellmeier, thin-lens law, ray trace, blur, Airy, depth of focus and field, Bessel positions, and `analyse()`, which gives every diagnostic. `loadOptics()` evaluates the same text for tests. |
| `models.ts` | The three code-model sources (`optics`, `ray diagram`, `bench 3d`), each `OPTICS_LIB` plus its body, and the shared colours, layout, slider specs, actions and legend. |
| `build.ts` | `buildScript()`, `updateScript()` and `checkScript()`: iron_run scripts generated from the above. |
| `run.ts` | Runs a script in a live Iron (headless Chrome via `code-bench/page-host.ts`, or an already running page-host), then checks the result and takes a screenshot. |
| `workbench.test.ts` | Offline tests (below). |

## Usage

Tests (no browser, about 0.1 s). Bun skips dot-directories when it searches for tests, so
give the path:

```sh
bun test ./.claude/skills/run-iron/examples/optical-workbench/workbench.test.ts
```

Live (needs Vite on :5173; see the run-iron skill for serving). Run from this folder:

```sh
bun run.ts                                   # build in a fresh document (?new=empty), check, screenshot /tmp/optical-workbench.png
bun run.ts --host http://localhost:5199      # into a page-host that is already running instead
bun run.ts --update                          # after editing models.ts: replace the sources, keep sliders and drags
bun run.ts --check                           # models' status, slider values and the verdict
bun run.ts --print > /tmp/build.js           # the script, to paste into iron_run or __iron.code.run
```

`run.ts` waits for the document to open, then calls `ironStudy(1600, 1000)` so the viewer
is exactly the page's size and shots show the viewer alone. The build goes on the empty 2D
page named `main` (else any empty 2D page, else a new one); `--page new|<id>` overrides that.
`index()` does not say which page is shown, and code models on hidden pages do not run, so a
page the viewer isn't showing builds fine but draws nothing. Building twice is refused; use
`--update`.

## Diagnostics

`optics` data (also `iron.get(id).data`) carries, besides the drawing geometry:

- `level` (`ok` | `adjust` | `error`), `status` and `advice`: in focus, or how far to move the
  screen and which way, or why there is no image on the screen. There are four ways to have
  none: the object is inside f (a virtual image), the object is at f (image at infinity), the
  image is past the rail's end, or the screen is not past the lens.
- `v_mm`, `m`, `image_h_mm`, `best_screen_mm`, `focus_error_mm`, `N`, `N_working`.
- `spot_um` = hypot(geometric defocus blur, Airy diameter); `airy_um`; `threshold_um`.
- `dof_mm`: the screen's ± tolerance around best focus. `dof_objects_mm`: object distances
  that are sharp on the screen where it is.
- `bessel_mm`: the two lens positions that focus the current object–screen separation
  (none below 4f). `min_separation_mm` = 4f.
- `f_mm`, `chromatic_shift_mm`: the focal length at the chosen wavelength.
- `paraxial` / `marginal_deg` and `notes`: warnings for fast cones and diffraction-limited settings.
- `curve`: the through-focus columns `z`, `blur_um` and `airy_um` (121 samples).

Fields with no meaning for the setting are `null`, for example `best_screen_mm` for a
virtual image.

## Physics and assumptions

- Gaussian (paraxial) optics with a thin lens in air: 1/u + 1/v = 1/f, m = −v/u, real-is-positive.
  Lens thickness and principal-plane separation are ignored. For a 100 mm biconvex singlet
  about 3 mm thick, that puts the absolute positions roughly 1 mm out.
- The lens is an N-BK7 singlet. Its focal length scales with (n(λ) − 1) from the 587.56 nm
  value, using SCHOTT's Sellmeier coefficients. That gives n_d 1.5168, V_d 64.17, and a
  longitudinal colour of about f/V (1.6 mm at f = 100).
- The aperture stop is the lens rim (the clear aperture slider). There is no other vignetting.
- Blur is the geometric defocus disc D·|1 − s/v| added in quadrature to the Airy disc
  2.44 λ v/D. This is the usual engineering approximation, not a wave-optics PSF.
- The screen counts as sharp when the blur is at most max(circle of confusion, √2 × Airy). So
  the depth of focus never falls below about ±2.44 λN², close to Rayleigh's quarter-wave
  criterion.
- The ray diagram exaggerates heights ×3.8, as its subtitle says; at true scale a 25 mm lens
  on a 1 m rail would be 27 px tall. The 3D bench is true to scale.
- There is no spherical aberration or coma. Above a 0.1 rad marginal-ray angle (about f/5) the
  diagram warns that a real singlet's aberrations will exceed the paraxial blur.

## What the tests cover

- Textbook optics: the lens law, Newton's x·x′ = f², Bessel's conjugates (u₁u₂ = Lf, none
  below 4f), and every aperture ray meeting at the image. The geometric blur matches the ray
  fan's spread, the N-BK7 indices and Abbe number match the catalogue, the Airy diameter is
  2.44 λN, and the depth of focus and depth of field land exactly on their thresholds.
- The models are compiled and wired as Iron does (`src-ui/model/live.ts`), which checks for
  unique keys, finite numbers and drag targets that name real inputs. `live-check.ts` moves
  every input and compares with a model set up afresh, so nothing stands still by mistake. This covers 22 settings: every
  slider at both ends, each failure case and each action's result. Each model runs in under 50 ms.
- Using Iron's computed bounds, the diagram stays inside its panel and the rays stay in the
  field.
- The buttons: *Focus the screen* reaches `ok`, both Bessel positions focus, 2f–2f gives
  m = −1, and each one is a no-op when it can't apply.
- The drags drive `lens` and `screen` with the sliders' bounds and the focus detents. The spot
  shrinks to a point at focus, and the 3D rays land where the 2D trace says.
- The build script is dry-run against a recording stand-in for `iron`. It makes one commit,
  picks the `main` page, carries exactly the tested sources, wires each plot column and readout
  field to data that exists, and refuses to build twice. The update and check scripts are
  covered too.

## Live checks (not covered offline)

- The carrier drags depend on Iron inverting the drag onto the slider's level. A drag through
  `ui.input('lens')`, on an input wired to `slider.out('value')` (= level × unit, with unit 1),
  inverts that way (`handle.rs`, `Handle::Linear`).
- `std:plot_axis`'s `at` and `std:readout`'s `reference` are bound to model outputs. A `null`
  (no best focus) should hide the axis line.
- The 3D composition's model runs only while the embed shows it.
