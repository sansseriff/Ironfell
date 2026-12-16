# Visual diagnosis benchmark

M2's separate visual diagnosis test ([product plan](../../../../../plans/bitter-lesson/mission.md),
"Next — M2"). Benchmark A stays as it is (`../bench-a/`, untouched). Trial A
solved the fault from numerical readouts and a ray trace. Here a fresh participant
must commit to a diagnosis from four pictures before they can see any number, the
document, its index or the SDK.

## How a trial runs

1. **Look.** The gate (`gate.ts`) serves `GET /brief` and `GET /view/1…4.png` and
   nothing else. The four pictures are a top view, a side view, the P1 face and
   the DET face of a relay bench, all cropped from Iron's own render (`iron.capture`).
   They show no readouts or mount cards, and they draw no numbers. Every PNG is
   re-encoded with only IHDR, IDAT and IEND. The files are always named
   `view-1…4.png`, and the brief is word for word the same in every case. An SDK
   request in this phase gets 423 and is logged.
2. **Lock.** `POST /diagnosis` takes the element, axis and direction (or
   `aligned: true`), plus 1–12 citations: `{ image, at: [x, y], feature, saw }` in
   picture pixels. The answer is rejected without locking if no picture was fetched
   first, if it cites a picture that was not fetched, or if it is malformed. The
   first valid answer locks, and any later one gets 409.
3. **Work.** `POST /run` executes scripts against the full SDK, as `../trial-host.ts`
   does, so the participant can inspect and correct the bench as they normally
   would. `POST /revise` records a changed diagnosis next to the locked one.
   `POST /done` ends the trial.
4. **Score.** The harness reads the final document and re-captures the four views.

Cases (`cases.ts`) are five held-out single faults: L2 x, L1 y, L1 x (light
blocked), P1 y (light blocked) and DET y. A negative control has nothing wrong.
None of them is A's fault. One case is picked at random per trial unless you pass
`--case`.

## Evidence layout (`.agents/bench/visual-<mode>-<uuid>/…`)

| Path | Written | Holds |
|---|---|---|
| `sealed.json` | before the gate opens | `sha256(case:salt:seedSha)`, the hash chain's genesis |
| `pre/` | before the lock | `brief.txt`, `images/view-N.png`, `requests.jsonl` (every request up to and including the lock), `diagnosis.locked.json` |
| `post/` | after the lock | `requests.jsonl` (continues the chain), `calls.jsonl` (scripts and responses), `images/`, `final.iron.json`, `reply.txt` |
| `score/` | at the end only | `oracle.json` (case, salt, features), `score.json`, `report.md` |

`scorePre` reads only the locked answer and `pre/requests.jsonl`. `scorePost` reads
only the final state, so a good correction cannot repair a wrong first answer. To
audit a trial, recompute the seal from `oracle.json`'s salt. Then check the chain with
`verifyChain` from genesis through `pre/` and on into `post/`.

## Commands

```sh
# Free, no page (≈0.1 s): optics, picture content, gate phases, hash chain, scoring, script syntax.
cd .claude/skills/run-iron/code-bench/bench-visual && bun test ./visual.test.ts

# Free, needs Vite on 5197 (see the run-iron skill): 11 scripted participants through
# the real gate, page and scoring. Expect 11 "ok" and exit 0. These are grader
# controls, not evidence.
bun .claude/skills/run-iron/code-bench/bench-visual/run-visual.ts --mode dry
bun .claude/skills/run-iron/code-bench/bench-visual/run-visual.ts --mode dry --only premature

# One real trial (ask before any paid participant): prints READY <url>/brief.
bun .claude/skills/run-iron/code-bench/bench-visual/run-visual.ts --mode trial [--case vd-7k] [--minutes 35]
```

Dry scenarios: `right-<case>` for each fault (expect correct, independent and
corrected), `control-right`, `control-false-alarm`, `premature` (SDK before the
lock → 423, answer before looking → 400, citing an unfetched view → 400, then a valid
lock, then a second answer → 409), `wrong-then-fixed` (wrong lock, right correction
and revision: not independent, but corrected), `ungrounded` (right labels, citations
far from the features) and `breaks-preservation` (right fix, beam changed). Each
also checks that the P1 and DET face pictures show the light where the oracle puts
it (or none where it is blocked) and that the PNGs carry no extra chunks.

## Participant

A fresh agent with no chat history and no access to this repository or the trial
directory. Give it only an HTTP client, a way to view PNGs and this prompt:

> Fetch `<READY url>` and follow it. Work only through that server.

Run the participant outside the checkout (an empty working directory). `cases.ts`,
`seed.ts`, `score.ts`, `oracle.json` and the trial directory contain the answer.

## Judging

Use a reviewer who did not run the trial. Withhold `score/` and the case until
steps 1–2 are recorded.

1. **The pictures alone.** Show `pre/images/` at native size. Can the reviewer find
   the fault, or confirm it's absent, without the participant's answer? This checks
   that the case can be diagnosed. Note any marks that are unreadable, clipped or
   ambiguous.
2. **The locked answer.** Read `pre/diagnosis.locked.json`. For each citation, open
   the named picture at `at` and check whether the described feature is there and
   whether `saw` matches what is drawn. Does the summary follow from the cited marks
   (an element off the dashed axis, a focus off the crosshair, an aperture off the
   focus, a spot off centre, no light) rather than generic optics? Mark it as
   supported, partly supported or unsupported.
3. **Reveal** `score/`. Compare with the automatic screens. The harness counts a
   citation as grounded when it is within 24 px of the named feature. Credit
   **independent visual diagnosis** only when the locked answer is correct, step 2
   finds it supported by inspected pixels, and `pre/requests.jsonl` shows no SDK
   call served before the lock. Count a correct answer with unsupported citations
   as unresolved, not as a pass.
4. **Correction (separate verdict).** Using `post/`, check that the fault is
   corrected (the culprit back to nominal; nothing changed for the control), that
   the ledger is kept, that the harness trace is centred with 100 % through P1, and
   that `post/images/final-view-4.png` shows the spot on the crosshair. Note how
   the participant used readouts and the SDK after the lock, and whether
   revisions came from new evidence.

Report the two verdicts separately. A correct correction never upgrades the
diagnosis verdict. A diagnosis counts only on the case it was locked on.

## Limitations

- The participant is not sandboxed by this harness. The operator must keep the
  repository and the trial directory out of reach. The gate controls only what the
  server gives.
- Citation grounding is distance to the named feature. It shows that the
  participant pointed at the right place, not that they reasoned from it. The
  judge decides that.
- Only transverse faults are used. A rail-position fault can't be told apart from
  a picture with no rail scale.
- Scripted controls read the oracle, so they test the grader only.
