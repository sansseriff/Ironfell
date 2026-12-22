<script lang="ts" module>
  /** What an agent is, before it is installed and has a version and an account to show. */
  const ABOUT: Record<string, string> = {
    claude: "Anthropic's coding agent",
    codex: "OpenAI's coding agent",
    antigravity: "Google's coding agent",
  };
</script>

<script lang="ts">
  // One agent as a row, and its setup inside it: Install, Sign in, and a code
  // when the vendor asks for one. After T3 Code's Welcome page
  // (WelcomeAgentSetup.tsx, MIT; third-party-licenses/t3code.txt). Pressing the
  // row's button starts the work at once, and each step starts the next, so a
  // person only does what needs them. Used by the first-run page and Settings.
  import type { Snippet } from 'svelte';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import X from '@lucide/svelte/icons/x';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Button from '../lib/ui/Button.svelte';
  import IconButton from '../lib/ui/IconButton.svelte';
  import TextInput from '../lib/ui/TextInput.svelte';
  import ProviderIcon from './ProviderIcon.svelte';
  import { agentClient, openExternalUrl } from './client.svelte';
  import { hostOf, needsInstall, needsSetup } from './setup';
  import type { ProviderStatus } from './protocol';

  let { provider, open, primary = false, onOpen, onClose, actions = undefined, children = undefined }: {
    provider: ProviderStatus;
    /** Setting up now; one row at a time, since the host runs one sign-in. */
    open: boolean;
    /** The one filled button on the page. */
    primary?: boolean;
    onOpen: () => void;
    onClose: () => void;
    /** More at the row's end, beside its state (Settings' menu). */
    actions?: Snippet;
    /** Under the row when it is not being set up (Settings' options). */
    children?: Snippet;
  } = $props();

  const agents = agentClient();
  /** The person has been sent to the sign-in page. */
  let opened = $state(false);
  const id = $derived(provider.id);
  const registry = $derived(provider.driver === 'acp-registry');
  const install = $derived(needsInstall(provider));
  const ready = $derived(!needsSetup(provider));
  const flow = $derived(agents.setup.authFlow?.provider === id ? agents.setup.authFlow : null);
  // An install is per CLI, so an extra account shows its driver's install.
  const job = $derived(agents.setup.installJob?.provider === provider.driver ? agents.setup.installJob : null);
  const installing = $derived(job?.status === 'running');
  const signingIn = $derived(flow?.status === 'starting' || flow?.status === 'waiting' || flow?.status === 'verifying');
  const methods = $derived(provider.auth?.methods ?? []);
  const host = $derived(hostOf(flow?.url) || 'the sign-in page');
  const step = $derived(install ? 0 : flow?.acceptsCode && (opened || flow.status === 'verifying') ? 2 : 1);
  const steps = $derived(flow?.acceptsCode ? 3 : 2);
  /** The person chose a program that does not run; installing would not help. */
  const badProgram = $derived(!provider.installed && !registry && !!provider.config?.binaryPath);
  /** The host runs one installer at a time. */
  const installerBusy = $derived(install && agents.setup.installJob?.status === 'running' && !installing);

  let begun = $state(false);
  let code = $state('');
  let copied = $state('');
  let copyFailed = $state(false);
  let showCommand = $state(false);
  let showMethods = $state(false);
  let error = $state('');

  const detail = $derived.by(() => {
    if (provider.checking) return 'Checking…';
    if (badProgram) return provider.error;
    if (provider.compatibility?.status === 'broken') return provider.compatibility.message ?? 'This version does not work with Iron.';
    if (registry && ready) return provider.version && `v${provider.version}`;
    if (!provider.installed) return registry ? provider.error : ABOUT[provider.driver];
    if (!ready) return 'Installed. Sign in with your own account.';
    if (provider.auth?.status !== 'signed-in') return ['Could not check its sign-in', provider.version && `v${provider.version}`].filter(Boolean).join(' · ');
    return [provider.auth.detail, provider.version && `v${provider.version}`].filter(Boolean).join(' · ');
  });

  /** Set this one up now. An install ends a sign-in left open on another; the host ends it for another sign-in. */
  function begin() {
    const other = agents.setup.authFlow;
    if (install && other && other.provider !== id && ['starting', 'waiting', 'verifying'].includes(other.status)) agents.cancelLogin(other.provider);
    onOpen();
  }
  function start() {
    begin();
    begun = false;
    error = '';
    if (install && !installing) agents.installProvider(id);
  }
  function signIn(methodId: string) {
    begun = true;
    opened = false;
    showMethods = false;
    code = '';
    error = '';
    agents.startLogin(id, methodId);
  }
  // Installed and signed out: the sign-in page gets ready by itself, once.
  $effect(() => {
    if (open && !install && !ready && !begun && !signingIn && methods.length) signIn(methods[0].id);
  });
  // Done: signed in, here or in a terminal. An agent whose login cannot be read
  // counts as ready too, so there a sign-in that failed stays to be tried again.
  const stopped = $derived(flow?.status === 'failed' || flow?.status === 'cancelled');
  $effect(() => { if (open && ready && !signingIn && (!stopped || provider.auth?.status === 'signed-in')) { begun = false; onClose(); } });

  function stop() {
    if (signingIn) agents.cancelLogin(id);
    if (installing || job?.status === 'failed') agents.cancelInstall(id);
  }
  function cancel() { stop(); begun = false; onClose(); }

  async function copy(text: string, tag: string) {
    try { await navigator.clipboard.writeText(text); } catch { return false; /* clipboard unavailable: the text is there to select */ }
    copied = tag;
    setTimeout(() => { if (copied === tag) copied = ''; }, 1500);
    return true;
  }
  async function openPage() {
    if (!flow?.url) return;
    error = '';
    try { await openExternalUrl(flow.url); opened = true; }
    catch { error = 'Could not open your browser. Open this link yourself.'; }
  }
  /** Forget the chosen program, so the agent is looked for in the usual places again. */
  function useDefault() {
    void agents.saveProvider(id, { ...provider.config, binaryPath: '' }).catch(() => { /* shown by `agents.lastError` */ });
  }
