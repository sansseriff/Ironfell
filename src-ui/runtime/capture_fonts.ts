/** A picture can itself request fonts. Only accept a frame that started and
 * finished with the same idle font set. One tracker per rendering engine. */
export class CaptureFonts {
  private pending = 0;
  private revision = 0;
  private idle = new EventTarget();

  private families = new Set<string>();

  update(pending: number, families: string[] = []) {
    const count = this.families.size;
    for (const family of families) this.families.add(family);
    if (pending === this.pending && count === this.families.size) return;
    this.pending = pending;
    this.revision++;
    if (!pending) this.idle.dispatchEvent(new Event('idle'));
  }

  async capture<T>(signal: AbortSignal, draw: () => Promise<T>): Promise<T> {
    for (;;) {
      signal.throwIfAborted();
      if (this.pending) await new Promise<void>((resolve, reject) => {
        const abort = () => reject(signal.reason);
        signal.addEventListener('abort', abort, { once: true });
        this.idle.addEventListener('idle', () => {
          signal.removeEventListener('abort', abort);
          resolve();
        }, { once: true, signal });
      });
      signal.throwIfAborted();
      if (this.pending) continue;
      const before = this.revision;
      const picture = await draw();
      signal.throwIfAborted();
      if (!this.pending && this.revision === before) return picture;
    }
  }
}
