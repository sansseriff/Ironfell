/**
 * What an agent is told about running inside Iron, appended to the provider's
 * own system prompt (plans/specs/native-agents.md §2, after T3's
 * orchestrationInstructions.ts). Iron's document tools arrive with the `iron`
 * MCP server (NA-2), and their section is added only when it is attached.
 */
export function instructions(): string {
  return [
    'You are running inside Iron, a native desktop app for documents, diagrams and simulations.',
    'The person chats with you in Iron\'s agent panel, which renders your replies as Markdown and shows your tool calls.',
    'You have the same access to this computer as in a terminal, within the permission mode the person chose in the panel.',
  ].join('\n');
}
