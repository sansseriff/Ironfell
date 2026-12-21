// PNGs stay in scope storage. The engine requests missing hashes as it builds planes.
// Scan once on open/reconnect to cover events that arrived before scope installation.
import type { DocumentCommand, ReplyOf } from './protocol.generated';
import { decodeImagePlaneBytes, encodeBase64 } from './image_decode';
import type { ScopeState } from './scopes';
import { MemoryScopeStorage, newScopeId, assertAssetHash } from './scope_storage';

export type ImageAssetCommand = Extract<DocumentCommand, { op: 'image_asset' | 'image_demand' | 'import_image_plane' }>;

export interface ImageAssetScopes {
  state(): ScopeState;
  putAsset(bytes: Uint8Array): Promise<string>;
  getAsset(hash: string): Promise<Uint8Array | null>;
}

export interface ImageAssetHost {
  command<C extends ImageAssetCommand>(command: C): Promise<ReplyOf<C>>;
  scopes(): ImageAssetScopes | null;
  generation(): number;
  documentEpoch(): number;
}

const EPHEMERAL_SCOPE = newScopeId();
const MAX_CONCURRENT_HYDRATIONS = 4;
const DOCUMENT_CHANGED_ERROR = 'The document changed while opening the image. Import it again.';

export class ImageAssetLoader {
  /** Verified in-memory storage for ephemeral pages (`doc.scopes === null`),
   *  kept across engine restarts on the same page. */
  private readonly ephemeral = new MemoryScopeStorage();
  /** Hashes confirmed delivered to the current engine document. */
  private readonly supplied = new Set<string>();
  /** Per-hash hydration tasks in flight for the current session/document. */
  private readonly inflight = new Map<string, Promise<boolean>>();
  private sessionEpoch = 0;
  private scanning?: Promise<void>;
  private activeLoads = 0;
  private readonly loadQueue: (() => void)[] = [];

  constructor(private readonly host: ImageAssetHost) {}

  private captureToken() {
    const id = this.host.scopes()?.state().current?.id;
    return [this.sessionEpoch, this.host.generation(), this.host.documentEpoch(), id].join(':');
  }

  private isCurrent(token: string) { return token === this.captureToken(); }

  private async withLoadSlot<T>(work: () => Promise<T>): Promise<T> {
    if (this.activeLoads >= MAX_CONCURRENT_HYDRATIONS) {
      await new Promise<void>(resolve => this.loadQueue.push(resolve));
    }
    this.activeLoads++;
    try {
      return await work();
    } finally {
      this.activeLoads--;
      this.loadQueue.shift()?.();
    }
  }

  /** Store verified asset bytes in the active scope, remote room, or ephemeral page. */
  async store(bytes: Uint8Array): Promise<string> {
    const scopes = this.host.scopes();
    if (!scopes) return this.ephemeral.putAsset(EPHEMERAL_SCOPE, bytes);
    const state = scopes.state();
    if (!state.current) throw new Error('No document is open yet. Try importing the image again.');
    return scopes.putAsset(bytes);
  }

  /** Read verified asset bytes from the active scope, remote room, or ephemeral page. */
  async read(hash: string): Promise<Uint8Array | null> {
    assertAssetHash(hash);
    const scopes = this.host.scopes();
    if (!scopes) return this.ephemeral.getAsset(EPHEMERAL_SCOPE, hash);
    const state = scopes.state();
    if (!state.current) return null;
    return scopes.getAsset(hash);
  }

  /** Supply verified PNG bytes to the engine for `hash`, skipping duplicates in this session. */
  async supply(hash: string, bytes: Uint8Array): Promise<void> {
    assertAssetHash(hash);
    const token = this.captureToken();
    if (this.supplied.has(hash)) return;
    const reply = await this.host.command({
      op: 'image_asset',
      hash,
      png: encodeBase64(bytes),
    });
    if (reply && reply.ok === false) {
      throw new Error(reply.error ?? `Engine rejected image asset ${hash}.`);
    }
    if (this.isCurrent(token)) this.supplied.add(hash);
  }

  reset() {
    this.sessionEpoch++;
    this.supplied.clear();
    this.inflight.clear();
    this.scanning = undefined;
  }

