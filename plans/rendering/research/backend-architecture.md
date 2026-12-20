# Backend architecture: Rive, ThorVG and wgpu compared with Iron

**Research note, 2026-12-19, branch `t3/retained-renderer-bench` at `d1cf6b9a`.**
It covers how the reference vector renderers split themselves across backends,
what WebGL2, WebGPU and native each give Iron, and the smallest route that runs
on all three. Sources are the references checkout
(`~/Documents/PROGRAM_LOCAL/iron-renderer-references`), `wgpu-types 30.0.2` from
the cargo registry, and this checkout. Nothing here was built or measured. Each
claim cites the code it was read from.

## 1. How each one is structured

| | Backend seam | How capabilities are found | Fill algorithm per tier |
|---|---|---|---|
| **Rive** | `RenderContextImpl` per API (`render_context_gl_impl.cpp`, `render_context_webgpu_impl.cpp`, plus d3d/metal/vulkan). One shared `RenderContext` builds flush batches above it. | Fills a `gpu::PlatformFeatures` struct (`gpu.hpp:148`) at startup. It probes extensions and limits, and keeps vendor denylists (Intel SSBO, Mali/PowerVR/Adreno image atomics, ANGLE-D3D11 texture arrays: `render_context_gl_impl.cpp` ~3880–4050). | `gpu::InterlockMode` (`gpu.hpp:1101`): `rasterOrdering` (pixel local storage), `atomics` (storage buffers in the fragment stage), `clockwise`, and `depthStencil` (MSAA plus stencil, the fallback that runs everywhere). One uber shader (`shaders/*.glsl`) is specialised by `ShaderFeatures` bits, and the mask depends on the interlock mode (`ShaderFeaturesMaskFor`, `gpu.hpp:1265`). |
| **ThorVG** | `RenderMethod` virtual interface (`tvgRender.h:685–720`: `prepare`, `renderShape`, `beginComposite`, `damage`, …), with sibling engines `cpu_engine`, `gpu_engine/gl` and `gpu_engine/wg`. Each engine has its own shaders, and the tessellator is shared (`gpu_engine/tvgGpuTessellator.cpp`). | Almost none. The GL and WG engines target the core feature set only. | One stencil-then-cover algorithm in both GPU engines: `WgRenderer::renderShape` tries `mSolidBatch`, then `mStencilBatch`, then a `WgPaintTask` (`tvgWgRenderer.cpp:361`). Pipelines use `Depth24PlusStencil8` (`tvgWgPipelines.cpp:70–166`). Composites and masks go to offscreen targets through `WgCompositor`. |
| **wgpu** | One API that lowers to Metal, Vulkan, DX12, GLES/WebGL2 or browser WebGPU. | `Limits` presets (`limits.rs:560` `downlevel_defaults`, `:644` `downlevel_webgl2_defaults`) plus `DownlevelFlags` and `Features`. The application asks for what it needs, or reads `adapter.limits()`. | None. The algorithm is the application's choice. |
| **Iron app** | Bevy 0.20 owns the device. Iron's retained vector renderer (`src/vector/mesh.rs`, `retained.rs`, `raster.rs`, `series.rs`) records wgpu passes inside it. The backend is chosen at **compile time** with exactly one of `webgpu` or `webgl2` (`Cargo.toml:48–66`, `compile_error!` in `src/lib.rs:10`). | Reads limits only where it allocates: `series.rs:124` (`max_buffer_size`), `series.rs:241` (`max_texture_dimension_2d`). The `raster.rs` page budget is a constant. | Stencil plus a coverage mesh (`mesh.rs:577` `Stencil8`, MSAA surfaces at `mesh.rs:581`) and one paint uber shader, `mesh.wgsl`. Paint kinds are selected by `paint.x` (solid, image, linear/radial/sweep gradients, blur, shadow, mask, soft-light). |
| **Iron standalone** (`benchmarks/render/coax3d/standalone`) | Raw `wgpu 30` with `features = ["std","webgpu","wgsl"]` (`standalone/Cargo.toml:16`), running in a worker on an `OffscreenCanvas` (`viewer.rs:215`). | `DeviceDescriptor::default()` (`viewer.rs:223`), which means core WebGPU limits are assumed and nothing is negotiated. | Shares Iron's `Forward` and vector recording. There is no WebGL2 path at all. |

