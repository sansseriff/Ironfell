<script lang="ts">
  // One thing an agent did in a turn (src-ui/agent/protocol.ts): the
  // person's message, the agent's reply and reasoning, a tool call with its
  // output, an approval or question waiting on the person, or a notice.
  import Terminal from '@lucide/svelte/icons/terminal';
  import FilePen from '@lucide/svelte/icons/file-pen';
  import FileText from '@lucide/svelte/icons/file-text';
  import Search from '@lucide/svelte/icons/search';
  import Globe from '@lucide/svelte/icons/globe';
  import Wrench from '@lucide/svelte/icons/wrench';
  import Eye from '@lucide/svelte/icons/eye';
  import Undo from '@lucide/svelte/icons/undo-2';
  import BookOpen from '@lucide/svelte/icons/book-open';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import Brain from '@lucide/svelte/icons/brain';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Bot from '@lucide/svelte/icons/bot';
  import { Collapsible } from 'bits-ui';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import type { Component } from 'svelte';
  import ChatMarkdown from '../chat/ChatMarkdown.svelte';
  import RequestCard from './RequestCard.svelte';
  import { toolInput, toolLabel } from './labels';
  import type { Item, RequestResponse } from './protocol';

  let { item, respond }: { item: Item; respond: (requestId: string, response: RequestResponse) => void } = $props();

  const ICONS: Record<string, Component<any>> = {
    Bash: Terminal, Write: FilePen, Edit: FilePen, MultiEdit: FilePen, NotebookEdit: FilePen, Read: FileText, Grep: Search, Glob: Search,
    WebFetch: Globe, WebSearch: Globe, Task: Bot, Agent: Bot,
    mcp__iron__iron_run: PencilRuler, mcp__iron__iron_capture: Eye, mcp__iron__iron_help: BookOpen, mcp__iron__iron_undo: Undo,
  };
  const HTML_CSP_META = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:;">`;
  function sandboxedHtml(raw: string): string {
    // Only splice after an anchored leading preamble (doctype/html/head) so comments,
    // <header>, or <script> tags earlier in the markup can never bypass or misplace the CSP.
    const match = raw.match(/^\s*(?:<!doctype[^>"']*>\s*)?(?:<html(?:\s[^>"']*)?>\s*)?(?:<head(?:\s[^>"']*)?>)?/i);
    const at = match ? match[0].length : 0;
    return `${raw.slice(0, at)}${HTML_CSP_META}${raw.slice(at)}`;
  }
</script>

