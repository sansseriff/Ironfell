/** Shared chat & narrative UI helpers (URL safety, Enter-to-send, narrative layout mode). */

export type NarrativeMode = 'authoring' | 'hybrid' | 'exploration';

export function narrativeMode(value: string | null): NarrativeMode {
  return value === 'hybrid' || value === 'exploration' ? value : 'authoring';
}

export function safeChatUrl(value: string, image = false): string | null {
  try {
    const url = new URL(value);
    return (image ? ['https:'] : ['https:', 'http:', 'mailto:']).includes(url.protocol) && !url.username && !url.password ? url.href : null;
  } catch { return null; }
}

export function shouldSubmit(event: Pick<KeyboardEvent, 'key' | 'isComposing' | 'repeat' | 'shiftKey' | 'altKey'> & { keyCode?: number }): boolean {
  return event.key === 'Enter' && !event.isComposing && event.keyCode !== 229 && !event.repeat && !event.shiftKey && !event.altKey;
}