**Takeaway.** Rive puts the backend choice in two places: runtime capability tiers
for the *algorithm* (four interlock modes) and a per-API impl for the *plumbing*.
ThorVG shares a rendering interface across backends. Iron can keep wgpu as
the API boundary. Its ordinary 2D fills use Lyon triangles, with stencil
for clip depth. A single shared algorithm still needs device limit checks.

## 2. Gap inventory: WebGL2, WebGPU and native

The WebGL2 numbers are wgpu's `downlevel_webgl2_defaults` (`limits.rs:644`) on
top of `downlevel_defaults` (`limits.rs:560`).

| Capability | WebGL2 (wgpu GL) | WebGPU core | WebGPU compat | Native (Metal/Vulkan/DX12) | Iron uses it? |
|---|---|---|---|---|---|
| Compute shaders | none (`max_compute_*: 0`) | yes | yes | yes | Neither mesh nor Coax forward requires compute. |
| Storage buffers | 0 per stage (`max_storage_buffers_per_shader_stage: 0`) | ≥8 per stage | vertex stage may have 0 (Rive `render_context_webgpu_impl.cpp` ~1965–1985) | yes | **Yes for Coax forward.** The 2D `mesh.wgsl`, `series.wgsl` and `convert.wgsl` shaders use vertex attributes, uniforms and textures only. |
| Storage textures | 0 | yes | limited | yes | no |
| Fragment atomics / PLS / raster order | none in core. Rive reaches PLS via `WEBGL_shader_pixel_local_storage` (`pls_impl_webgl.cpp:17–48`), which is behind a flag and unstable. | atomics on storage buffers (Rive `supportsAtomicMode` needs ≥3, `:2005`) | as core | ROV/fetch on some | no |
| Max 2D texture | 2048 guaranteed (real devices are usually 4096–16384) | 8192 | 4096 | 8192–16384 | `series.rs:241` checks. `raster.rs` pages and `retained.rs` view targets must clamp to the **adapter** limit, not to a constant. |
| Uniform binding size | 16 KiB | 64 KiB | 16 KiB | 64 KiB+ | `series.wgsl` uses a 64-byte `View`, so this is fine. |
| Vertex buffer stride | **255 bytes** | 2048 | 2048 | 2048 | `mesh.rs:691/696/701` strides of 32, 72 and 8, and `series.rs:376` stride of 16, so this is fine. |
| Inter-stage varyings | 15 | 16 | 15 | 16+ | `mesh.wgsl` `V` uses 4 and `series.wgsl` uses 2, so this is fine. |
| `@interpolate(flat)` | GL takes the **last** provoking vertex. WebGPU takes the first. Rive works around this with `glProvokingVertexANGLE` (`pls_impl_webgl.cpp:213`) and `avoidFlatVaryings`. | first | first | first | `mesh.wgsl` passes `paint` and `params` flat from **instance** attributes (`mesh.rs:696` `Instance` step), so every vertex agrees and this is safe. Keep flat data per instance. |
| Blend `Max` | core GLES3 | yes | yes | yes | `series.rs:367` |
| `Stencil8` attachment | wgpu emulates it via depth-stencil on GL. Sampling it is not possible. | yes | yes | yes | `mesh.rs:577`, attachment only. This is fine, but check the empty/tiny cases below. |
| MSAA render targets | 4× via renderbuffers. A resolve is a blit. | 4× | 4× | 4×, often 8× | `mesh.rs:581`. Native adds `TRANSIENT_ATTACHMENT`, which is cfg-gated off on wasm (`mesh.rs:585`). |
| `copy_texture_to_texture` | blit framebuffer. Format restrictions apply. | yes | yes | yes | `raster.rs:1325`, from `Rgba8Unorm` to `Rgba8Unorm`. This is fine. |
| sRGB storage/encode | `Rgba8UnormSrgb` is renderable. Surface formats are limited. | yes | yes | yes | Iron encodes in a shader (`convert.wgsl` `encode`), so it is portable by design. |
| Surface alpha | query surface capabilities | `PreMultiplied` | | per-platform | standalone `viewer.rs:225` |
| Offscreen worker canvas | WebGL2 in a worker is supported | supported | | n/a | The standalone requires it. The editor also supports worker mode. |
| Timestamp queries / counters | none | optional feature | no | yes | The coax counters (`coax-counters.mjs`) are measurement only and must stay optional. |

