/** Nothing a code model may reach outside its inputs: no network, storage or
 *  messaging, no timers, no page. Each says what to do instead. */
export function seal() {
  const steer = (name: string, instead: string) => () => {
    throw new Error(`${name} is not available in a code model: ${instead}`);
  };
  const shut = (names: string[], instead: string) => {
    for (const name of names) {
      try { Object.defineProperty(globalThis, name, { value: steer(name, instead), configurable: false }); } catch { /* not present */ }
    }
  };
  shut(['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource', 'importScripts', 'indexedDB', 'caches', 'BroadcastChannel', 'postMessage', 'close'], 'a model computes from its inputs only');
  shut(['setInterval', 'setTimeout', 'requestAnimationFrame'], 'a model is a function of its inputs; it reruns when they change');
  for (const name of ['window', 'document']) (globalThis as any)[name] = new Proxy({}, { get: steer(name, 'return scene items from run(); there is no DOM') });
}
