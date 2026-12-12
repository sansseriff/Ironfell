# Scale & Continuous-Time Benchmark

Opt-in executable benchmark driving a live Iron page via `PageHost` and the `iron` SDK (`window.__iron.code.run`). Sweeps increasing counts of `std:clock`-animated generated 3D meshes (`ui.mesh3d`) and/or 2D marks (`ui.circle`), reporting only directly observed metrics:

- `req` / `obs`: requested count vs. observed generated items (`iron.scene3d` / `iron.sceneItems`)
- `dt_s`: observed `std:clock` seconds elapsed in the model during the sample window
- `raf_*`: observed browser `requestAnimationFrame` frame-delta count and `p50`/`p95`/`max` (ms)
- `eng_*`, `adv_p50`, `kw_p50`: observed engine CPU phase timings (`frame`, `advance`, `kernel_wait`, ms) from `window.__iron.timings(true)`
- `save_bytes`: observed UTF-8 byte size of `window.__iron.save()`

## Usage

```sh
# Against a running Vite server (e.g. port 5196):
bun run .claude/skills/run-iron/code-bench/scale/run-scale.ts \
  --url 'http://localhost:5196/Ironfell/?gfx=webgl2&new=empty&showcase=0' \
  --counts 10,50,150 --ms 1500

# 3D-only JSON output:
./.claude/skills/run-iron/code-bench/scale/run-scale.ts --mode 3d --counts 10,50,200 --json
```