**Shader language.** Iron writes WGSL only. On WebGL2, naga translates it to GLSL
ES 3.00. This costs a startup shader compile, and naga rejects `textureDimensions`
on some sampled types under GL. `mesh.wgsl` uses `textureDimensions(img)` for the
blur and ramp paths, which naga supports for `texture_2d<f32>`. The `select` over
`vec3<bool>` and the `for` loops in `mesh.wgsl` are also within GLSL ES 3.00.
Rive keeps GLSL as its source and pre-generates WGSL, HLSL, MSL and SPIR-V
(`shaders/Makefile`, `wgsl_to_header.py`, `spirv_binary_to_header.py`). Iron does
not need that pipeline.

## 3. Minimum portable route

The aim is one algorithm that needs nothing beyond what WebGL2 guarantees, with
optional upgrades that are detected at runtime and never required.

1. **Start with the existing 2D mesh path.** CPU tessellation handles the
   fill rules. Plain source-over passes bypass stencil. Clip depth uses
   increment and decrement. Validate MSAA and composites in the browser.
   For 3D, `benchmarks/render/coax3d/forward.rs::with_vertex` binds objects
   and scalars as read-only storage. `forward.wgsl` indexes objects in the
   vertex shader and accesses both arrays in the fragment shader. WebGL2
   allows neither binding. For the portable path carry instance data via
   vertex attributes and flat varyings or use aligned uniform ranges per
   draw. Bind explicit slices starting at instance zero. Verify attribute
   counts, format support, dynamic alignment and draw cost on actual GL.
   Remove the scalar field binding when the material doesn't consume it.
2. **Ask for limits explicitly.** Request `Limits::downlevel_webgl2_defaults()
   .using_resolution(adapter.limits())` on the WebGL2 build, and core limits
   `.using_resolution(...)` on WebGPU. Then size every target from
   `device.limits()`: `raster.rs` pages, `retained.rs` view targets, and the
   `convert.wgsl` `scaled` path that already handles a target smaller than its
   rectangle. The standalone's `DeviceDescriptor::default()` (`viewer.rs:223`)
   should do the same.
3. **Keep the shader rules that make Iron portable.** No storage buffers, no
   compute and no atomics in the 2D path. Flat data comes from per-instance
   attributes. Vertex strides stay under 255 bytes. Varyings stay at 15 or fewer.
   Uniform blocks stay at 16 KiB or less. sRGB encoding happens in the shader.
   Record these rules as a checklist beside `mesh.wgsl` and enforce them by
   creating the pipelines against the webgl2 limits in a native test. wgpu
   validation then fails a regression without needing a browser.
4. **Upgrades are opt-in features, not paths you must have.** Timestamp queries,
   `TRANSIENT_ATTACHMENT` (already cfg-gated), larger textures and, later, a
   compute-based processing for dense series. Each is detected
   from `adapter.features()` or `limits()`. Each falls back to the baseline and
   must render pixel-identically within the qualification tolerance
   (`renderer-qualification.md`).
5. **Do not adopt Rive's PLS and atomics tiers for WebGL2.**
   `WEBGL_shader_pixel_local_storage` sits behind a browser flag, and Rive
   already guards against deprecated versions of it (`pls_impl_webgl.cpp:26–38`).
   Rive's fallback illustrates how to avoid requiring PLS.

## 4. Adopt, adapt or reject

