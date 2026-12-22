/** Where an agent is in its setup, shared by the first-run page, Settings and the chat. */
import type { AgentClient } from './client.svelte';
import type { ProviderId, ProviderStatus } from './protocol';

/** The CLI has to be installed, or replaced because this version cannot run here. */
export const needsInstall = (p: ProviderStatus): boolean => !p.installed || p.compatibility?.status === 'broken';
export const needsSignIn = (p: ProviderStatus): boolean => !needsInstall(p) && p.auth?.status === 'signed-out';
export const needsSetup = (p: ProviderStatus): boolean => needsInstall(p) || needsSignIn(p);
/** Known to be ready: checked, and signed in (a registry agent signs in through itself). */
export const isReady = (p: ProviderStatus): boolean => !p.checking && !needsSetup(p) && (p.auth?.status === 'signed-in' || p.driver === 'acp-registry');

/** The host an address opens, for a button that says where it goes. */
export function hostOf(url: string | undefined): string {
  try { return url ? new URL(url).hostname.replace(/^www\./, '') : ''; } catch { return ''; }
}

/** The agent whose setup is already under way, so a page opened part way through shows it. */
export function settingUp(agents: AgentClient): ProviderId | null {
  const { authFlow, installJob } = agents.setup;
  if (authFlow && ['starting', 'waiting', 'verifying'].includes(authFlow.status)) return authFlow.provider;
  return installJob && (installJob.status === 'running' || installJob.status === 'failed') ? installJob.provider : null;
}

/** Look again when the person comes back to the window: they may have installed or signed in elsewhere. */
export function recheckOnFocus(agents: AgentClient): () => void {
  let last = Date.now();
  const onFocus = () => {
    if (Date.now() - last < 5000 || agents.connection.status !== 'connected') return;
    last = Date.now();
    void agents.probeProviders();
  };
  window.addEventListener('focus', onFocus);
  return () => window.removeEventListener('focus', onFocus);
}