</script>

{#snippet marker(index: number)}
  {@const failed = index === step && (install ? job?.status === 'failed' : flow?.status === 'failed')}
  <span class="marker" class:done={index < step} class:current={index === step} class:failed>
    {#if index < step}<Check size={12} strokeWidth={2.5} />{:else if failed}<X size={12} strokeWidth={2.5} />{:else}{index + 1}{/if}
  </span>
{/snippet}

{#snippet others()}
  {#if methods.length > 1}
    {#if showMethods}
      <span class="methods">
        {#each methods.filter(m => m.id !== flow?.methodId) as method (method.id)}
          <Button small variant="outline" title={method.description} onclick={() => signIn(method.id)}>{method.name}</Button>
        {/each}
      </span>
    {:else}<button type="button" class="link" onclick={() => (showMethods = true)}>Other ways to sign in</button>{/if}
  {/if}
{/snippet}

<article class="agent" class:open data-provider={id}>
  <div class="row">
    <ProviderIcon driver={provider.driver} size={22} />
    <div class="text">
      <h3>{provider.label}</h3>
      {#if detail && !open}<p class:warn={badProgram || provider.compatibility?.status === 'broken'}>{detail}</p>{/if}
    </div>
    <div class="end">
      {#if open}<Button small variant="outline" onclick={cancel}>Cancel</Button>
      {:else if provider.checking}<LoaderCircle class="spin" size={14} strokeWidth={1.75} />
      {:else if ready}{#if registry || provider.auth?.status === 'signed-in'}<span class="ready"><Check size={14} strokeWidth={2} />Ready</span>{:else}<Button small variant="outline" onclick={() => { begin(); if (methods.length) signIn(methods[0].id); }}>Sign in</Button>{/if}
      {:else if badProgram}<Button small variant="outline" onclick={useDefault}>Use default</Button>
      {:else if !registry}<Button small variant={primary ? 'primary' : 'outline'} disabled={provider.runtimeSupported === false || installerBusy} title={installerBusy ? 'Another agent is being installed' : undefined} onclick={start}>{installing ? 'Installing…' : provider.compatibility?.status === 'broken' ? 'Update' : install ? 'Install' : 'Sign in'}</Button>{/if}
      {@render actions?.()}
    </div>
  </div>

  {#if open}
    <ol class="steps">
      <li aria-current={step === 0 ? 'step' : undefined}>
        {@render marker(0)}
        <div class="step">
          <h4>{install ? `Install ${provider.label}` : `Installed${provider.version ? ` · v${provider.version}` : ''}`}</h4>
          {#if install}
            {#if job?.status === 'failed'}<p class="error" role="alert">{job.error ?? 'Could not install.'}</p>
            {:else if installing || !job}<p>Running the vendor's own installer. This can take a minute.</p>
            {:else}<p>{job.status === 'cancelled' ? 'Installation stopped.' : 'Installed. Checking that it runs…'}</p>{/if}
            {#if installing}<div class="progress" role="progressbar" aria-label="Installing {provider.label}"><i></i></div>{/if}
            <div class="step-actions">
              {#if job && !installing && job.status !== 'completed'}<Button small variant="primary" onclick={() => agents.installProvider(id)}>Try again</Button>{/if}
              <button type="button" class="link" aria-expanded={showCommand} onclick={() => (showCommand = !showCommand)}>{showCommand ? 'Hide details' : 'Show details'}</button>
            </div>
            {#if showCommand}
              {#if provider.installCommand}
                <div class="command"><code>{provider.installCommand}</code><IconButton icon={copied === 'command' ? Check : Copy} size={13} label="Copy command" onclick={() => copy(provider.installCommand!, 'command')} /></div>
              {/if}
              {#if job?.output}<pre class="log">{job.output}</pre>{/if}
            {/if}
          {/if}
        </div>
      </li>

      <li class:todo={step < 1} aria-current={step === 1 ? 'step' : undefined}>
        {@render marker(1)}
        <div class="step">
          {#if step === 2}
            <h4>Opened {host} <button type="button" class="link" onclick={openPage}>Open again</button></h4>
          {:else if step < 1}
            <h4>Sign in with your account</h4>
          {:else if flow?.status === 'waiting' && flow.userCode}
            <h4>Enter this code at {host}</h4>
            <p class="code">{flow.userCode}</p>
            {#if copyFailed}<p>It could not be copied. Select it and copy it yourself.</p>{:else if opened}<p>Waiting for you to finish at {host}.</p>{/if}
            <div class="step-actions">
              <Button small variant="primary" onclick={async () => { copyFailed = !await copy(flow!.userCode!, 'code'); await openPage(); }}>{opened ? 'Open again' : `Copy code and open ${host}`}</Button>
              {@render others()}
            </div>
          {:else if flow?.status === 'waiting' && flow.acceptsApiKey}
            <h4>Paste your API key</h4>
            <p>{provider.label} stores it. Iron does not keep a copy.</p>
            <form class="entry" onsubmit={(event) => { event.preventDefault(); if (code.trim()) { agents.submitLogin(id, code.trim()); code = ''; } }}>
              <TextInput type="password" autocomplete="off" bind:value={code} placeholder="sk-…" aria-label="API key" />
              <Button variant="primary" type="submit" disabled={!code.trim()}>Finish</Button>
            </form>
            <div class="step-actions">{@render others()}</div>
          {:else if flow?.status === 'waiting' && flow.url}
            <h4>Sign in at {host}</h4>
            <p>{opened ? `Waiting for you to finish at ${host}.` : 'It opens in your browser. Come back here when you are done.'}</p>
            <div class="step-actions">
              <Button small variant={opened ? 'outline' : 'primary'} onclick={openPage}>{opened ? 'Open again' : `Open ${host}`}</Button>
              {@render others()}
            </div>
          {:else}
            <h4>Sign in to {provider.label}</h4>
            {#if flow?.status === 'failed'}<p class="error" role="alert">{flow.error ?? 'Could not sign in.'}</p>
            {:else if flow?.status === 'cancelled'}<p>Sign-in stopped.</p>
            {:else}<p>{flow?.status === 'verifying' || flow?.status === 'completed' ? 'Checking your sign-in…' : 'Getting the sign-in page ready…'}</p>{/if}
            <div class="step-actions">
              {#if (flow?.status === 'failed' || flow?.status === 'cancelled') && methods.length}<Button small variant="primary" onclick={() => signIn(flow!.methodId)}>Try again</Button>{/if}
              {@render others()}
            </div>
          {/if}
          {#if error && flow?.url}
            <p class="error" role="alert">{error}</p>
            <div class="command"><code>{flow.url}</code><IconButton icon={copied === 'url' ? Check : Copy} size={13} label="Copy link" onclick={async () => { if (await copy(flow!.url!, 'url')) { opened = true; error = ''; } }} /></div>
          {/if}
        </div>
      </li>

      {#if steps === 3}
        <li class:todo={step < 2} aria-current={step === 2 ? 'step' : undefined}>
          {@render marker(2)}
          <div class="step">
            <h4>Paste the code</h4>
            {#if step === 2}
              {#if flow?.status === 'verifying'}<p role="status">Checking your sign-in…</p>{:else}
              <p>{host} shows a code when you finish. Paste it here.</p>
              <form class="entry" onsubmit={(event) => { event.preventDefault(); if (code.trim()) { agents.submitLogin(id, code.trim()); code = ''; } }}>
                <TextInput type="password" autocomplete="off" bind:value={code} placeholder="Code from {host}" aria-label="One-time sign-in code" />
                <Button variant="primary" type="submit" disabled={!code.trim()}>Finish</Button>
              </form>
              <div class="step-actions">{@render others()}</div>
              {/if}
            {/if}
          </div>
        </li>
      {/if}
    </ol>
    {#if agents.lastError}<p class="advisory is-error" role="alert"><CircleAlert size={13} strokeWidth={1.75} />{agents.lastError}</p>{/if}
  {:else}{@render children?.()}{/if}
  {#if !open && provider.compatibility?.message && provider.compatibility.status !== 'broken' && provider.compatibility.status !== 'supported'}
    <p class="advisory"><CircleAlert size={13} strokeWidth={1.75} />{provider.compatibility.message}</p>
  {/if}
</article>

<style>
  .agent { padding: 6px 0; min-width: 0; }
  .row { display: flex; align-items: center; gap: 14px; min-height: 48px; }
  .text { flex: 1; min-width: 0; }
  h3 { margin: 0; font-size: 14px; line-height: 20px; font-weight: 500; }
  .text p { margin: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--fg-muted); font-size: var(--text-md); line-height: 18px; }
  .text p.warn { color: var(--danger); white-space: normal; }
  .end { display: flex; align-items: center; gap: 6px; flex: none; }
  .end :global(.ui-button) { min-width: 64px; }
  .ready { display: inline-flex; align-items: center; gap: 5px; color: var(--ok); font-size: var(--text-md); font-weight: 500; }
  .advisory { display: flex; align-items: center; gap: 6px; margin: 0 0 6px 36px; color: var(--fg-muted); font-size: var(--text-md); }
  .advisory :global(svg) { flex: none; color: var(--warning); }

  .advisory.is-error, .advisory.is-error :global(svg) { color: var(--danger); }
  .end :global(.spin) { margin-right: 0; color: var(--fg-faint); animation: row-spin 1s linear infinite; }
  @keyframes row-spin { to { transform: rotate(360deg); } }

  .steps { display: grid; margin: 4px 0 14px 36px; }
  li { position: relative; display: flex; gap: 12px; padding-bottom: 16px; }
  li:last-child { padding-bottom: 0; }
  /* The line that joins one step to the next. */
  li:not(:last-child)::after { content: ''; position: absolute; left: 9.5px; top: 23px; bottom: 3px; width: 1px; background: var(--border-strong); }
  li.todo { color: var(--fg-faint); }
  .marker { display: grid; place-items: center; flex: none; width: 20px; height: 20px; border: 1px solid var(--border-strong); border-radius: 50%; color: var(--fg-muted); font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
  .marker.current { border-color: var(--fg); background: var(--fg); color: var(--bg); font-weight: 600; }
  .marker.done { border-color: transparent; background: color-mix(in srgb, var(--ok) 14%, transparent); color: var(--ok); }
  .marker.failed { border-color: transparent; background: color-mix(in srgb, var(--danger) 14%, transparent); color: var(--danger); }
  .step { flex: 1; min-width: 0; font-size: var(--text-lg); line-height: 20px; }
  h4 { margin: 0; font-size: inherit; line-height: inherit; font-weight: 500; }
  .step p { margin: 1px 0 0; color: var(--fg-muted); }
  .step p.error { color: var(--danger); overflow-wrap: anywhere; }
  .step p.code { margin: 6px 0 2px; color: var(--fg); font-family: var(--font-mono); font-size: 24px; line-height: 32px; letter-spacing: 0.08em; user-select: all; }
  .step-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin-top: 10px; }
  .step-actions:empty { display: none; }
  .methods { display: flex; flex-wrap: wrap; gap: 6px; }
  .link { padding: 0; border: 0; border-radius: var(--radius-sm); background: none; color: var(--fg-muted); font: inherit; font-size: var(--text-md); font-weight: 400; text-decoration: underline; text-decoration-color: var(--border-strong); text-underline-offset: 3px; cursor: pointer; }
  .link:hover { color: var(--fg); text-decoration-color: currentColor; }
  h4 .link { margin-left: 8px; }
  .entry { display: flex; gap: 8px; max-width: 400px; margin-top: 10px; }
  .entry :global(.ui-input) { flex: 1; background: var(--bg-input); }
  .entry :global(.ui-input:not(:focus)) { border-color: var(--border-strong); }
  .command { display: flex; align-items: center; gap: 6px; margin-top: 10px; padding: 4px 4px 4px 11px; border-radius: var(--radius); background: var(--bg-sunken); }
  .command code { flex: 1; min-width: 0; overflow-x: auto; scrollbar-width: none; white-space: nowrap; font-family: var(--font-mono); font-size: var(--text-md); }
  .log { margin: 6px 0 0; padding: 8px 11px; max-height: 120px; overflow: auto; border-radius: var(--radius); background: var(--bg-sunken); color: var(--fg-muted); font-family: var(--font-mono); font-size: var(--text-sm); line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; }
  .progress { width: 200px; max-width: 100%; height: 3px; margin-top: 12px; overflow: hidden; border-radius: var(--radius-full); background: var(--active); }
  .progress i { display: block; width: 35%; height: 100%; border-radius: inherit; background: var(--accent); animation: installing 1.4s ease-in-out infinite; }
  @keyframes installing { from { transform: translateX(-100%); } to { transform: translateX(290%); } }
  @media (max-width: 480px) { .steps { margin-left: 0; } }
</style>
