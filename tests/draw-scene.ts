// What a list of shapes is drawn as: each one's leaves by name, or an error in words.
import { wire } from '../src-ui/model/live';
export function drawn(scene: unknown, o: { actions?: Record<string, unknown>; tokens?: [string, unknown][] } = {}): Record<string, any>[] {
  const m = wire(() => ({ scene, actions: o.actions }) as any, { _ui: { tokens: o.tokens ?? [] } }), f = m.flush();
  if (f.errors) throw new Error(f.errors[0]);
  return [...m.records.values()];
}