| Idea (source) | Verdict | Why |
|---|---|---|
| Capability struct filled once at device creation (Rive `PlatformFeatures`, `gpu.hpp:148`) | **Adapt** | Use a small Iron `GpuCaps { max_tex, msaa, timestamps, transient }` read from wgpu `limits()` and `features()`. Don't copy Rive's interlock-mode fields. |
| Four interlock modes and an uber-shader feature mask (Rive `gpu.hpp:1101`, `:1265`) | **Reject** | The modes exist to beat stencil-and-cover on overdraw-heavy art, using PLS and atomics. Iron's cost so far is CPU recording and upload (`reactive-rendering.md`), not fill rate. Adding them would add four shader variants and the vendor denylists that come with them. |
| Vendor and driver denylists (Rive `render_context_gl_impl.cpp` ~3880–4050) | **Reject for now** | They exist only because Rive uses extensions. If Iron stays on the core feature set, it inherits wgpu's workarounds instead of writing its own. |
| Storage via textures | Defer | Test uniforms and instance attributes first. Keep storage an optional 3D optimization. |
| Convex solids | Already covered in part | Iron's common_pipeline skips stencil for plain source-over draws. Measure tessellation separately. |
| A `RenderMethod`-style per-API engine (ThorVG `tvgRender.h:685`) | **Reject** | wgpu already provides that seam. A second Iron backend layer would be a parallel mechanism. |
| Compositor targets that cover only the region's AABB (ThorVG `WgRenderer::target`, `beginComposite`) | **Adopt** | Iron's offscreen layers should allocate the layer bounds, clamped to `max_texture_dimension_2d`, never the full view. This is the same rule as the `scaled` path in `convert.wgsl`. |
| Choosing webgpu or webgl2 at compile time (Iron `Cargo.toml:48`) | **Keep** | Bevy forces this choice (`src/lib.rs:5–14`). Ship two artifacts and pick one with JS feature detection, `navigator.gpu?.requestAdapter()`. |
| Raw-wgpu standalone worker with a webgpu-only feature (`standalone/Cargo.toml:16`) | **Adapt** | Add wgpu's `webgl` feature in a second build. The standalone has no Bevy constraint, so with `Backends::BROWSER_WEBGPU \| GL` one wasm file can pick the backend at runtime. It is the cheapest place to prove the portable route. |

## 5. Risks

- **The 2048 floor.** If WebGL2 reports only 2048, a 4K view target or a tall
  series texture fails to allocate. `series.rs` already falls back. `retained.rs`
  and `raster.rs` must either tile or use `convert.wgsl::scaled`.
- **naga GLSL output.** The blur loop with a dynamic bound and the `select` over
  vector booleans in `mesh.wgsl` compile today in theory, but nothing in CI
  exercises the GL backend. A shader edit can silently break WebGL2.
- **MSAA plus stencil on GL.** wgpu emulates `Stencil8` with a packed
  depth-stencil renderbuffer. Color resolve may cost a blit. Stencil is discarded. Measure it before
  claiming parity.
- **Provoking vertex.** If a future change moves flat data into per-vertex
  attributes, GL and WebGPU will disagree on which vertex supplies it. Rive needed
  both `glProvokingVertexANGLE` and `avoidFlatVaryings` for this.
- **WebGPU compat mode** (for older Android and GL-backed Chrome) caps 2D textures
  at 4096 and may forbid vertex-stage storage buffers. Iron's baseline is
  unaffected by the second limit, but the current Coax shader needs storage.
- **Worker canvas.** Compare matched worker modes and canvas size. Native needs a surface host and a different model transport.

## 6. Checks: empty, tiny, sparse and dense

Run each check on the WebGPU build, the WebGL2 build and native, and compare
pixels against the qualification references.

