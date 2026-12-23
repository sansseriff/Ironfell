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

## Sections in iron_engine

A kernel can set `clip` on a primitive or indexed scene mesh. For authored
nodes bind `mesh.geometry` to `record(surface: body, clip: cut)`, where
`body` is indexed geometry and `cut` has a local `plane` and optional
indexed `cap`. A primitive needs only the clip. The section kernel owns
the triangulation and interior samples. This keeps a continuous field
independent of surface tessellation. Keep cap triangles inside the body
on the plane. The renderer keeps the whole body's bounds for framing.

Since TD-2 iron_engine stores the local half-space in the surface material
row and computes signed distance from the local vertex position. Moving
the cut writes one 48-byte row shared across cameras. The cap is a two-sided draw with the same
owner, pose and material, its own vertex colors and no discard. Hits test
the same plane in local space and keep searching beyond removed faces.
Cap triangle numbers follow the surface's triangles. The earlier native WebGPU
pixel check used 160 B per update before TD-2.
A transformed pick test reached the rear triangle without a cap and hit
the cap under the parent ID when supplied.

The heatsink has a whole body and a translucent copy on opposing sides.
Both reference the same position, normal and index columns. The cut
kernel samples the base at 120 × 10 cells and intersects the actual
20-sided pins, sampling their interiors over ten axial intervals. Only
the cap, guide and drag handle depend on the cut coordinate. No general
solid boolean operation is needed.

In the 2× Chrome run on M5 with iron_engine, moving the cut sent 96 KiB
instead of 758 KiB. No body job ran. Collection fell from 2.8 to 1.2 ms
per draw, uploads from 413 to 56 KiB, and both runs drew 50.7 frames/s.
Airflow now sends a larger, complete uncut body (1,091 KiB), and drew
40.7/s after 43.3/s. Next separate field updates from shape. Other
draws/s in the same run were beam 42.7, rim 56.7, filter 41.3, solar
19.3, coax 60.7 and Ising 59.3. Six smoke assertions and the 2× demo,
boxes and parts checks passed.

After independent review, a surface and its clip may both publish a
`revision` (the heatsink uses pin count and airflow). While only one job
has delivered the new value, rendering and spatial queries retain the
previous matching pair. A cold read waits for agreement. The test changes
the two halves in both orders. At the minimum cut, the removed plane is
outside the body so no coplanar ghost covers the end face. The assembly is
inert. A real drag on the body turns the view and leaves both poses alone.
This mechanism targets iron_engine WebGPU. The frozen Bevy host has no
section support and cannot display the two wrapped meshes.

The reviewed run included 78 airflow inputs (normally 88–90) and drew
35.3/s for airflow, 48.7/s for cut, 42 for beam, 58 for rim, 42.7 for
filter, 19.3 for solar, 60.7 for coax and 59.3 for Ising. Cut collection
was 1.3 ms/draw with 57 KiB uploaded. At 2× the boxes comparison found
one text pixel off by 7 within tolerance. Parts, demo and smoke passed.

## Shape helpers in iron_engine

All helpers use the same indexed columns. Revolve a profile about local
+X with `ui.lathe({profile,segments})`. Rows give axial coordinate,
radius and optionally the axial and radial components of the normal.
Repeat a row with different normals for a sharp corner. Angles start at
+Y toward +Z. `ui.tube({from,to,outer,inner,steps,start,sweep,segments})`
closes both ends and the two walls of a partial sleeve. Use the same
options with `ui.tubeColors(options, x => [r,g,b,a])` for a separate
linear color field. An arrow points along +X from the origin.
`ui.copies(geometry, items)` makes keyed meshes with separate transforms,
materials and drag targets. Shared source columns within one world read
give the same geometry and triangle tree. The forward pass instances
adjacent compatible copies. Separate equal arrays need not be shared.

The doublet uses the lathe, the beam uses a single draggable load arrow,
the heatsink uses twelve copies and coax uses sleeves and arrows. The
168 stressed beam boxes still have independent identities. The coax
cutaway reads only the cable choice. Jacket temperatures and radiation
read the temperature series and boundary inputs. The heatsink body reads
only pin count. Across 4, 7, 8 and 12 pins per side the separate field
and mesh kernels returned the prior positions, normals, colors and
indices exactly at 2 m/s. A real ray query checks the sampled face after
section and airflow drags. The GPU tests check changed-stream uploads.

On the M5, iron_engine at 2× drew 42/s for airflow with a 290 KiB
temperature answer, zero drops and no body request. The section drew
50.7/s, beam 43.3, rim 58, filter 42, solar 19.3, coax 60.7 and Ising
59.3. In a separate worker trace, changing frequency reused a memoized
jacket field (still a 79,671 byte reply). Changing the hot temperature
or length ran that field but left the 799,139 byte cutaway asleep. Cable
choice ran both. Both jacket meshes were present after each edit.

After review the ghost retains its CPU mesh even when a synchronization
revision changes. A test verifies identity and the demo now requires both
jacket pieces after the drag. The final 2× iron_engine run drew 44/s for
airflow, 50.7 for cut, 43.3 for beam, 58.7 for rim, 42.7 for filter,
19.3 for solar, 60.7 for coax and 59.3 for Ising. All six smoke assertions,
demo, boxes and parts passed. One text pixel differed by 7 in boxes.
