# 2D execution decisions

1. **Keep the current mesh rasterizer.** Retain local runs, separate
   per-view camera transforms, and keep painter order. Before adding a
   new tessellator, split geometry identity from solid tint and placement
   for a measured high-churn component. A glyph outline or plot axis reused
   under two placements should be shared. Refine when device error exceeds
   tolerance. Handle reflections, anisotropy, cusps, trims and nearly singular
   matrices. Rive's path mutation identity is useful even where its GPU path
   processing is a poor fit. [Geometry evidence](../research/geometry.md)
2. **Make pan a view edit.** Use existing spatial bounds and conservative
   view queries in document space. Retain ordered candidate spans while
   the whole viewport is covered, updating membership when objects move.
   Move only safe runs behind a view uniform. Include transform-dependent
   paint coordinates, clip stacks, screen-space strokes, layer origins and
   device-space fringes. Keep large origins in f64 until camera-relative.
   Count per-span encoding even on hits. Raster tiles remain useful for
   expensive static layers with explicit quality and memory policy.
   [Ordering evidence](../research/batching-and-visibility.md)
3. **Correct composition first.** Applying opacity to each overlapping
   child changes the result. Restore isolated group opacity and full
   transformed embed clips before fast paths. Use scissor only for equivalent
   integer-aligned device regions. Preserve fractional edge coverage, fill
   rules and mask semantics. Expand intermediate bounds for filter reach
   and preserve the sampling origin. Avoid a layer only with a proof of
   equivalent blend, backdrop and overlap behavior. Test against both fresh
   Iron and independent expected results. [Compositing evidence](../research/compositing.md)
4. **Quality by operation.** Preserve the existing direct aligned image
   path, stencil-free source-over and MSAA controls. Test analytic
   device-space coverage on thin lines and simple shapes against subpixel
   sweeps before adding specializations. Never blindly inflate arbitrary
   translucent strokes. Validate joins, cap overlap, degenerates, tiny
   loops, gradients, glyphs and motion at 1× and 2×. Compare area and
   temporal stability as well as edge error. [Coverage evidence](../research/antialiasing.md)
5. **Retain the specialized scientific path.** Keep original samples and
   units, finite runs and gaps. Use per-view multiresolution selection,
   preserving extrema and order, only for suitable monotone series. Picking
   consults original data. Keep arbitrary paths and non-monotone series on
   a safe representation. The standalone outline path still needs comparison
   with the editor's specialized series renderer. [Prior work](../retained-series.md)
