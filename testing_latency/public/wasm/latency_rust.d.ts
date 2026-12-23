/* tslint:disable */
/* eslint-disable */

export class WgpuWorkerHandle {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    dispose(): void;
    pointer_down(point: any): void;
    pointer_move(point: any): void;
    pointer_up(point: any): void;
    start(pointer: any, rendered: any): void;
    stop(): void;
}

export class WinitMainHandle {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    start(pointer: any, rendered: any): void;
}

export function start_wgpu_worker(canvas: OffscreenCanvas, options: any, on_frame: Function): Promise<WgpuWorkerHandle>;

export function start_winit_main(canvas: HTMLCanvasElement, options: any, on_frame: Function): WinitMainHandle;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_wgpuworkerhandle_free: (a: number, b: number) => void;
    readonly __wbg_winitmainhandle_free: (a: number, b: number) => void;
    readonly start_wgpu_worker: (a: any, b: any, c: any) => any;
    readonly start_winit_main: (a: any, b: any, c: any) => [number, number, number];
    readonly wgpuworkerhandle_dispose: (a: number) => void;
    readonly wgpuworkerhandle_pointer_down: (a: number, b: any) => [number, number];
    readonly wgpuworkerhandle_pointer_move: (a: number, b: any) => [number, number];
    readonly wgpuworkerhandle_pointer_up: (a: number, b: any) => [number, number];
    readonly wgpuworkerhandle_start: (a: number, b: any, c: any) => [number, number];
    readonly wgpuworkerhandle_stop: (a: number) => void;
    readonly winitmainhandle_start: (a: number, b: any, c: any) => [number, number];
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___f64______true_: (a: number, b: number, c: number) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___js_sys_f3e5a40fb9366b48___Array__web_sys_99eef96c2b59c7b7___features__gen_ResizeObserver__ResizeObserver______true_: (a: number, b: number, c: any, d: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___js_sys_f3e5a40fb9366b48___Function_fn_wasm_bindgen_e1ea945dd3158aca___JsValue_____wasm_bindgen_e1ea945dd3158aca___sys__Undefined___js_sys_f3e5a40fb9366b48___Function_fn_wasm_bindgen_e1ea945dd3158aca___JsValue_____wasm_bindgen_e1ea945dd3158aca___sys__Undefined_______true_: (a: number, b: number, c: any, d: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue__core_e55ac9a380c14330___result__Result_____wasm_bindgen_e1ea945dd3158aca___JsError___true_: (a: number, b: number, c: any) => [number, number];
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true_: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__14: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__15: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__16: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__17: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__18: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__19: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke___wasm_bindgen_e1ea945dd3158aca___JsValue______true__20: (a: number, b: number, c: any) => void;
    readonly wasm_bindgen_e1ea945dd3158aca___convert__closures_____invoke_______true_: (a: number, b: number) => void;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_destroy_closure: (a: number, b: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
