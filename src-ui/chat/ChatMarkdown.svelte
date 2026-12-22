<script lang="ts">
  import { marked, type Token, type Tokens } from 'marked';
  import { safeChatUrl } from './conversation';
  import ChatImage from './ChatImage.svelte';
  import CodeBlock from './CodeBlock.svelte';

  let { text }: { text: string } = $props();
  const tokens = $derived(marked.lexer(text));
</script>

{#snippet inline(items: Token[])}
  {#each items as token}
    {#if token.type === 'strong'}<strong>{@render inline(token.tokens ?? [])}</strong>
    {:else if token.type === 'em'}<em>{@render inline(token.tokens ?? [])}</em>
    {:else if token.type === 'del'}<del>{@render inline(token.tokens ?? [])}</del>
    {:else if token.type === 'codespan'}<code>{token.text}</code>
    {:else if token.type === 'br'}<br />
    {:else if token.type === 'link'}
      {@const href = safeChatUrl(token.href)}
      {#if href}<a {href} target="_blank" rel="noopener noreferrer">{@render inline(token.tokens ?? [])}</a>{:else}<span>{@render inline(token.tokens ?? [])}</span>{/if}
    {:else if token.type === 'image'}<ChatImage src={token.href} alt={token.text} />
    {:else if 'tokens' in token && token.tokens}{@render inline(token.tokens)}
    {:else}{'text' in token ? token.text : token.raw}{/if}
  {/each}
{/snippet}

{#snippet blocks(items: Token[])}
  {#each items as token}
    {#if token.type === 'heading'}<svelte:element this={`h${Math.min(6, Math.max(1, token.depth))}`}>{@render inline(token.tokens ?? [])}</svelte:element>
    {:else if token.type === 'paragraph'}<p>{@render inline(token.tokens ?? [])}</p>
    {:else if token.type === 'code'}<CodeBlock text={token.text} lang={token.lang} />
    {:else if token.type === 'blockquote'}<blockquote>{@render blocks(token.tokens ?? [])}</blockquote>
    {:else if token.type === 'list'}
      {@const list = token as Tokens.List}
      <svelte:element this={list.ordered ? 'ol' : 'ul'} start={list.ordered ? Number(list.start) || 1 : undefined}>
        {#each list.items as item}<li>{#if item.task}<span aria-label={item.checked ? 'Completed' : 'Not completed'}>{item.checked ? '[x] ' : '[ ] '}</span>{/if}{@render blocks(item.tokens)}</li>{/each}
      </svelte:element>
    {:else if token.type === 'table'}
      {@const table = token as Tokens.Table}
      <div class="table"><table><thead><tr>{#each table.header as cell}<th>{@render inline(cell.tokens)}</th>{/each}</tr></thead><tbody>{#each table.rows as row}<tr>{#each row as cell}<td>{@render inline(cell.tokens)}</td>{/each}</tr>{/each}</tbody></table></div>
    {:else if token.type === 'hr'}<hr />
    {:else if token.type === 'html'}<p class="literal">{token.raw}</p>
    {:else if token.type === 'text'}{@render inline(token.tokens ?? [{ type: 'text', raw: token.raw, text: token.text }])}
    {:else if token.type !== 'space' && token.type !== 'def'}<p>{token.raw}</p>{/if}
  {/each}
{/snippet}

<div class="chat-markdown">{@render blocks(tokens)}</div>

<style>
  .chat-markdown { font-size: var(--text-lg); line-height: 1.6; overflow-wrap: anywhere; min-width: 0; }
  .chat-markdown > :global(:first-child) { margin-top: 0; }
  .chat-markdown > :global(:last-child) { margin-bottom: 0; }
  .chat-markdown :global(p) { margin: 0 0 10px; }
  .chat-markdown :global(:is(h1, h2, h3, h4, h5, h6)) { margin: 20px 0 6px; font-size: var(--text-lg); font-weight: 600; line-height: 1.4; }
  .chat-markdown :global(h1) { font-size: 1.25em; }
  .chat-markdown :global(h2) { font-size: 1.125em; }
  .chat-markdown :global(strong) { font-weight: 600; }
  .chat-markdown :global(a) { color: var(--accent); text-decoration: underline; text-decoration-color: color-mix(in srgb, currentColor 35%, transparent); text-underline-offset: 3px; }
  .chat-markdown :global(a:hover) { text-decoration-color: currentColor; }
  .chat-markdown :global(:not(pre) > code) { font-family: var(--font-mono); font-size: .9em; background: var(--bg-sunken); padding: 1.5px 5px; border-radius: var(--radius-sm); }
  .chat-markdown :global(blockquote) { border-left: 2px solid var(--border-strong); margin: 12px 0; padding-left: 12px; color: var(--fg-muted); }
  /* app.css resets every list's markers. */
  .chat-markdown :global(ul), .chat-markdown :global(ol) { padding-left: 20px; margin: 8px 0 12px; list-style: disc; }
  .chat-markdown :global(ol) { list-style: decimal; }
  .chat-markdown :global(li) { margin: 3px 0; padding-left: 2px; }
  .chat-markdown :global(li::marker) { color: var(--fg-faint); }
  .chat-markdown :global(li > :is(ul, ol)) { margin: 2px 0; }
  .chat-markdown :global(hr) { margin: 18px 0; border: 0; border-top: 1px solid var(--border); }
  .table { overflow-x: auto; margin: 12px 0; }
  table { border-collapse: collapse; width: 100%; font-size: var(--text-md); font-variant-numeric: tabular-nums; }
  th, td { border-bottom: 1px solid var(--border); padding: 7px 12px 7px 0; text-align: left; vertical-align: top; }
  th { border-bottom-color: var(--border-strong); color: var(--fg-muted); font-weight: 500; }
  .literal { white-space: pre-wrap; color: var(--fg-muted); }
</style>