  sync(): Promise<void> {
    if (this.scanning) return this.scanning;
    const token = this.captureToken();
    const run = this.host.command({ op: 'image_demand', source: null }).then(async hashes => {
      if (this.isCurrent(token)) await Promise.all(hashes.map(hash => this.hydrateHash(hash, token)));
    }).catch(error => {
      if (this.isCurrent(token)) console.warn('[image] could not list image assets', error);
    }).finally(() => { if (this.scanning === run) this.scanning = undefined; });
    return this.scanning = run;
  }

  hydrateHash(hash: string, token = this.captureToken()): Promise<boolean> {
    const existing = this.inflight.get(hash);
    if (existing) return existing;
    const task = this.withLoadSlot(async () => {
      if (!this.isCurrent(token) || this.supplied.has(hash)) return this.supplied.has(hash);
      const bytes = await this.read(hash);
      if (!bytes || !this.isCurrent(token)) return false;
      if (this.supplied.has(hash)) return true;
      await this.supply(hash, bytes);
      return true;
    }).catch(error => {
      if (this.isCurrent(token)) console.warn(`[image] could not hydrate asset ${hash}`, error);
      return false;
    }).finally(() => {
      if (this.inflight.get(hash) === task) this.inflight.delete(hash);
    });
    this.inflight.set(hash, task);
    return task;
  }

  private async prepareImage(file: File, decode: (file: File) => Promise<Uint8Array>) {
    const token = this.captureToken();
    const bytes = await decode(file);
    if (!this.isCurrent(token)) throw new Error(DOCUMENT_CHANGED_ERROR);
    const hash = await this.store(bytes);
    if (!this.isCurrent(token)) throw new Error(DOCUMENT_CHANGED_ERROR);
    await this.supply(hash, bytes);
    if (!this.isCurrent(token)) throw new Error(DOCUMENT_CHANGED_ERROR);
    const name = file.name.replace(/\.[^.]+$/, '').trim() || 'Image';
    return { hash, name };
  }

  /** 2D placement goes through normal canvas paste, with only a reference. */
  async dropImage(file: File): Promise<string> {
    const { hash, name } = await this.prepareImage(file, decodeDropInWorker);
    return JSON.stringify({ iron_image: 1, hash, name });
  }

  /** Decode, store/upload (awaited before editing), supply to engine, and
   *  commit `import_image_plane` referencing only the verified content hash. */
  async importPlane(composition: string, file: File): Promise<string> {
    const { hash, name } = await this.prepareImage(file, decodeImagePlaneBytes);
    const result = await this.host.command({
      op: 'import_image_plane',
      composition,
      name,
      hash,
    });
    if (result?.ok === false || !result?.id) {
      throw new Error(result?.error ?? 'Image import did not return a node id.');
    }
    return result.id;
  }

}

async function defaultLoader(): Promise<ImageAssetLoader> {
  const { controllerManager } = await import('../controller-manager.svelte');
  return controllerManager.docClient.imageAssets;
}

export async function importImagePlane(composition: string, file: File, loader?: ImageAssetLoader): Promise<string> {
  return (loader ?? await defaultLoader()).importPlane(composition, file);
}

// A drop owns its worker so a timeout can cancel even a stuck HEIC decode
// without cancelling any chat attachments.
async function decodeDropInWorker(file: File): Promise<Uint8Array> {
  const worker = new Worker(new URL('../model/image-processing.worker.ts', import.meta.url), { type: 'module' });
  let timeout: ReturnType<typeof setTimeout> | undefined;
  try {
    return await new Promise<Uint8Array>((resolve, reject) => {
      timeout = setTimeout(() => reject(new Error('Image conversion took too long.')), 30_000);
      const failed = () => reject(new Error('Could not decode this image.'));
      worker.onerror = worker.onmessageerror = failed;
      worker.onmessage = ({ data }) => {
        if (data.png) resolve(data.png);
        else reject(new Error(data.error || 'Could not decode this image.'));
      };
      worker.postMessage({ id: 0, drop: true, file });
    });
  } finally {
    clearTimeout(timeout);
    worker.terminate();
  }
}

export async function droppedImageText(file: File): Promise<string> {
  return (await defaultLoader()).dropImage(file);
}
