import type { DocumentCommand, EngineRequest } from '../src-ui/runtime/protocol.generated';
const valid: DocumentCommand = { op: 'table_edit', table: '#1', verb: 'merge', cells: '["#2"]' };
// @ts-expect-error Unknown operation must fail before reaching a host.
const unknown: DocumentCommand = { op: 'missing' };
// @ts-expect-error Named command arguments must have the engine's types.
const wrong: DocumentCommand = { op: 'next_ids', n: 'two' };
// @ts-expect-error A text event needs both selection offsets.
const incomplete: EngineRequest = { ty: 'textInput', text: 'hello' };
void [valid, unknown, wrong, incomplete];

import type { UiEvent, CommandReply } from '../src-ui/runtime/protocol';
// @ts-expect-error Text edit notifications require the selection and caret.
const badEvent: UiEvent = { ty: 'textEdit', active: true, node: '#1', text: 'hello' };
// @ts-expect-error A successful serialized reply must carry its result.
const missingResult: CommandReply = { ty: 'documentView', requestId: 1, ok: true };
// @ts-expect-error Applied/complete do not promise pixels have been presented.
const badAck: CommandReply = { ty: 'documentCall', requestId: 1, text: '{}', ack: 'rendered' };
void [badEvent, missingResult, badAck];

import type { CodeHost } from '../src-ui/model/code-tools';
import type { ScopeEngine } from '../src-ui/runtime/scopes';

async function checkReads(code: CodeHost, scope: ScopeEngine) {
  const views = await code.command({ op: 'scene_views', include_items: true, model_id: null });
  const group: string = views[0].group;
  // @ts-expect-error View membership belongs to a placement, not the model status.
  void views[0].busy;
  // @ts-expect-error The scene filter takes a model ID or null.
  await code.command({ op: 'scene_views', include_items: true, model_id: 1 });
  const log = await scope.command({ op: 'scope_log', since: 1 });
  // @ts-expect-error A pending install has no replay log.
  if (log.pending) void log.ndjson;
  // @ts-expect-error The scope engine cannot perform SDK transactions.
  await scope.command({ op: 'tx_apply', instance: 'A', request: { label: 'test', intents: [], expect_version: null } });
  return group;
}
void checkReads;

import type { ReplyOf } from '../src-ui/runtime/protocol.generated';
declare function send<C extends DocumentCommand>(c: C): Promise<ReplyOf<C>>;
async function inferredReplies() {
  const hashes: string[] = await send({ op: 'image_demand', source: null });
  // @ts-expect-error The caller cannot choose a reply shape.
  await send<number>({ op: 'image_demand', source: null });
  const layout = await send({ op: 'spatial_query', query: { in: '#1', report: [800, 600] } });
  // @ts-expect-error A layout report has no ray hits.
  layout[0].distance;
  const hit = await send({ op: 'spatial_query', query: { in: '#1', point: [10, 20] } });
  // @ts-expect-error A 2D hit has no triangle.
  hit[0].triangle;
  const plan = await send({ op: 'tx_plan', instance: 'A', intents: [] });
  if (plan.ok) {
    // @ts-expect-error A plan has no committed aliases.
    void plan.aliases;
    return [hashes, layout.overlapCount, hit[0].sceneItem, plan.operations];
  }
}
void inferredReplies;
