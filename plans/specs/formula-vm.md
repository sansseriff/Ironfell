# Formula VM and Compiled Rust Floor

**Status:** Built and verified 2026-12-02 (Phases 1–4 done).
**Owner:** `src/iron_document/src/` (`vm.rs`, `expr.rs`, `value.rs`, `list.rs`, `series.rs`, `graph.rs`).
**Background:** The 2026-12-01 vias/polyimide chat (`vias-chat.ts`) surfaced an ~83 ms edit cost in a single clearance-search binding (`#6e`, 28 ms natively vs. 0.11 ms in direct Rust — ~250× interpreter overhead). Replacing tree-walking evaluation with a compact register bytecode VM and raising the compiled Rust floor keeps parametric geometry and scientific formulas synchronous, glitch-free, unit-checked, and deterministic across WebAssembly and native without introducing a second scripting engine.

---

## 0. The floor's scope (bitter-lesson `BL-7`, 2026-12-09)

The VM stays; what it is for narrowed. Since the bitter-lesson crusade
([`bitter-lesson/README.md`](../bitter-lesson/README.md)), a formula is the right tool
only when:
- a person's drag must reverse through it (handle inversion);
- it must follow the cursor in the same frame;
- it is wiring (`= #m.value.minClearance`), a theme token, an animation curve or a
  machine pose.

Anything that is an algorithm is code (a code model, or a component kernel): loops,
searches, fits, layout, scales, ticks, path generation, statistics, colormaps, solvers.
**Never add a floor function whose job is to avoid code.** §2.3's additions predate
the rule; most were added so a demo could stay in XML.

**Audit of `expr.rs`'s function list** (uses counted in `std/*.xml` and the gallery,
`src/document_bridge/gallery/*.xml`):

