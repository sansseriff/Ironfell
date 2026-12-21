/** Vite maps the backend to the selected engine's generated module. */
import type { Backend } from './backend_policy';

export type Glue = typeof import('iron-wasm/webgpu/ironfell.js');

let loaded: { backend: Backend; glue: Glue } | null = null;

/**
 * Import the glue for `backend`. Idempotent per backend; loading a second,
 * different backend into one page is a programming error rather than a
 * supported switch, because the first module has already instantiated its wasm.
 */
export async function loadGlue(backend: Backend): Promise<Glue> {
    if (loaded) {
        if (loaded.backend !== backend) {
            throw new Error(
                `glue already loaded for ${loaded.backend}; cannot also load ${backend} in the same context`,
            );
        }
        return loaded.glue;
    }
    const glue = await (backend === 'webgpu'
        ? import('iron-wasm/webgpu/ironfell.js')
        : import('iron-wasm/webgl2/ironfell.js'));
    loaded = { backend, glue };
    return glue;
}