| Case | What it catches | Expected |
|---|---|---|
| **Empty**: a view with no layers, or a zero-area path | Zero-size buffer and texture creation (WebGL2 rejects 0×0), an empty stencil pass, a skipped `copy_texture_to_texture` | No allocation and no pass. The target is cleared to transparent. No validation error on any backend. |
| **Tiny**: a 1×1 view, a 0.25 px hairline, a view smaller than one raster page | Rounding in `raster.rs` pages, MSAA resolve of a 1-pixel target, `series.wgsl` coverage when `stroke.x` is below 0.5 | Coverage of the hairline is at most 0.5, matching `min(1,2*stroke)`. Every backend matches. |
| **Sparse**: a 16k-px document with a few distant shapes, zoomed out | Target sizing against `max_texture_dimension_2d` (2048 on minimal WebGL2), AABB-sized composites | No target larger than the adapter limit. The `scaled` path engages. No blank tiles. |
| **Dense**: the overdraw stress fixture (`?bevy=alpha`), the coax live demo, a series at 1M points | The stencil fill-rate ceiling on GL, the 16 KiB uniform floor, instance-buffer growth against `max_buffer_size` (`series.rs:124`) | Frame-time ratio of GL to WebGPU recorded. If it is above about 2×, that is evidence for the opt-in compute tier (section 3.4), not for Rive's interlock modes. |

**Next unmet check.** Validate against reduced limits on native, then run
real browser WebGL2 pipelines. Downlevel flags describe the adapter. A limit
preset cannot emulate shader translation, browser scheduling or GL extensions.

## Files studied

```
deep|rive-runtime/renderer/include/rive/renderer/gpu.hpp|PlatformFeatures, InterlockMode, ShaderFeaturesMaskFor: capability and tier model
deep|rive-runtime/renderer/src/webgpu/render_context_webgpu_impl.cpp|plsType selection, limits and compat probing, polyfillVertexStorageBuffers, supportsAtomicMode (~1923-2060)
deep|rive-runtime/renderer/src/gl/render_context_gl_impl.cpp|extension probing, vendor denylists, PLS vs MSAA choice (~3650-4050)
reviewed|rive-runtime/renderer/src/gl/pls_impl_webgl.cpp|WEBGL_shader_pixel_local_storage enable and deprecation guard, glProvokingVertexANGLE
deep|thorvg/src/renderer/tvgRender.h|RenderMethod virtual interface
deep|thorvg/src/renderer/gpu_engine/wg/tvgWgRenderer.cpp|preRender, renderShape solid/stencil/paint batching, composite targets
reviewed|thorvg/src/renderer/gpu_engine/wg/tvgWgPipelines.cpp|Depth24PlusStencil8 stencil states
deep|cargo/wgpu-types-30.0.2/src/limits.rs|downlevel_defaults, downlevel_webgl2_defaults
reviewed|iron/benchmarks/render/coax3d/forward.rs|with_vertex storage layout
reviewed|iron/benchmarks/render/coax3d/forward.wgsl|objects and scalars in shader stages
reviewed|iron/src-ui/runtime/adapter_bridge.ts|worker and main thread modes
deep|iron/src/vector/mesh.wgsl|paint uber shader, flat varyings, texture ops
deep|iron/src/vector/convert.wgsl|sRGB encode, composite, scaled target paste
deep|iron/src/vector/series.wgsl|capsule strokes, uniform View, max coverage
deep|iron/src/vector/mesh.rs|Stencil8, MSAA surface(), TRANSIENT_ATTACHMENT gating, vertex strides and step modes
reviewed|iron/src/vector/series.rs|limit checks (max_buffer_size, max_texture_dimension_2d), BlendOperation::Max
reviewed|iron/src/vector/raster.rs|page budget, copy_texture_to_texture
reviewed|iron/src/vector/retained.rs|target format and usages
deep|iron/src/vector/backend.rs|VectorLayer/VectorView/Offscreen/Overlay seams
reviewed|iron/Cargo.toml|webgpu/webgl2 compile-time feature exclusivity
reviewed|iron/benchmarks/render/coax3d/standalone/viewer.rs|OffscreenCanvas surface, default DeviceDescriptor
reviewed|iron/benchmarks/render/coax3d/standalone/Cargo.toml|wgpu webgpu-only features
```
