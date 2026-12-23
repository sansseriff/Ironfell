import { demoDocument } from '../demo';
import { makeCodeTools } from '../model/code-tools';
import { chooseBackend } from './backend_policy';
import { DetachedEngine } from './detached_engine';
import { detachedPicture, runPreview, textureLoader } from './preview';
import { QuerySubscriptions } from './query_subscriptions';
import { OpfsScopeStorage } from './scope_storage';
import { Scopes, webLocks } from './scopes';
import { prefetchWasm } from './wasm_loader';

/** One bounded SDK run against an explicitly named document. No editor state is borrowed. */
export async function runInDocument(id: string, script: string, token?: string) {
  const backend = await chooseBackend();
  const module = await prefetchWasm(backend);
  const life = new AbortController();
  // Keep the worker alive through the final storage drain, even if the script times out.
  const engine = new DetachedEngine(AbortSignal.timeout(150_000), 30_000);
  engine.signal.addEventListener('abort', () => life.abort(engine.signal.reason), { once: true });
  const timer = setTimeout(() => life.abort(new Error('Document run timed out')), 120_000);
  const storage = new OpfsScopeStorage();
  const save = () => engine.request({ ty: 'documentSave' });
  const scopes = new Scopes({
    command: command => engine.command(command),
    save,
    demo: demoDocument,
    installed: () => engine.until(async () => !(await engine.command({ op: 'scope_log', since: Number.MAX_SAFE_INTEGER })).pending),
  }, storage, webLocks());
  const subscriptions = new QuerySubscriptions(c => engine.call(c), interest => engine.post({ ty: 'setUiInterest', ...interest }));
  try {
    await engine.start(backend, module, [1024, 768]);
    return await scopes.withDocument(id, async () => {
      life.signal.throwIfAborted();
      const read = (hash: string) => scopes.getAsset(hash);
      const textures = textureLoader(engine, read);
      engine.onEvent = event => {
        if (event.ty === 'documentCall' && event.ack === 'applied') subscriptions.applied();
        if (event.ty === 'scopeReady') scopes.ready();
        if (event.ty === 'stateChanged') {
          if (event.reset) life.abort(new Error('Document replaced during run'));
          subscriptions.invalidate(event);
        }
        if (event.ty === 'stateChanged' || event.ty === 'documentChanged') scopes.changed(event.version);
      };
      subscriptions.start();
      const tools = makeCodeTools({
        documentSignal: () => life.signal,
        view: query => engine.call({ op: 'view', query_json: JSON.stringify(query) }),
        command: command => engine.command(command),
        subscribe: (command, value) => subscriptions.subscribe(command, value),
        picture: (source, options = {}) => detachedPicture(engine, source, options, textures),
        preview: request => runPreview(save, backend, request, undefined, read, life.signal),
        selection: () => [],
      });
      try {
        return await Promise.race([tools.run(script), new Promise<never>((_, reject) =>
          life.signal.addEventListener('abort', () => reject(life.signal.reason), { once: true }))]);
      } finally {
        // Retire outstanding SDK callbacks before Scopes takes its final snapshot.
        life.abort();
      }
    }, token);
  } finally {
    clearTimeout(timer);
    life.abort();
    subscriptions.dispose();
    engine.close();
  }
}
