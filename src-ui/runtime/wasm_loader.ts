import wasmUrl from 'iron-wasm/ironfell_bg.wasm?url';
import type { AdapterBridge } from './adapter_bridge';

let early: Promise<WebAssembly.Module> | null = null;

async function fetchBytes(): Promise<ArrayBuffer> {
    const response = await fetch(wasmUrl);
    if (!response.ok) throw new Error(`wasm fetch failed: ${response.status}`);
    return response.arrayBuffer();
}

/** Share the scopes page's early compile with the editor and preview workers. */
export function prefetchWasm(): Promise<WebAssembly.Module> {
    if (!early) {
        const buffered = () => fetchBytes().then(bytes => WebAssembly.compile(bytes));
        const module = WebAssembly.compileStreaming
            ? WebAssembly.compileStreaming(fetch(wasmUrl)).catch(buffered)
            : buffered();
        early = module;
        module.catch(() => forgetWasm(module));
    }
    return early;
}

/** Drop only the stalled compile, never a newer request. */
export function forgetWasm(module: Promise<WebAssembly.Module>) {
    if (early === module) early = null;
}

export async function sendToAdapter(bridge: AdapterBridge) {
    const wasmData = await (early?.catch(fetchBytes) ?? fetchBytes());
    // Transfer raw bytes. A compiled module is structured-cloned.
    bridge.post({ ty: 'wasmData', wasmData }, wasmData instanceof ArrayBuffer ? [wasmData] : []);
}
