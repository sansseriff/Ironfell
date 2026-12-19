/**
 * Perf-grid variant selection (mirrors bevy_app::VARIANT_* in Rust).
 * One wasm artifact serves every grid cell; the variant is chosen per page load:
 *   ?bevy=empty        DefaultPlugins only, no cameras/app plugins ("renders nothing")
 *   ?bevy=empty,nolog  same, with LogPlugin (tracing-wasm perf marks) disabled
 *   ?bevy=nolog        normal app without LogPlugin
 *   ?bevy=min          minimal plugin floor (window+render only; implies no log)
 *   ?bevy=always       render every frame (render on demand off), to compare
 *                      pacing and latency on a real display
 *   ?bevy=alpha        add the alpha-blending stress fixture
 *   ?bevy=console      write the engine's log lines to the console too (on
 *                      by default in development; implied by debuglog)
 *   ?bevy=debuglog     show the engine's event log (DEBUG `iron_debug` lines:
 *                      applied transactions, redraws, solves, drag locks),
 *                      which the run-iron scripts read; off by default
 * No param = the normal app.
 */
export function variantFlagsFromUrl(): number {
    const parts = (new URLSearchParams(location.search).get('bevy') || '')
        .split(',')
        .map(s => s.trim().toLowerCase());
    let flags = 0;
    if (parts.includes('nolog')) flags |= 1; // VARIANT_NO_LOG
    if (parts.includes('min')) flags |= 2;   // VARIANT_MIN_PLUGINS
    if (parts.includes('empty')) flags |= 4; // VARIANT_EMPTY
    if (parts.includes('alpha')) flags |= 16; // VARIANT_ALPHA_STRESS
    if (parts.includes('always')) flags |= 64; // VARIANT_ALWAYS_RENDER
    if (parts.includes('debuglog')) flags |= 256; // VARIANT_DEBUG_LOG
    // The engine's log lines reach the console too in development (Vite's
    // dev server), or with ?bevy=console; otherwise they stay in the engine
    // log, read in Settings → Log (src/engine_log.rs).
    if (import.meta.env.DEV || parts.includes('console')) flags |= 512; // VARIANT_CONSOLE_LOG
    return flags;
}
