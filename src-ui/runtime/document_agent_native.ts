/**
 * Native builds have no browser engine (vite.config.ts `iron-native-engine-only`),
 * so `runInDocument`'s detached wasm worker is not available. Running an SDK
 * script on a document that is not open needs a second document in the native
 * engine instead (plans/specs/native-agents.md, NA-2).
 */
export async function runInDocument(_id: string, _script: string, _token?: string): Promise<never> {
  throw new Error('Running scripts on a document that is not open is not available in the native app yet.');
}
