# 3D execution decisions

Keep Bevy PBR as a feature control. Use the standalone forward path to
test a lower fixed cost for the common scientific view. Preserve independent
mesh topology, instance placement, material parameters, shader variant,
per-view sort, and camera output. The standalone's two fixed lights,
single camera, 1024 draw cap and approximate tone response are prototype
constraints. Its observed image agreement with the same forward shader
does not imply stock PBR equivalence.

* First split the producer outputs for the Coax jacket. Recolor one of
  two placements. The other stays unchanged, shared vertex and index
  buffers survive and a pick resolves the correct occurrence. Changing
  opacity across the opaque boundary also changes phase and order.
* Compare stable material parameter updates through Bevy with an instanced
  stream through the standalone renderer. Keep source positions precise
  until disposal of the large world origin. Preserve inverse transpose
  normals, negative scale winding, bounds and hit transforms. Batch only
  compatible visible instances. Avoid any cluster or shadow pass when
  there are no consuming lights or materials.
* First portable binding experiment uses instance attributes or uniform
  slices. WebGL2 has zero storage bindings. The current forward shader
  needs two. Use the same data semantics on WebGPU and native with
  optional storage. Test indexed base offsets, limits, alignment and
  flat interpolation explicitly.
* Evaluate shader extensibility with an unlit scalar field and one
  normal-mapped material. Match exposure, lights and output encoding
  before judging quality. Separate optional shadows, environment lighting
  and post-processing. Native GI and progressive tracing are future
  consumers of shared geometry and material revisions. Their acceleration
  structures and accumulation history should exist only while requested.

Keep the existing stack if direct preparation cannot beat it with identical
feature and editor coverage. A library supplying complex shading must
demonstrate device, texture and lifetime interoperability before adoption.
[3D evidence](../research/rendering-3d.md) · [Backend evidence](../research/backend-architecture.md)
