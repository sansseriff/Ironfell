/**
 * The document's problems, as the engine last reported them (the `problems`
 * event, src/document_bridge/problems.rs): how many causes stand, and which
 * compositions hold one. The tabs mark those compositions and the Settings
 * button shows the count; the list itself is read on request (`problems`),
 * in Settings → Developer → Problems.
 */
export const problems: { causes: number; compositions: string[]; revision: number } = $state({ causes: 0, compositions: [], revision: 0 });

/** One cause, as the `problems` engine call gives it. */
export type ProblemCause = {
  kind: string;
  node: string;
  /** The authored node that stands for it (an instance, for a part of its expansion). */
  shown: string;
  /** What to select to show it: `shown`, or an entity's picture. */
  select: string;
  name: string | null;
  type: string | null;
  composition: string | null;
  composition_name: string | null;
  /** For a binding, the leaf that failed (`args.xs`). */
  leaf: string | null;
  message: string;
  /** How many nodes fail because they read it. */
  readers: number;
  reader_nodes: string[];
  line: string;
};
