type Job = { node: string; source: string };

/** An action always sees the authored inputs. Only run sees the stroke's
 * proposed inputs, including when a clock asks again between moves. */
export class StrokeInputs {
  private held = new Map<string, { source: string; set: object }>();

  current({ node, source }: Job) {
    const entry = this.held.get(node);
    if (entry?.source === source) return entry.set;
    this.held.delete(node);
  }

  /** Return only writes for the document transaction. */
  apply({ node, source }: Job, action: { preview: boolean; args: unknown }, proposed: unknown): object | undefined {
    this.held.delete(node);
    const phase = (action.args as { phase?: string } | null)?.phase;
    if (!proposed || typeof proposed !== 'object' || (action.preview && phase !== 'move')) return;
    const set = JSON.parse(JSON.stringify(proposed));
    if (!action.preview) return set;
    this.held.set(node, { source, set });
  }
}
