/**
 * Can this browser actually produce a WebGPU adapter?
 *
 * `navigator.gpu` existing is not sufficient — it is present while still failing
 * to return an adapter behind a disabled flag, a blocklisted GPU, or a crashed
 * GPU process. Only a non-null adapter proves the WebGPU build can start.
 */
export async function canUseWebGpu(): Promise<boolean> {
    const gpu = (navigator as unknown as { gpu?: { requestAdapter(): Promise<unknown> } }).gpu;
    if (!gpu) return false;
    try {
        return (await gpu.requestAdapter()) != null;
    } catch {
        return false;
    }
}
