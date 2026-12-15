<script lang="ts">
  // Four-step agent provider setup wizard (plans/specs/native-agents.md §2, NA-4):
  // Provider -> Identity -> Config & Install -> Sign in.
  import { untrack } from 'svelte';
  import { RadioGroup } from 'bits-ui';
  import Check from '@lucide/svelte/icons/check';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import ArrowRight from '@lucide/svelte/icons/arrow-right';
  import Download from '@lucide/svelte/icons/download';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import Copy from '@lucide/svelte/icons/copy';
  import Terminal from '@lucide/svelte/icons/terminal';
  import ShieldCheck from '@lucide/svelte/icons/shield-check';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import Button from '../lib/ui/Button.svelte';
  import Select from '../lib/ui/Select.svelte';
  import TextInput from '../lib/ui/TextInput.svelte';
  import { agentClient, openExternalUrl } from './client.svelte';
  import type { ProviderId, ProviderStatus } from './protocol';

  let {
    initialProvider = 'claude',
    initialStep = 0,
    onBack,
    onDone,
    doneLabel = 'Done',
  }: {
    initialProvider?: ProviderId;
    initialStep?: number;
    onBack?: () => void;
    onDone: () => void;
    doneLabel?: string;
  } = $props();

  const agents = agentClient();
  const STEPS = ['Provider', 'Identity', 'Config', 'Sign in'] as const;

  // svelte-ignore state_referenced_locally
  let step = $state(initialStep);
  // svelte-ignore state_referenced_locally
  let providerId = $state<ProviderId>(initialProvider);
  let label = $state('');
  let defaultModel = $state('');
  let binaryPath = $state('');
  let configDir = $state('');
  let loginInput = $state('');
  let copied = $state('');
  let saving = $state(false);
  let saveError = $state('');
  let seededFor = '';

  const provider = $derived<ProviderStatus | undefined>(agents.providers.find(p => p.id === providerId));
  const authFlow = $derived(agents.setup.authFlow?.provider === providerId ? agents.setup.authFlow : null);
  // An install is per CLI, so an extra account shows its driver's install.
  const installJob = $derived(agents.setup.installJob && agents.setup.installJob.provider === (provider?.driver ?? providerId) ? agents.setup.installJob : null);
  const modelItems = $derived([
    { value: '', label: 'CLI default' },
    ...(provider?.models ?? []).map(m => ({ value: m.slug, label: m.name })),
  ]);

  // Seed draft fields ONLY when the selected provider changes (or first loads),
  // never overwriting user edits or in-progress login input on probe broadcasts.
  $effect(() => {
    const id = providerId;
    const hasProviders = agents.providers.length > 0;
    if (!hasProviders || seededFor === id) return;
    const p = untrack(() => agents.providers.find(item => item.id === id));
    if (!p) return;
    seededFor = id;
    label = p.config?.label ?? p.label;
    defaultModel = p.config?.defaultModel ?? '';
    binaryPath = p.config?.binaryPath ?? '';
    configDir = p.config?.configDir ?? '';
    loginInput = '';
    saveError = '';
  });

  async function saveDraft(): Promise<boolean> {
    if (saving) return false;
    saving = true;
    saveError = '';
    try {
      await agents.saveProvider(providerId, {
        label: label.trim() || undefined,
        defaultModel: defaultModel || undefined,
        binaryPath: binaryPath.trim() || undefined,
        configDir: configDir.trim() || undefined,
      });
      return true;
    } catch (error) {
      saveError = error instanceof Error ? error.message : String(error);
      return false;
    } finally {
      saving = false;
    }
  }

  async function recheckConfig() {
    await saveDraft();
  }

  async function goToStep(target: number) {
    if (saving) return;
    if (step === 2 && target !== 2) {
      const ok = await saveDraft();
      if (!ok) return;
    }
    step = target;
  }

  async function nextStep() {
    if (saving) return;
    if (step === 2) {
      const ok = await saveDraft();
      if (!ok) return;
    }
    if (step < STEPS.length - 1) step++;
    else onDone();
  }

  function prevStep() {
    if (saving) return;
    if (step > 0) step--;
    else onBack?.();
  }

  async function openSignIn(url: string) {
    try {
      await openExternalUrl(url);
    } catch (error) {
      saveError = error instanceof Error ? error.message : String(error);
    }
  }

  async function copyText(text: string, tag: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = tag;
      setTimeout(() => { if (copied === tag) copied = ''; }, 1500);
    } catch { /* clipboard unavailable */ }
  }

  const configDirHint = $derived(
    provider?.driver === 'claude' ? 'Optional CLAUDE_CONFIG_DIR (leave empty for default ~/.claude)'
    : provider?.driver === 'codex' ? 'Optional CODEX_HOME (leave empty for default ~/.codex)'
    : 'Optional GEMINI_HOME (leave empty for default profile)',
  );
