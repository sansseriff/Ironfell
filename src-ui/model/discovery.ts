/**
 * The SDK's self-description in code mode (`iron.help`, `capabilities`, `search`,
 * `describe`, `examples`), read from the contract the prompt sends (IRON_D_TS,
 * IDIOMS) so it can never disagree with it. Which entries exist and where each one's
 * text lies in IRON_D_TS is found by the TypeScript parser at build time
 * (scripts/generate-sdk-discovery.ts); here we only slice.
 */
import { IDIOMS, IRON_D_TS } from './code-prompt';
import { SDK_ENTRIES, SDK_SOURCE_HASH } from './discovery.generated';

export type Span = [start: number, end: number, indent?: number];

import { sdkSourceHash } from './sdk-hash';
export { sdkSourceHash };

export function createDiscovery(
  source: string,
  rawEntries: Record<string, (string | Span)[]>,
  expectedHash: string,
  idioms = IDIOMS,
) {
  if (sdkSourceHash(source) !== expectedHash) throw new Error('IRON_D_TS changed: run bun scripts/generate-sdk-discovery.ts');

  const entries = new Map(Object.entries(rawEntries).map(([name, parts]) => [name, parts.map((part) => {
    if (typeof part === 'string') return part;
    const text = source.slice(part[0], part[1]);
    return part[2] ? text.replaceAll(`\n${' '.repeat(part[2])}`, '\n') : text;
  }).join('\n')]));

  function search(query: string) {
    const words = query.trim().toLowerCase().split(/\s+/);
    return [...entries].filter(([name, text]) => words.every((word) => `${name} ${text}`.toLowerCase().includes(word)))
      .map(([name]) => name);
  }

  return {
    help: () => 'Use iron.index() for roots, await iron.view(id) for structure, iron.search(topic) for names, iron.describe(name) for signatures, iron.examples(topic) for idioms. Write via await iron.tx() and await tx.commit().',
    capabilities: () => [...entries.keys()],
    search,
    describe: (name: string) => entries.get(name) ?? `Unknown SDK entry: ${name}. Matches: ${search(name).join(', ') || 'none'}`,
    examples: (topic = '') => idioms.split(/\n(?=\/\/ ---- IDIOM )/).filter((example) => example.toLowerCase().includes(topic.toLowerCase())),
  };
}

export const discovery = createDiscovery(IRON_D_TS, SDK_ENTRIES, SDK_SOURCE_HASH, IDIOMS);
