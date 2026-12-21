# Frozen Bevy reference

This is the historical Iron host, Cargo package `ironfell`. Use it to
reproduce earlier results and compare features. New renderer and editor
integration work belongs in [engine](../engine). Changes here should be
limited to keeping the control buildable against shared code.

At the repository root run `bun run wasm:bevy`, then
`bun run dev:bevy --port 5380 --strictPort`. Open
`http://localhost:5380/Ironfell/?gfx=webgpu&demo&showcase=0`.
Check `__iron.engine === "bevy"`. Select WebGL2 with `?gfx=webgl2` on
this server. The two browser binaries are built separately.
`bun run build:bevy` bundles previously built reference binaries.
The native Tauri host also uses this package.

The reference contains multiple vector paths. Record the selected path
and backend with any measurement. A Bevy result alone does not identify
which 2D renderer ran. The shared document and drawing code in
[core](../core) can change, so use an exact Git revision for historical results.