</script>

<div class="wizard">
  <nav class="steps" aria-label="Setup steps">
    {#each STEPS as title, i (title)}
      <button type="button" class="step-pill" class:active={step === i} class:done={i < step} disabled={saving} onclick={() => { if (i <= step || step === 2) void goToStep(i); }}>
        <span class="num">{#if i < step}<Check size={11} strokeWidth={2.25} />{:else}{i + 1}{/if}</span>
        <span>{title}</span>
      </button>
    {/each}
  </nav>

  <div class="body">
    {#if step === 0}
      <h3>Choose an agent CLI</h3>
      <p class="sub">Iron connects to the CLI agents installed on this computer using your own logins and tools.</p>
      <RadioGroup.Root class="provider-grid" orientation="horizontal" aria-label="Agent provider" value={providerId} onValueChange={(v) => { if (v) providerId = v as ProviderId; }}>
        {#each agents.providers.filter(p => p.driver !== 'acp-registry') as item (item.id)}
          <RadioGroup.Item value={item.id} class="provider-option">
            <div class="option-head">
              <span class="option-name">{item.label}</span>
              <span class="ui-badge" class:is-ok={item.installed && item.auth?.status === 'signed-in'} class:is-warning={item.installed && item.auth?.status !== 'signed-in'}>
                {#if !item.installed}Not installed{:else if item.auth?.status === 'signed-in'}Ready{:else}Installed{/if}
              </span>
            </div>
            <p class="option-meta">
              {#if item.installed}
                v{item.version ?? 'unknown'}{#if item.runtimeSupported === false}{' · Coming soon'}{/if}
              {:else}
                Installable in step 3
              {/if}
            </p>
          </RadioGroup.Item>
        {/each}
      </RadioGroup.Root>

    {:else if step === 1}
      <h3>Identity &amp; default model</h3>
      <p class="sub">Customize how {provider?.label ?? providerId} appears in Iron and which model new chats start on.</p>
      <div class="field">
        <label for="setup-label">Display name</label>
        <TextInput id="setup-label" bind:value={label} placeholder={provider?.label ?? 'Agent'} />
      </div>
      <div class="field">
        <span class="field-label">Default model</span>
        <Select label="Default model" value={defaultModel} items={modelItems} onChange={(v) => (defaultModel = v)} />
      </div>

    {:else if step === 2}
      <h3>CLI &amp; configuration</h3>
      <p class="sub">Check that the CLI is installed and compatible, or install it directly from its official script.</p>

      <div class="status-box">
        <div class="status-row">
          <div class="status-copy">
            <strong>{provider?.installed ? `${provider.label} ${provider.version ?? ''}` : `${provider?.label ?? providerId} is not installed`}</strong>
            <span class="muted">{provider?.path ?? provider?.error ?? ''}</span>
          </div>
          <Button small variant="outline" disabled={saving} onclick={() => void recheckConfig()}>
            <RefreshCw size={13} strokeWidth={1.75} /> {saving ? 'Checking…' : 'Re-check'}
          </Button>
        </div>
        {#if provider?.compatibility?.message}
          <p class="advisory" class:danger={provider.compatibility.status === 'broken'}>
            <CircleAlert size={14} strokeWidth={1.75} /> {provider.compatibility.message}
          </p>
        {/if}

        {#if provider && !provider.installed && provider.installCommand}
          <div class="install-box">
            <div class="cmd-row">
              <code><Terminal size={12} strokeWidth={1.75} /> {provider.installCommand}</code>
              <Button small variant="outline" onclick={() => copyText(provider.installCommand!, 'cmd')}>
                <Copy size={12} strokeWidth={1.75} /> {copied === 'cmd' ? 'Copied' : 'Copy'}
              </Button>
            </div>
            <div class="install-actions">
              {#if installJob?.status === 'running'}
                <Button small variant="outline" onclick={() => agents.cancelInstall(providerId)}>Cancel install</Button>
              {:else}
                <Button small variant="primary" onclick={() => agents.installProvider(providerId)}>
                  <Download size={13} strokeWidth={1.75} /> Install {provider.label}
                </Button>
              {/if}
            </div>
            {#if installJob}
              <pre class="install-log">{installJob.output}</pre>
              {#if installJob.error}<p class="error-line">{installJob.error}</p>{/if}
            {/if}
          </div>
        {/if}
      </div>

      <div class="field">
        <label for="setup-bin">Executable path override</label>
        <TextInput id="setup-bin" bind:value={binaryPath} placeholder="Auto-detected from PATH" />
      </div>
      <div class="field">
        <label for="setup-dir">{configDirHint}</label>
        <TextInput id="setup-dir" bind:value={configDir} placeholder="Default profile" />
      </div>
      {#if saveError}<p class="error-line" role="alert">{saveError}</p>{/if}

    {:else}
      <h3>Sign in to {provider?.label ?? providerId}</h3>
      <p class="sub">Your CLI keeps ownership of its own credentials. Iron only checks sign-in status and hands off login links.</p>

      {#if !provider?.installed}
        <p class="advisory danger"><CircleAlert size={14} strokeWidth={1.75} /> Go back to Config and install {provider?.label ?? providerId} first.</p>
      {:else if provider.auth?.status === 'signed-in'}
        <div class="signed-in-box">
          <ShieldCheck size={18} strokeWidth={1.75} />
          <div>
            <strong>Signed in</strong>
            <span class="muted">{provider.auth.detail ?? 'Account verified'}</span>
          </div>
          <Button small variant="outline" onclick={() => void agents.probeProviders(providerId)}>
            <RefreshCw size={13} strokeWidth={1.75} /> Re-check
          </Button>
        </div>
      {:else}
        <div class="auth-methods">
          {#each provider.auth?.methods ?? [] as method (method.id)}
            <button type="button" class="method-btn" disabled={authFlow?.status === 'starting' || authFlow?.status === 'verifying'} onclick={() => agents.startLogin(providerId, method.id)}>
              <strong>{method.name}</strong>
              {#if method.description}<span>{method.description}</span>{/if}
            </button>
          {/each}
        </div>
      {/if}

      {#if saveError}<p class="error-line" role="alert">{saveError}</p>{/if}

      {#if authFlow}
        <div class="flow-card">
          {#if authFlow.message}<p class="flow-msg">{authFlow.message}</p>{/if}
          {#if authFlow.error}<p class="error-line">{authFlow.error}</p>{/if}
          {#if authFlow.url}
            <div class="flow-row">
              <button type="button" class="auth-link" onclick={() => void openSignIn(authFlow.url!)}>
                <ExternalLink size={13} strokeWidth={1.75} /> Open sign-in page
              </button>
              <Button small variant="outline" onclick={() => copyText(authFlow.url!, 'url')}>
                <Copy size={12} strokeWidth={1.75} /> {copied === 'url' ? 'Copied' : 'Copy link'}
              </Button>
            </div>
          {/if}
          {#if authFlow.userCode}
            <div class="code-banner">
              <span class="device-code">{authFlow.userCode}</span>
              <Button small variant="outline" onclick={() => copyText(authFlow.userCode!, 'code')}>
                <Copy size={12} strokeWidth={1.75} /> {copied === 'code' ? 'Copied' : 'Copy code'}
              </Button>
            </div>
          {/if}
          {#if authFlow.status === 'waiting' && (authFlow.acceptsCode || authFlow.acceptsApiKey)}
            <form class="submit-row" onsubmit={(e) => { e.preventDefault(); if (loginInput.trim()) agents.submitLogin(providerId, loginInput); }}>
              <TextInput
                type={authFlow.acceptsApiKey ? 'password' : 'text'}
                bind:value={loginInput}
                placeholder={authFlow.acceptsApiKey ? 'sk-...' : 'Paste one-time code'}
                aria-label={authFlow.acceptsApiKey ? 'OpenAI API key' : 'One-time sign-in code'}
              />
              <Button small variant="primary" type="submit" disabled={!loginInput.trim()}>Submit</Button>
            </form>
          {/if}
          {#if authFlow.status === 'starting' || authFlow.status === 'waiting'}
            <div class="flow-actions">
              <Button small variant="outline" onclick={() => agents.cancelLogin(providerId)}>Cancel sign-in</Button>
            </div>
          {/if}
        </div>
      {/if}
    {/if}
  </div>

  <footer class="foot">
    <Button variant="outline" onclick={prevStep} disabled={saving || (step === 0 && !onBack)}>
      <ArrowLeft size={14} strokeWidth={1.75} /> Back
    </Button>
    <span class="spacer"></span>
    {#if step < STEPS.length - 1}
      <Button variant="primary" disabled={saving} onclick={() => void nextStep()}>
        {saving ? 'Saving…' : 'Continue'} <ArrowRight size={14} strokeWidth={1.75} />
      </Button>
    {:else}
      <Button variant="primary" onclick={onDone}>{doneLabel}</Button>
    {/if}
  </footer>
</div>

<style>
  .wizard { display: flex; flex-direction: column; gap: 16px; min-height: 0; }
  .steps { display: flex; gap: 6px; flex-wrap: wrap; }
  .step-pill { display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border: 1px solid var(--border); border-radius: 999px; background: var(--bg-sunken); color: var(--fg-muted); font: inherit; font-size: var(--text-sm); cursor: pointer; }
  .step-pill:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
  .step-pill.active { border-color: var(--accent); color: var(--fg); background: color-mix(in srgb, var(--accent) 12%, var(--bg)); }
  .step-pill.done { color: var(--fg); }
  .num { display: inline-grid; place-items: center; width: 18px; height: 18px; border-radius: 50%; background: var(--border); font-size: 11px; font-weight: 600; }
  .step-pill.active .num, .step-pill.done .num { background: var(--accent); color: var(--accent-fg); }

  .body { display: flex; flex-direction: column; gap: 12px; min-height: 240px; }
  h3 { margin: 0; font-size: var(--text-lg); font-weight: 600; color: var(--fg); }
  .sub { margin: 0; font-size: var(--text-md); color: var(--fg-muted); line-height: 1.5; }
  .muted { font-size: var(--text-sm); color: var(--fg-muted); }

  .wizard :global(.provider-grid) { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 10px; }
  .wizard :global(.provider-option) { display: flex; flex-direction: column; gap: 6px; padding: 12px; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); text-align: left; font: inherit; color: var(--fg); cursor: pointer; transition: border-color 120ms ease, background 120ms ease; }
  .wizard :global(.provider-option:hover) { background: var(--hover); }
  .wizard :global(.provider-option:focus-visible) { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
  .wizard :global(.provider-option[data-state='checked']) { border-color: var(--accent); background: color-mix(in srgb, var(--accent) 10%, var(--bg-input)); }
  .option-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .option-name { font-weight: 600; font-size: var(--text-md); }
  .option-meta { margin: 0; font-size: var(--text-sm); color: var(--fg-muted); }

  .field { display: flex; flex-direction: column; gap: 5px; }
  .field label, .field-label { font-size: var(--text-sm); font-weight: 500; color: var(--fg-muted); }

  .status-box { display: flex; flex-direction: column; gap: 10px; padding: 12px; border: 1px solid var(--border); border-radius: var(--radius-lg); background: var(--bg-sunken); }
  .status-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .status-copy { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .status-copy span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .advisory { display: flex; align-items: center; gap: 6px; margin: 0; font-size: var(--text-sm); color: var(--fg-muted); }
  .advisory.danger, .error-line { color: var(--danger); margin: 0; font-size: var(--text-sm); }

  .install-box { display: flex; flex-direction: column; gap: 8px; padding-top: 8px; border-top: 1px solid var(--border); }
  .cmd-row { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 6px 8px; border-radius: var(--radius); background: var(--bg); font-family: var(--font-mono, ui-monospace, monospace); font-size: var(--text-xs); }
  .cmd-row code { display: inline-flex; align-items: center; gap: 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .install-log { margin: 0; padding: 8px 10px; max-height: 120px; overflow: auto; border-radius: var(--radius); background: var(--bg); font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }

  .signed-in-box { display: flex; align-items: center; gap: 10px; padding: 12px; border: 1px solid var(--border); border-radius: var(--radius-lg); background: var(--bg-sunken); }
  .signed-in-box > div { display: flex; flex-direction: column; flex: 1; }
  .auth-methods { display: flex; flex-direction: column; gap: 8px; }
  .method-btn { display: flex; flex-direction: column; gap: 2px; padding: 10px 12px; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); text-align: left; font: inherit; color: var(--fg); cursor: pointer; }
  .method-btn:hover:not(:disabled) { background: var(--hover); border-color: var(--accent); }
  .method-btn:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
  .method-btn span { font-size: var(--text-sm); color: var(--fg-muted); }

  .flow-card { display: flex; flex-direction: column; gap: 10px; padding: 12px; border: 1px solid var(--border-strong); border-radius: var(--radius-lg); background: var(--bg-input); }
  .flow-msg { margin: 0; font-size: var(--text-sm); color: var(--fg); }
  .flow-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .auth-link { display: inline-flex; align-items: center; gap: 6px; padding: 6px 12px; border: 0; border-radius: var(--radius); background: var(--accent); color: var(--accent-fg); font: inherit; font-size: var(--text-sm); font-weight: 500; cursor: pointer; }
  .auth-link:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
  .code-banner { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 10px 12px; border-radius: var(--radius); background: var(--bg-sunken); }
  .device-code { font-family: var(--font-mono, ui-monospace, monospace); font-size: var(--text-lg); font-weight: 700; letter-spacing: 0.08em; }
  .submit-row { display: flex; gap: 8px; align-items: center; }
  .submit-row :global(.ui-input) { flex: 1; }
  .flow-actions { display: flex; justify-content: flex-end; }

  .foot { display: flex; align-items: center; gap: 8px; padding-top: 8px; border-top: 1px solid var(--border); }
  .spacer { flex: 1; }
</style>
