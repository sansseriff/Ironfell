# Agent instructions

## Engine ownership

Develop the shared web and native editor in [engine](engine/README.md),
package `iron_engine`. Keep Bevy and Vello out of its shipped dependency
tree. [src-native](src-native/README.md) hosts the editor on macOS.
Use [core](core) for shared document,
spatial and drawing code. Name the engine in every rendering result. The
[rendering roadmap](plans/rendering/implementation/production-roadmap.md)
records the mandatory research review before Milestone C.

Two web builds: `bun run dev` / `bun run wasm` compile quickly and are the default;
`bun run dev:small` / `bun run wasm:small` take ~2 minutes for a smaller download that
also runs slightly faster, and `bun run build` ships that one
([details](engine/README.md#fast-and-small-builds)).

## Start here

Read [the plans index](plans/README.md) first. The
[Iron product plan](plans/bitter-lesson/mission.md) owns the product queue.
The index points to implementation references and historical records.

Read [the standing Iron mission](plans/bitter-lesson/mission.md) before work and
after each handoff or context reset. For this rework, use its execution queue,
record evidence and the next unmet check at every milestone, commit and push
verified increments, then continue unblocked work. A subtask is not the goal.

- Every document mutation is an op in a transaction through `iron_document`.
- Run the run-iron smoke script before committing behaviour changes, and keep its
  expected output in `.claude/skills/run-iron/SKILL.md` current.
- Record completed work in `plans/roadmap.md`'s Status table and the owning plan.
- End commit messages with the `Co-Authored-By` line the session gives you. Git
  workflow (branches, pushing, PRs) is under "Branches, pushing and merging" below.
- Rust builds and Rust test runs (`build.sh`, `cargo build`, `cargo test`, native
  builds), cold or warm, need no check-in: run them, unless the user's first message
  in the task asks you to confirm first. Check in before any other step that takes
  over a minute (the full smoke, `gestures.txt`, latency measurements): say which
  step and its estimate. Typical times are in the run-iron skill's "Typical
  durations" table (marked ⏱); add or correct a row when a step's time is new or off.
- **Scope-creep & net-LOC circuit breaker:** Whenever a refactor or architecture
  change meant to simplify the codebase exceeds **+1,500 net lines** without having
  deleted the old mechanism it replaces — or starts growing parallel state layers,
  forcing ephemeral previews/solver state/continuous time into one storage substrate,
  or adding hardening passes of 1,000+ lines — **stop immediately and check in with
  the user** before writing more code (see
  `plans/notes/postmortem-universal-patch-algebra.md`). Bitter-lesson crusade plans
  (`BL-*`, below) are the exception: they rewrite and delete on purpose, so each item
  carries its own net-line budget and deletes what it replaces in the same change.
  Check in when an item exceeds its budget, or when it adds a parallel mechanism
  without deleting the old one.

## The bitter-lesson crusade

Iron is being reworked so it stops competing with the model on what the model does
well, and owns what the model on its own keeps failing at. That means identity, undo,
overrides, reversible drags, typed ports, contexts, linked views and a growing
library. Algorithms move into code (JS code models and component kernels). Follow the
[product plan](plans/bitter-lesson/mission.md) for execution and acceptance checks.
The [original thesis and experiments](plans/bitter-lesson/README.md) are historical.

- **Formula or code.** Use a formula only when a person's drag must reverse through
  it, when it must follow the cursor in the same frame, or when it is wiring, a theme
  token, an animation curve or a machine pose. Anything that is an algorithm is code:
  loops, searches, fits, layout, scales, ticks, path generation, statistics and
  solvers.
- **Never add** a floor function or XML machinery whose job is to avoid code. When
  you find one, list it for the next crusade plan.
- **A component's interface stays ports, contexts and slots** (typed document data),
  whatever implements it. Code is how a component is implemented, never how it is
  used.

## Breaking changes are welcome

Iron has no users or saved files to protect, so never write code to stay backwards
compatible. When a file format, op, API, facet or name changes, change every caller
and delete the old path in the same change.

- **No migrations.** A file format change bumps `serial::SCHEMA`, and older files stop
  loading (`serial.rs`; scopes.md D4). Don't write readers, upgraders or fallbacks for
  old schemas, old clipboard fragments, old OPFS scopes or old local storage.
- **No compatibility shims:** no deprecated aliases, `#[serde(alias)]` for old names,
  "legacy" branches, or optional fields that exist only so old data still parses.
- **Prefer the clean design** over the one that avoids a schema bump. Plans that say
  older files "load unchanged" describe what happened, not a requirement.
- If you find code that exists only for backwards compatibility, delete it.

## Council review

The `council` skill (from tstack) runs when the user says "council". This setup has
two providers, Anthropic and OpenAI, so do not require a third provider and do not
report a missing one. Council members: the latest Claude Opus and the latest GPT Sol,
both at high reasoning effort. Resolve the exact models with `orchestrator_capabilities`
and start each one with `delegate_task`. If either member is unavailable, report it
instead of substituting.

## Svelte frontend: components and icons

These rules apply to every agent (Claude, Codex, or otherwise) adding or changing
UI in `src-ui/`, including new panels such as the Document panel.

- **Use Bits UI or Melt UI primitives, not ad hoc controls.** `bits-ui` is already
  installed and is the default here; prefer it and the existing wrappers in
  `src-ui/lib/ui/`. Use Melt UI where an established project pattern calls for it;
  do not add a second component library just to implement a control.
- **Never ship unstyled, browser-default buttons or form controls.** Bits UI and
  Melt UI supply behavior, not the finished appearance: apply Iron's existing
  styling from `src-ui/ui.css` and theme tokens from `src-ui/app.css`. Match nearby
  controls' sizing, spacing, borders, hover/focus/disabled states, and light/dark
  themes. A plain semantic `<button>` is fine for a simple action when styled to
  match an existing Iron button; an unstyled `<button>` is not.
- **Read a working example before building UI.** Start with
  `src-ui/lib/ui/Select.svelte` (shared select),
  `src-ui/views/html/CompositionSettings.svelte` (menu and icon trigger),
  `src-ui/lib/ConvertDialog.svelte` (dialog and action buttons), and
  `src-ui/views/html/TimelineTransport.svelte` (styled toolbar buttons).
  Reuse the matching component/pattern rather than inventing a new look.
- **Use Lucide icons by default**, via the installed `@lucide/svelte` package.
  Match nearby icon sizes and stroke widths; do not substitute emoji, Unicode
  glyphs, another icon library, or hand-drawn SVG when Lucide has a suitable
  icon. Give icon-only controls an accessible name (`aria-label`) and a
  tooltip/title where appropriate.
- **Import each icon from its own path, and only that way:**

  ```ts
  import Plus from "@lucide/svelte/icons/plus";               // yes
  import ChevronDown from "@lucide/svelte/icons/chevron-down"; // yes: the kebab-case name from lucide.dev
  import { Plus } from "@lucide/svelte";                       // no
  import { Plus } from "@lucide/svelte/icons";                 // no
  import { Plus } from "lucide-svelte";                        // no: the old package
  ```

  `@lucide/svelte` and `@lucide/svelte/icons` both resolve to the package's
  barrel, which re-exports all ~1,900 icons. Tree-shaking trims that from a
  production build, but the Vite dev server loads and transforms the whole
  library for every page that imports from it. `@lucide/svelte/icons/<name>`
  resolves to one file. Check that a name exists with
  `ls node_modules/@lucide/svelte/dist/icons/<name>.svelte`. Never build an
  icon path at runtime (``import(`@lucide/svelte/icons/${name}`)``): to choose
  an icon dynamically, import the candidates and pass the component as a prop,
  as `src-ui/lib/ui/IconButton.svelte` takes `icon`. `vite.config.ts` excludes
  `@lucide/svelte` from `optimizeDeps`, so a newly used icon is served as is
  instead of making Vite re-optimise and reload the page; keep that.

- **Size Svelte UI in CSS px, and never scale it by `devicePixelRatio`.** A 2D
  canvas view's zoom is CSS px per document px (the engine applies the pixel
  ratio itself, `ViewCamera::scale`), so DOM laid over or beside a canvas view
  (a hybrid view, such as the timeline's column) places itself at
  `document px × zoom` from what the engine serves, in CSS px. If you find
  yourself dividing by `devicePixelRatio` in Svelte, the engine call should
  answer in CSS px instead. Check such UI by screenshot at 2× as well as 1×
  (`SIZE=…@2`, the run-iron skill).

## Branches, pushing and merging

`origin/master` is the base for every new worktree, so keep it current and working.

- **Push whenever you commit,** whatever branch you are on. A pushed branch is the
  backup, and how the user and other agents see the work; a pushed `master` is
  what new worktrees start from. Never force-push `master`, or a branch you did not
  create.
- **In a worktree thread** (its own `t3/<task>` branch), open a PR to `master` when
  the task is done (`gh pr create`), unless the user says otherwise. Before that,
  rebase onto `origin/master` and re-run the checks your change touches (the
  run-iron smoke for behaviour changes).
- **Merge only when the user asks.** Merging the PR is what lets T3 delete the
  worktree ("Delete merged worktrees").
- **In a local thread** on `master`, commit there as before and push each commit.

## Worktrees

Do work in the currently checked-out branch. Only do work in a worktree if the user
requests one; don't ask.

**T3 Code creates and owns worktrees.** A worktree T3 creates is bound to its thread,
so T3's diff view, PR links and cleanup all work. A worktree an agent makes with
`git worktree add` is invisible to T3 and nothing ever cleans it up. So:

- **New work in a worktree:** the user starts a worktree thread in T3, or you start
  one with `t3_thread_launch` and `workspaceStrategy: { type: "worktree" }`.
- **Move this thread's work into a worktree:** `t3_worktree_handoff`.
- **Never** create one with `git worktree add` (except the pool, below), Claude Code's `EnterWorktree`, or
  `Agent` with `isolation: "worktree"`. The last two put it in `.claude/worktrees/`
  or a `/tmp` scratchpad.

T3 puts worktrees in the folder set under Settings → Worktrees → Worktree location
(default `~/.t3/worktrees/<project>/<name>`), branching from `origin/master`. On
creation it runs `t3.json`'s setup script, `scripts/setup-worktree.sh`: `bun install`
the gitignored `assets/` copied from the main checkout, and `target/` seeded from the
main checkout's build cache as APFS copy-on-write clones (its `dev-opt` outputs for
wasm, native and host build scripts; ~30 s, almost no disk until files change). It
builds nothing; run the build your task needs (run-iron skill). The first build
recompiles only the workspace's own crates, as long as the main checkout has built
that profile with the same flags; otherwise it is cold (see "Typical durations").

### Worktree pool

Five standing worktrees, `~/.t3/worktrees/iron/pool-1` … `pool-5`, are reused task
after task so their `target/` stays warm: a task in one recompiles only what changed
since that slot's last build. They are the one exception to "never `git worktree
add`" (`scripts/pool-create.sh` made them and re-creates any that are missing).
Worktrees not named `pool-N` are T3's and can be deleted as usual; never delete a
pool slot or its `target/`.

- **"Start work in an available worktree"** (or "in the pool"): run
  `zsh scripts/pool-claim.sh <task>` from any checkout. Under a lock, so two agents
  never take the same slot, it picks the first free slot, puts it on `t3/<task>` from
  the latest `origin/master`, and prints its path. Then start the thread there with
  `t3_thread_launch`, `workspaceStrategy: { type: "existing_worktree", worktreePath:
  <that path> }`, telling it the branch is already set up. If the claim says no slot
  is free, report that to the user (with its `pool-status.sh` table) instead of
  falling back to a T3 worktree; the user decides.
- **A named slot** ("do X in pool-2"): launch the thread there the same way; its
  first step, in the slot, is `zsh scripts/pool-start.sh <task>`. It refuses while
  the slot is in use (uncommitted changes, unpushed commits, an open PR).
- **Free** means nothing uncommitted and either idle (on its local parking branch,
  `pool-N`) or its PR merged or closed. `zsh scripts/pool-status.sh` lists each
  slot's branch, uncommitted files and PR state. A pushed branch with no PR yet is
  still in use.
- **A task abandoned without a merged PR:** `zsh scripts/pool-release.sh` in the slot
  returns it to idle (`--discard` drops unpushed work, so only when the user says).
- **Then as any worktree thread:** commit, push, open a PR to `master`, merge when
  the user asks. Nothing to clean up afterwards; once the PR is merged, the next
  claim takes the slot over.
- **T3's worktree cleanup** ("delete merged worktrees", inactive worktrees) must not
  remove the slots: keep those settings off, or check that they leave `pool-N` alone.

### Disk cleanup

Cargo never deletes old hashed artifacts, so `target/` only grows (the main checkout
reached 448 GB, and each worktree starts as a clone of it that diverges as it builds).
`scripts/clean-disk.sh` runs `cargo sweep --time 7` on the main checkout and each pool
slot (files unused for 7 days; `CLEAN_DAYS` changes it, `--dry-run` previews), skips
while cargo or rustc is running, and lists T3 worktrees that look finished. It only
removes stale files, never a slot or its `target/`. `scripts/install-clean-schedule.sh`
runs it weekly (Sunday 03:00) from launchd, logging to
`~/Library/Logs/iron-clean-disk.log`; `--remove` uninstalls it. `du` overstates
worktrees because it counts cloned blocks once per copy; trust `df` instead.

The sweep is the backstop. The cause was macOS's default `split-debuginfo =
"unpacked"`, which keeps every incremental build's `.rcgu.o` files (about 0.16 GB per
edit of `iron_document`, never freed; 394 GB of the main `target/`). So native builds
pack their debuginfo (`.cargo/config.toml`, rustflag on `aarch64-apple-darwin`; it
must not go in `[profile.dev]` because wasm32 rejects `packed`), and `[profile.dev]`
uses `debug = "line-tables-only"`: a cold `iron_document` test build is 2.5 GB instead
of 3.7 GB and stays flat across edits. Backtraces keep line numbers; a debugger can't
show locals until you set `debug = true`. Don't add `debug = 0` for dependencies: it
saved only 6% more.

### Cleaning up

Each worktree carries its own `target/` and `node_modules/`, which together have
measured over 13 GB. T3's cleanup settings remove worktrees whose PR merged, whose
thread was deleted, or that went inactive; it keeps any with local changes. To remove
one by hand:

```sh
git worktree list                     # what exists
git worktree remove <path>            # --force if only ignored build artifacts remain
git worktree prune                    # clears bookkeeping if a directory vanished on its own
```

A branch checked out in a worktree cannot be checked out in the main repo — that is the
cause of "already used by worktree" errors. Remove the worktree to free the branch.

Before deleting a branch whose worktree you removed, confirm its commits are reachable
from `master` (`git merge-base --is-ancestor <tip> master`), or that the branch is
pushed. Then the commits survive deletion and only the name is lost.