{#if item.kind === 'user'}
  <div class="user-row"><div class="user-message"><p>{item.text}</p></div></div>
{:else if item.kind === 'assistant'}
  {#if item.text}<div class="assistant" class:nested={!!item.parentId}><ChatMarkdown text={item.text} /></div>{/if}
{:else if item.kind === 'reasoning'}
  {#if item.text}
    <Collapsible.Root class="agent-row {item.parentId ? 'nested' : ''}">
      <Collapsible.Trigger class="agent-row-trigger"><Brain size={14} strokeWidth={1.75} /><span class="tool-name">Thought it through</span><span class="fill"></span><ChevronRight class="chevron" size={13} strokeWidth={1.75} /></Collapsible.Trigger>
      <Collapsible.Content><p class="detail prose">{item.text}</p></Collapsible.Content>
    </Collapsible.Root>
  {/if}
{:else if item.kind === 'tool'}
  {@const Icon = ICONS[item.name] ?? Wrench}
  {@const label = toolLabel(item.name, item.input, item.status === 'running')}
  {@const input = toolInput(item.input)}
  <Collapsible.Root class="agent-row {item.parentId ? 'nested' : ''}">
    <Collapsible.Trigger class="agent-row-trigger" data-tool={item.name}>
      {#if item.status === 'running'}<LoaderCircle class="spin" size={14} strokeWidth={1.75} />{:else if item.status === 'failed'}<CircleAlert class="failed" size={14} strokeWidth={1.75} />{:else}<Icon size={14} strokeWidth={1.75} />{/if}
      <span class="tool-name">{label.verb}</span>
      <span class="tool-summary fill" class:code={label.code}>{label.subject}</span>
      {#if item.status === 'failed'}<span class="failed-note">Failed</span>{/if}
      <ChevronRight class="chevron" size={13} strokeWidth={1.75} />
    </Collapsible.Trigger>
    <Collapsible.Content>
      <div class="detail">
        {#if input}<pre>{input}</pre>{/if}
        {#if item.output}<pre class="output" class:error={item.status === 'failed'}>{item.output}</pre>{/if}
      </div>
    </Collapsible.Content>
  </Collapsible.Root>
{:else if item.kind === 'request'}
  <RequestCard {item} {respond} />
{:else if item.kind === 'card'}
  <section class="info-card" aria-label={item.title ?? 'Message card'}>
    {#if item.title}<header class="card-head">{item.title}</header>{/if}
    <div class="card-body"><ChatMarkdown text={item.markdown} /></div>
  </section>
{:else if item.kind === 'html'}
  <section class="html-card" aria-label={item.title ?? 'HTML view'}>
    {#if item.title}<header class="card-head">{item.title}</header>{/if}
    <iframe class="html-frame" title={item.title ?? 'Agent visual'} sandbox="allow-scripts" srcdoc={sandboxedHtml(item.html)} style:height={`${item.height ?? 280}px`}></iframe>
  </section>
{:else if item.kind === 'notice'}
  <p class="notice" class:error={item.level === 'error'}>{item.text}</p>
{/if}

<style>
  .user-row { display: flex; justify-content: flex-end; margin: 20px 0 16px; }
  .user-message { max-width: min(86%, 560px); padding: 8px 14px; background: var(--bg-sunken); border-radius: var(--radius-xl); }
  .user-message p { white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-lg); line-height: 1.55; margin: 0; }
  .assistant { min-width: 0; margin: 12px 0; }
  .nested { padding-left: 14px; border-left: 1px solid var(--border-strong); }
  :global(.agent-row) { min-width: 0; }
  :global(.agent-row.nested) { margin-left: 7px; padding-left: 12px; border-left: 1px solid var(--border-strong); }
  :global(.agent-row-trigger) {
    display: flex; align-items: center; gap: 8px; width: calc(100% + 12px); min-width: 0; min-height: 26px; margin: 0 -6px; padding: 2px 6px; border: 0; border-radius: var(--radius);
    background: transparent; font: inherit; font-size: var(--text-md); color: var(--fg-muted); cursor: pointer; text-align: left;
  }
  :global(.agent-row-trigger:hover) { background: var(--hover); }
  :global(.agent-row-trigger > svg) { flex: none; color: var(--fg-faint); }
  :global(.agent-row-trigger .chevron) { opacity: 0; transition: transform 160ms var(--ease-out), opacity 120ms ease; }
  :global(.agent-row-trigger:is(:hover, :focus-visible, [data-state='open']) .chevron) { opacity: 1; }
  :global(.agent-row-trigger[data-state='open'] .chevron) { transform: rotate(90deg); }
  :global(.agent-row-trigger .spin) { animation: agent-spin 1s linear infinite; color: var(--fg-muted); }
  :global(.agent-row-trigger .failed) { color: var(--danger); }
  .tool-name { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--fg); }
  .fill { flex: 1; }
  .tool-summary { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tool-summary.code { font-family: var(--font-mono); font-size: var(--text-sm); }
  .failed-note { flex: none; color: var(--danger); font-size: var(--text-sm); }
  .detail { margin: 5px 0 8px 22px; max-height: 280px; overflow: auto; background: var(--bg-sunken); border-radius: var(--radius); font-size: var(--text-sm); line-height: 1.5; }
  .detail pre { margin: 0; padding: 8px 10px; font-family: var(--font-mono); white-space: pre-wrap; overflow-wrap: anywhere; }
  .detail .output { border-top: 1px solid var(--border); color: var(--fg-muted); }
  .detail .output.error { color: var(--danger); }
  .detail.prose { padding: 8px 10px; white-space: pre-wrap; overflow-wrap: anywhere; color: var(--fg-muted); font-size: var(--text-md); }
  .notice { margin: 10px 0; font-size: var(--text-md); color: var(--fg-muted); }
  .notice.error { color: var(--danger); }
  .info-card, .html-card { margin: 12px 0; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); overflow: hidden; }
  .card-head { padding: 9px 12px; border-bottom: 1px solid var(--border); font-size: var(--text-md); font-weight: 600; color: var(--fg); }
  .card-body { padding: 10px 12px; }
  .html-frame { display: block; width: 100%; border: 0; background: #fff; }
  @keyframes -global-agent-spin { to { transform: rotate(360deg); } }
</style>
