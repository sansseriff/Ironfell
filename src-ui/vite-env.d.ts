/// <reference types="svelte" />
/// <reference types="vite/client" />


// Add support for WASM imports
declare module '*.wasm' {
    const src: string;
    export default src;
}

declare module '*.wasm?url' {
    const src: string;
    export default src;
}

/** The commit the frontend was served or built from (vite.config.ts). */
declare const __IRON_FRONTEND_VERSION__: string;

declare const __IRON_ENGINE__: 'retained' | 'bevy' | 'native';

// Vite selects one wasm-bindgen output directory. Type the browser boundary
// independently so checking either build never requires the other engine.
declare module 'iron-wasm/*/ironfell.js' {
    type Init = (canvas: HTMLCanvasElement | OffscreenCanvas, dpr: number, worker: boolean, flags: number) => bigint;
    export default function init(input: { module_or_path: ArrayBuffer | WebAssembly.Module }): Promise<unknown>;
    export const init_retained_app_with_canvas: Init | undefined;
    export const init_bevy_app_with_canvas: Init | undefined;
    export function is_preparation_completed(handle: bigint): number;
    export function needs_frame(handle: bigint): boolean;
    export function set_scale_factor(handle: bigint, dpr: number): void;
    export function resize(handle: bigint, width: number, height: number): void;
    export function mouse_move(handle: bigint, x: number, y: number): void;
    export function set_frame_time(handle: bigint, ahead: number): void;
    export function enter_frame(handle: bigint): void;
    export function enter_frame_with_mouse(handle: bigint, x: number, y: number, moved: boolean): void;
    export function engine_message(handle: bigint, message: string): string;
    export function document_call(handle: bigint, name: string, args: string): string;
    export function register_font(bytes: Uint8Array): string;
    export function release_app(handle: bigint): void;
}
