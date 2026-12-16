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
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Bot from '@lucide/svelte/icons/bot';
  import { Collapsible } from 'bits-ui';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import type { Component } from 'svelte';
  import ChatMarkdown from '../chat/ChatMarkdown.svelte';
  import RequestCard from './RequestCard.svelte';
  import type { Item, RequestResponse } from './protocol';

  let { item, respond }: { item: Item; respond: (requestId: string, response: RequestResponse) => void } = $props();

  const ICONS: Record<string, Component<any>> = { Bash: Terminal, Write: FilePen, Edit: FilePen, MultiEdit: FilePen, NotebookEdit: FilePen, Read: FileText, Grep: Search, Glob: Search, WebFetch: Globe, WebSearch: Globe, Task: Bot, Agent: Bot };

  /** One line saying what a tool call is for: its command, path or query. */
  function summary(input: unknown): string {
    if (!input || typeof input !== 'object') return '';
    const record = input as Record<string, unknown>;
    for (const key of ['description', 'command', 'file_path', 'path', 'pattern', 'url', 'query', 'prompt', 'composition', 'title', 'name', 'document', 'script']) {
      if (typeof record[key] === 'string' && record[key]) return (record[key] as string).trim().split('\n')[0];
    }
    return '';
  }
  const pretty = (value: unknown) => typeof value === 'string' ? value : JSON.stringify(value, null, 2);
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
    <Collapsible.Root class="agent-row">
      <Collapsible.Trigger class="agent-row-trigger quiet"><ChevronRight size={12} strokeWidth={1.75} /><span>Thinking</span></Collapsible.Trigger>
      <Collapsible.Content><pre class="detail prose">{item.text}</pre></Collapsible.Content>
    </Collapsible.Root>
  {/if}
{:else if item.kind === 'tool'}
  {@const Icon = ICONS[item.name] ?? Wrench}
  <Collapsible.Root class="agent-row {item.parentId ? 'nested' : ''}">
    <Collapsible.Trigger class="agent-row-trigger">
      <ChevronRight size={12} strokeWidth={1.75} />
      {#if item.status === 'running'}<LoaderCircle class="spin" size={13} strokeWidth={1.75} />{:else if item.status === 'failed'}<CircleAlert class="failed" size={13} strokeWidth={1.75} />{:else}<Icon size={13} strokeWidth={1.75} />{/if}
      <span class="tool-name">{item.name.replace(/^mcp__([^_]+)__/, '$1 · ')}</span>
      <span class="tool-summary">{summary(item.input)}</span>
    </Collapsible.Trigger>
    <Collapsible.Content>
      <pre class="detail">{pretty(item.input)}</pre>
      {#if item.output}<pre class="detail" class:error={item.status === 'failed'}>{item.output}</pre>{/if}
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
  .user-row { display: flex; justify-content: flex-end; margin: 8px 0 14px; }
  .user-message { max-width: min(80%, 560px); padding: 9px 14px; background: var(--bg-sunken); border-radius: var(--radius-xl); }
  .user-message p { white-space: pre-wrap; overflow-wrap: anywhere; font-size: var(--text-lg); line-height: 1.55; margin: 0; }
  .assistant { padding: 0 4px; min-width: 0; }
  .nested { padding-left: 16px; border-left: 2px solid var(--border); }
  :global(.agent-row) { margin: 2px 0; min-width: 0; }
  :global(.agent-row.nested) { margin-left: 4px; padding-left: 12px; border-left: 2px solid var(--border); }
  :global(.agent-row-trigger) {
    display: flex; align-items: center; gap: 6px; width: 100%; min-width: 0; padding: 4px 4px; border: 0; border-radius: var(--radius);
    background: transparent; font: inherit; font-size: var(--text-sm); color: var(--fg); cursor: pointer; text-align: left;
  }
  :global(.agent-row-trigger:hover) { background: var(--hover); }
  :global(.agent-row-trigger:focus-visible) { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: -2px; }
  :global(.agent-row-trigger > svg:first-child) { flex: none; color: var(--fg-faint); transition: transform 150ms ease; }
  :global(.agent-row-trigger[data-state='open'] > svg:first-child) { transform: rotate(90deg); }
  :global(.agent-row-trigger.quiet) { color: var(--fg-muted); }
  :global(.agent-row-trigger .spin) { animation: spin 1s linear infinite; color: var(--fg-muted); }
  :global(.agent-row-trigger .failed) { color: var(--danger); }
  .tool-name { flex: none; font-weight: 500; }
  .tool-summary { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--fg-muted); font-family: var(--font-mono, ui-monospace, monospace); font-size: var(--text-xs); }
  .detail { margin: 4px 0 6px 22px; padding: 8px 10px; max-height: 260px; overflow: auto; background: var(--bg-sunken); border-radius: var(--radius); font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }
  .detail.prose { font-family: inherit; color: var(--fg-muted); }
  .error { color: var(--danger); }
  .notice { margin: 6px 4px; font-size: var(--text-md); color: var(--fg-muted); }
  .info-card, .html-card { margin: 8px 0; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); overflow: hidden; }
  .card-head { padding: 7px 12px; border-bottom: 1px solid var(--border); font-size: var(--text-sm); font-weight: 600; color: var(--fg); background: var(--bg-sunken); }
  .card-body { padding: 8px 12px; }
  .html-frame { display: block; width: 100%; border: 0; background: #fff; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { :global(.agent-row-trigger .spin) { animation: none; } }
</style>