| Verdict | Functions | Uses |
|---|---|---|
| **Keep: arithmetic, units, wiring** | `abs` `floor` `ceil` `round` `min` `max` `clamp` `lerp` `scale` `sin` `cos` `tan` `asin` `acos` `atan` `atan2` `sqrt` `pow` `hypot` `log10` `ln` `exp` `sinc` `sig` `isnan` `kind` `iferror` `deref` `where` `get` `record` `list` `merge` `concat` `len` `at` `first` `last` `fmt` `sci` `str` `unit_of` `in_unit` | everywhere |
| **Keep: theme, animation** | `rgb` `hsl` `mix` `ease` | everywhere |
| **Keep while a shell needs it in the same frame** | `range` `series` `sample` (`std:plot` samples a function over three views' width so a pan shows curve at once), `interp` (its cursor read-out), `map` `filter` `flat_map` (its auto range over every series, mark and line, which its out ports need without the kernel) | `std:plot` |
| **Algorithm: path generation** | `points` `polygon` `bezier` `along` `along_band` `grid` `dist_seg` `path_len` `path_at` `path_tangent` | `bezier` `along` `along_band`: `std:signal_fiber`; `points` `polygon`: interference, fourier, kepler, oscillator; the rest none |
| **Algorithm: colormap** | `spectrum` | blackbody, interference (43) |
| **Algorithm: statistics, numeric kernels** | `sum` `mean` `cumsum` `diff` `dot` `integrate` `window` `blur` `step` | `sum` (7), `step` (4) in the gallery; the rest none |
| **Algorithm: searches, solvers** | `minimize` `maximize` `solve_root` `argmin` `argmax` `min_by` `max_by` `find` `sort_by` `unique` | none |
| **Algorithm: loops written as formulas** | `fold` `any` `all` `zip` `enumerate` `slice` `reverse` `fill` `flatten` | none |

The algorithm rows are Plan 2's deletion list
([`plan-1.md`](../bitter-lesson/plan-1.md) §5, item 11): the unused ones go outright,
and the gallery documents and `std:signal_fiber` that use the rest become code models
or kernels first. Other machinery that exists to avoid code is listed there too.

## 1. Design Decisions

### 1.1 Register bytecode VM (not Rust closures, not embedded JS)

- **Why bytecode over `Box<dyn Fn>` closures:**
  - Iron's formula syntax is dynamically typed (`s.vx`, `o.x`, `y`, `#id.let.value` have no static types at parse time), so static unboxed-`f64` closures cannot fire on hot lambdas over records.
  - On `wasm32-unknown-unknown`, closure trees incur `call_indirect` + heap fragmentation per AST node, grow the WASM bundle, and consume native/WASM call stack depth (risking stack overflow in `dev-opt` before `MAX_DEPTH = 64`).
  - `Value::Fn(Arc<Closure>)` requires `PartialEq` (reactive equality cutoff), `Debug`, `Display`, and `params.len()`.
  - A flat register VM (`Box<[Op]>`) runs in a single `br_table` loop, uses bounded Rust stack depth (capped by `MAX_DEPTH = 64`), borrows `Value` registers in place (zero `Arc` refcount churn on `o.x` / `s.vx`), passes `&regs[base..base+argc]` slices directly to builtins with zero `Vec` allocation, and caches lazily per `BoundNode` via `EvalCache` (`OnceLock<Arc<Program>>`; resting pages under `EN-8c` pay 0 compile time and `scratch()` under `EN-18b` bumps one `Arc`).
- **Why no embedded JS runtime:**
  - `model-interop.md` §3 explicitly avoids embedding JS in native Rust and loading-time code execution; `query.rs` already owns genuinely heavy (> ~10 ms), stateful, or library-backed async computation.
  - Sub-5 ms parametric searches (`#6e`) belong inside the synchronous DAG so drags stay glitch-free, units stay checked, and headless Rust tests / SVG export work without a JS host.

### 1.2 `Expr` stays the canonical AST

`Expr` remains unchanged for `Display`, `Serialize`, `deps()`, `tokens()`, `map_refs()`, `replace_refs()`, `handle::linear()`, and future wire-chip projection (`wires-and-formulas.md`). Bytecode is a lazily compiled execution sidecar (`vm::Program`), and the old tree-walking `eval_in` / `close` / `TokenScope` / `BUDGET` paths are deleted in the same change.

---

## 2. Architecture

### 2.1 Compact `Value::Record` (`value.rs`)

Replace `Record { kind: &'static str, fields: Arc<BTreeMap<&'static str, Value>> }` with:

```rust
pub struct RecordShape {
    kind: &'static str,           // accessed via kind()
    keys: Box<[&'static str]>,    // sorted canonical order, all sym::intern'd, accessed via keys()
}

// Inside Value (payload = 24 bytes: 8 + 16, keeping size_of::<Value>() == 32):
Record { shape: Arc<RecordShape>, vals: Arc<[Value]> }
```

- Pre-interned `Arc<RecordShape>` is built once at compile time for every `record(k1: e1, …)` expression (and shared statically for `enumerate`, `grid`, `minimize`, `path_at`).
- Construction allocates **once** (`Arc<[Value]>`) with **zero** `sym::intern` mutex locks and zero `BTreeMap` nodes.
- Field lookup (`GetField`) compares interned `&'static str` pointers (`std::ptr::eq`), scanning a contiguous slice in L1 cache.
- Equality short-circuits on `Arc::ptr_eq(&a.shape, &b.shape)` and compares `a.vals == b.vals`.

### 2.2 Register Bytecode VM (`vm.rs`)

- **`Program`:** `funcs: Box<[FuncProto]>`, `consts: Box<[Value]>`, `leaves: Box<[Leaf]>`, `tokens: Box<[Box<str>]>`, `shapes: Box<[(Arc<RecordShape>, Box<[u16]>)]>`, `unknowns: Box<[Box<str>]>`, `lambda_sources: Box<[Expr]>` (for `Closure::fmt` only).
- **Opcodes (~20 variants):**
  - Loads/moves: `LoadConst`, `LoadLeaf`, `LoadToken`, `LoadCap`, `Move`
  - Unary/binary: `Neg`, `Not`, `Bin` (inline `(Number, Number)` fast path before `binary_slow`)
  - Records/closures: `GetField` (borrows `&regs[src]`), `MakeRecord`, `MakeClosure` (eagerly captures outer `Leaf`, `Token`, and free `Var` values into `Arc<[Value]>` so unresolved refs fail at lambda creation, matching existing semantics)
  - Control flow: `Jump`, `JumpIfFalse`, `Return`
  - Calls: `CallMath1`, `CallMath2` (inline `f64` fast paths), `CallBuiltin { func: FuncId, dst, base, argc }` (direct enum dispatch, zero `Vec` arg alloc), `Apply`, `UnknownFunc` (preserves parse-ok / eval-error for unknown names)
- **`Vm` state:** reusable `regs: Vec<Value>`, `work: u64`, `depth: u32`, `&dyn Fn(Leaf) -> Option<Value>`, `Option<&BTreeMap<String, Leaf>>`. Eliminates `BUDGET` and `TOKENS` `thread_local!`s and `BTreeMap::clone()` on every `graph.rs` evaluation.
- **Direct VM re-entry:** higher-order floor functions (`map`, `filter`, `flat_map`, `fold`, `min_by`, `max_by`, `argmin`, `argmax`, `any`, `all`, `find`, `sort_by`, `sample`, `minimize`, `maximize`, `solve_root`) take `&mut Vm` and invoke closures on the existing register stack via `vm.call_closure_1` / `vm.call_closure_2`.

### 2.3 Curated Rust Floor Additions

| Family | Functions | Motivation in repo |
|---|---|---|
| **List & record combinators** | `min(xs)` / `max(xs)` over lists, `min_by`, `max_by`, `argmin`, `argmax`, `any`, `all`, `find`, `fold`, `flat_map`, `flatten`, `slice`, `reverse`, `merge` | Eliminates `first(sort_by(...))` and 9-field manual record copies in `vias-chat` `#6e`; replaces 1,200/frame shift lambdas in `lorenz.xml`. |
| **Series / numeric kernels** | `fill`, `cumsum`, `diff`, `dot`, `integrate`, direct-`f64` `series::broadcast` | Eliminates O(N²) masked phasor sums in `fourier.xml`, `range(0, 0, 400)` in `lorenz.xml`, and 1,600+ per-element `Vec` allocations in `wavepacket.xml`. |
| **1D numerical solvers** | `minimize(f, lo, hi[, n])`, `maximize(f, lo, hi[, n])`, `solve_root(f, lo, hi)` | Replaces 181-point brute-force search in `#6e` with ~20–59 VM evaluations (`n`-point coarse scan, default 17, plus normalized golden-section refinement) and solves implicit physics equations (Kepler, Snell, equilibria) synchronously. |
| **Geometry & patterns** | `grid(cols, rows, dx, dy, stagger?)`, `dist_seg(px, py, x0, y0, x1, y1)`, `path_len(geo)`, `path_at(geo, t)`, `path_tangent(geo, t)` | Replaces hex-lattice modulo filter in `vias-chat` `#5` (`AF-25`) and leverages `kurbo` already in `iron_document`. |

---

## 3. Phased Implementation Plan

1. **Phase 1 — Data & kernel fixes (`value.rs`, `list.rs`, `series.rs`, `expr.rs`):**
   - `Value::Record { shape: Arc<RecordShape>, vals: Arc<[Value]> }` (keep `size_of::<Value>() <= 32`).
   - Borrowed `ListView<'a>` in `list.rs` (remove `Value::elements()` cloning in hot combinators).
   - Stack-allocated fixed-arity unpacking in `floor::call_scalar` + direct `f64` kernels in `series::broadcast`.
2. **Phase 2 — Register bytecode VM & lazy cache (`vm.rs`, `expr.rs`, `graph.rs`, `port.rs`):**
   - Implement compiler (`Expr` → `Program`), `Vm`, `FuncId`, and data-only `Closure`.
   - Delete `Expr::eval_in`, `Expr::close`, `TokenScope`, `TOKENS`, `BUDGET`, and string-dispatched `floor::call`.
   - Cache `OnceLock<Arc<Program>>` on `BoundNode` in `graph.rs` and compile equation expressions once per solve in `port.rs`.
3. **Phase 3 — Curated VM-integrated floor additions (`list.rs`, `series.rs`, `vm.rs`, `manifest.ts`):**
   - Implement the 4 floor families above with full unit/dimension checking and `vm.charge(...)` budgeting.
   - Update `src-ui/model/manifest.ts` prompt docs concisely.
4. **Phase 4 — Benchmarks, verification & records:**
   - Benchmark `#6e` (original and `min_by`/`maximize`), `lorenz` shift, `fourier` phasor chain, `wavepacket` broadcast, and `instance_cost::memory_per_meter`.
   - Run full Rust suites (`iron_document`, `ironfell --lib --features native`), `bun test`, and `run-iron` smoke.
   - Record measured numbers here and in `plans/roadmap.md`.

---

## 4. Done (2026-12-02)

All four phases landed in `src/iron_document/src/` (`vm.rs`, `value.rs`, `expr.rs`, `list.rs`, `series.rs`, `graph.rs`, `port.rs`) and `src-ui/model/manifest.ts`:

- **Compact records & borrowed lists:** `Value::Record { shape: Arc<RecordShape>, vals: Arc<[Value]> }` keeps `size_of::<Value>() <= 32`, constructs records from compile-time pre-interned shapes with zero mutex locks and one allocation, and reads fields by interned pointer equality. `list.rs` borrows via `ListView<'a>` instead of cloning whole lists.
- **Direct `f64` kernels:** `floor::call_id` unpacks fixed-arity arguments on the stack (deleting `args_of`'s per-call `Vec`), and `series::broadcast_counted` runs tight `f64` loops (1 allocation instead of 2 per element).
- **Register bytecode VM:** `vm.rs` compiles `Expr` to flat `Program` bytecode (with checked `u16`/`u32` limits) featuring `GetField`/`GetCapField`, `MakeRecord`, `MakeClosure` (value-only captures, strictly closed `deref`, exact structural `Closure::eq`), `CallCap`, `CallMath1`/`CallMath2` inline `f64` fast paths, and pre-resolved `FuncId` dispatch. `Expr::eval_in`, `Expr::close`, `TokenScope`, `TOKENS`, and `BUDGET` are deleted. `BoundNode` uses `EvalCache` (direct fast path for trivial `Ref`/`Lit`/`Const`/`Token` bindings; caches bytecode on third evaluation or lambda-bearing formulas).
- **VM-integrated Rust floor additions:** `min`/`max` over lists, `min_by`, `max_by`, `argmin`, `argmax`, `any`, `all`, `find`, `fold`, `flat_map`, `flatten`, `slice`, `reverse`, `merge`; `fill`, `cumsum`, `diff`, `dot`, `integrate`; 1D solvers `minimize`, `maximize`, `solve_root`; geometry/patterns `grid`, `dist_seg`, `path_len`, `path_at` (scalar or vectorized over a series), `path_tangent` (scalar or vectorized over a series), backed by a boxed lazy `OnceLock<Box<ArcLenTable>>` inside `Geometry`'s boxed `OnceLock<Box<Outlines>>` cache (`size_of::<Geometry>()` drops from 80 B to **40 B**; O(1) `path_len`, O(log S) `path_at`/`path_tangent`, zero arc-length heap cost on unused paths).

### Measured results (Apple Silicon)

- **Vias `#6e` clearance solver (`tests/vm.rs`, `--release`, warm, 174k work — ~1.5× `vias-chat`'s obstacle count):**
  - Unmodified `sort_by` + 181 samples: **6.96 ms** (~4.5 ms at `vias-chat`'s obstacle count vs. 28 ms native baseline)
  - `min_by` + `merge` (181 samples, exact parity): **6.21 ms**
  - `maximize` + `min_by` + `merge`: **2.00 ms** (~1.3 ms at `vias-chat`'s scale, >20× faster than baseline)
- **`plot_perf` (`--release`):** pan values-only 0.047 ms p50, zoom values-only 0.160 ms p50.
- **`memory_per_meter` (`--release`):** 43.0 KiB/meter total (down from 47.1 KiB before `EvalCache`); `memory_by_part` shows **38.4 KiB/meter** in the store (`graph: bound nodes` = 2.8 KiB/meter vs. 2.5 KiB/meter in `EN-18b`, i.e., **+0.3 KiB/meter** from `EvalCache`), with the remaining ~4.6 KiB in `id.rs`'s interned paths.
- **Browser (`dev-opt`, WebGPU, 1680×1000@2, `vias-chat.ts`):** all 57 steps replay in 2.8 s (97/97 elements, 0 missing/extra), signal via drag 60.0 fps (p95 6.51 ms), pan 60.1 fps (p95 5.23 ms).
- **Suites:** `iron_document` 99/99 lib + 591/591 integration (incl. 12 `vm::` tests), `ironfell --lib --features native` 21/21, `bun test` 117/117, browser `smoke.txt` 6/6 assertions (no page errors).

