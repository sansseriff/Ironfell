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
