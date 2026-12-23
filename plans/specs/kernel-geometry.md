# Geometry from component kernels

22 December 2026 · Interface for iron_engine WebGPU. Proposed for the demo
performance work. Components expose typed ports, contexts and slots. The
following API is for their JavaScript implementations.

## A keyed solid

```js
ui.mesh3d({
  key: 'fins', shape: 'indexed', pos: [0, 0, 0],
  geometry: { positions, normals, indices, colors },
  clip: { plane: [1, 0, 0, -cut], cap: section },
  unlit: true
})
```

Keep the existing indexed geometry input. Positions and optional normals
are XYZ triples, optional colors are linear RGBA in [0,1], and indices are
zero-based triangle triples. Reserve optional `uvs` for two finite texture
coordinates per vertex. Transport and retain them independently of colors.
Texture sampling belongs to the materials work. Use Float32Array and Uint32Array respectively.
Ordinary numeric arrays work too. Validate before narrowing. Repeated keys
identify items within a model across evaluations. The key alone never
proves equality. Each answer describes the whole scene, including after a
worker restart, undo, stale delivery, removal or reorder.

## Transport and retention

Send the numeric columns separately from JSON metadata. This applies to
named outputs too. A component can return `{ data: { sleeve: geometry } }`
and bind a template mesh to that record. Address the columns by references
in the answer, independent of scene indices. One source array shared by
several items occupies one packet range. Reuse the previous Arc when the
same column is equal at publication. Keep positions in a separate GPU
buffer so a depth pass can bind them alone. Publish the packet
and the rest of the answer together under the model node and Store request
sequence. The ordinary message path for oversized answers or unavailable
shared memory carries the same typed columns. Snapshot arrays before the
next kernel call. Do not detach the kernel's buffers. Invalid columns fail
the answer. Keep the resolved geometry available to the document, picks,
bounds, captures and every camera. No durable buffer IDs in the file.

Compare positions, normals and indices independently of paint and object
transforms. A changed uniform color, pose or section plane requires no
shape upload. New vertex colors can replace the color stream alone. Keep
the index buffer on deformation with fixed topology. Sharing must preserve
distinct selections, alpha ordering and lifetimes across cameras.

## Section and copies

Optional `clip.plane` gives a local-space half-space. Keep points where
`dot(plane.xyz, position) + plane.w >= 0`. Reject a zero normal. Clip on
the GPU and use the same half-space for picking. Resolve the plane to world
space for each draw so a section owned by a parent can cut transformed
children in a common frame. A cap picks as the item it closes. Optional `clip.cap` is
indexed geometry on the section with its own normals and vertex colors.
A kernel can sample the interior field there, including between surface
samples. A translated plane alone cannot infer interior temperatures.
Use the opposite plane on a translucent copy to show removed material.
No solid boolean is needed for this operation.

Shape helpers produce the same geometry. `ui.lathe` revolves an axial
profile, `ui.tube` builds closed tubes and sleeves, and `ui.arrow` joins a
shaft and head. Reuse one geometry for keyed copies with independent
`pos`, `rot`, `scale`, paint and drag fields. Group compatible draws for
instancing without changing the public scene or making picks ambiguous.

## Checks

Measure the seven unchanged drags first, then check transport bytes and
time separately from computation, document publication and GPU writes.
Exercise clipped and unclipped picks, changing just colors, moving the
section, changing topology, reordering copies and replacing the document.
Compare warm images to full redraws in iron_engine and check one undo.

## Binary columns in iron_engine

22 December 2026 · The worker snapshots indexed columns as Float32Array
and Uint32Array and transports typed named data the same way. The packet
begins with point XY, then one range per distinct typed array. The layout
carries the count of XY values and the length and numeric type of each
range. Uint32 values are copied bit for bit. The node and request sequence
identify the packet for the duration of the Wasm call. Replies larger than
the shared queue travel by structured clone. The web packet limit is 32
million 32-bit values per reply. The native JSON adapter uses plain arrays.

Rust restores numeric series, sharing repeated references and keeping
equal columns at the same record path by Arc. A reorder can miss that
optimization. Resolved data still serves document reads and queries. The
GPU retains separate positions, normals, RGBA and indices. A matching
draw slot can share any unchanged buffer with its previous revision.
Every camera keeps the streams its own frame uses. Picking keeps the
triangle tree on changes to the color field. The CPU still assembles
interleaved vertices on a new field. UVs are validated and carried as
data, awaiting texture sampling.

On the same M5 with iron_engine, the first binary run reduced cut collection
from 11.0 to 2.7 ms per draw and the last answer from 1,846 to 758 KiB.
Airflow delivered 43 heatsink answers/s with zero drops. Doublet answers
shrank from 563 to 203 KiB. These include metadata and raw bytes. The
transport still sends a complete snapshot on each model evaluation.
The native forward pass check changed alpha on a triangle and moved it.
It uploaded 48 B of RGBA and 160 B of object data and kept all other
streams. Reorder, a second camera, cached pixels and retirement passed.
Next keep the heatsink body independent of the section input.

After independent review the worker shares a snapshot between a raw
named geometry and its scene copies. It rejects nonfinite named floats
before publishing, preserves other numeric views as ordinary arrays, and
expands only the selected downstream input. The engine worker defers that
expansion until an actual retry. In the reviewed 2× run the cut waited
2.8 ms/draw. Six smoke assertions and retained demo, boxes and parts passed.

| iron_engine WebGPU · drawn/s, 1.5 s | After live drags | Binary streams |
|---|---:|---:|
| Airflow | 27.3 | 43.3 |
| Section | 46 | 50.7 |
| Beam load | 43.3 | 41.3 |
| Doublet rim | 54 | 57.3 |
| Filter | 42.7 | 42 |
| Solar peak | 19.3 | 19.3 |
| Coax | 60.7 | 60.7 |
| Ising | 60 | 60 |

Single runs on the same M5. Small differences can reflect timing noise.
