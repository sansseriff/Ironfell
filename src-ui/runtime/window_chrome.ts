/**
 * The native window has no title bar: the app's own top row (the dock's tab
 * strips and the panels' header rows, all `--panel-header-h` tall) is the
 * window's top edge. This module owns what a title bar did:
 *
 * - **The corners the platform's controls take.** macOS draws its traffic
 *   lights over the top-left corner (tauri.conf.json: `titleBarStyle:
 *   Overlay`, `trafficLightPosition`, centred in the row). Windows and Linux
 *   have no decorations; Iron draws its window buttons in the top-right
 *   corner (WindowControls.svelte). Whatever reaches a corner makes room
 *   (Workspace.svelte, `fitCorners`), so any dock layout works.
 * - **Moving and zooming the window.** Empty space in the top row drags the
 *   window; a double click zooms it, as a title bar does.
 *
 * `?chrome=mac|windows|linux` previews a platform's top row, in a browser too
 * (there the window calls do nothing).
 */
import { mount } from 'svelte';
import { isNativeHost } from './native_host';

export type ChromePlatform = 'mac' | 'windows' | 'linux';

/** The reserved corners, CSS px: macOS's traffic lights (three 12 px
 *  buttons from x 14, and a gap after them); Iron's three 46 px buttons. */
const CORNERS: Record<ChromePlatform, { left: number; right: number }> = {
  mac: { left: 80, right: 0 },
  windows: { left: 0, right: 138 },
  linux: { left: 0, right: 138 },
};

/** Top-row space that is a surface, not a control: pressing it moves the
 *  window. Anything interactive inside keeps its press. */
const DRAG_SURFACES = '.dv-tabs-and-actions-container, .ui-panel-header, .view-strip, [data-top-row], [data-window-drag]';
const CONTROLS = 'button, a, input, textarea, select, label, [role="button"], [role="tab"], [role="menuitem"], [role="combobox"], [contenteditable=""], [contenteditable="true"], .dv-tab, .dv-sash, [data-no-window-drag]';

let platform: ChromePlatform | null = null;

/** The platform whose top row this page draws, or null (a browser page). */
export function chromePlatform(): ChromePlatform | null {
  return platform;
}

/** The corners to keep clear and the row's height, CSS px; null in a browser. */
export function windowCorners(): { left: number; right: number; band: number } | null {
  if (!platform) return null;
  return { ...CORNERS[platform], band: rowHeight() };
}

function rowHeight(): number {
  return parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--panel-header-h')) || 36;
}

function detect(): ChromePlatform | null {
  const asked = new URLSearchParams(location.search).get('chrome');
  if (asked === 'mac' || asked === 'windows' || asked === 'linux') return asked;
  if (!isNativeHost()) return null;
  const ua = navigator.userAgent;
  return /Mac/.test(ua) ? 'mac' : /Win/.test(ua) ? 'windows' : 'linux';
}

/** Tauri's window, when there is one. */
export function nativeWindow(): any | null {
  return (window as any).__TAURI__?.window?.getCurrentWindow?.() ?? null;
}

function onPress(e: MouseEvent) {
  if (e.button !== 0 || e.clientY >= rowHeight()) return;
  const target = e.target as Element | null;
  if (!target?.closest?.(DRAG_SURFACES) || target.closest(CONTROLS)) return;
  const win = nativeWindow();
  if (!win) return;
  e.preventDefault();
  if (e.detail === 2) void win.toggleMaximize();
  else void win.startDragging();
}

/** Once per page, before anything mounts (main.ts). */
export function startWindowChrome() {
  platform = detect();
  if (!platform) return;
  const root = document.documentElement;
  root.dataset.chrome = platform;
  root.style.setProperty('--chrome-left', `${CORNERS[platform].left}px`);
  root.style.setProperty('--chrome-right', `${CORNERS[platform].right}px`);
  document.addEventListener('mousedown', onPress);
  if (platform !== 'mac') {
    void import('../lib/WindowControls.svelte').then(({ default: WindowControls }) => {
      const host = document.createElement('div');
      document.body.appendChild(host);
      mount(WindowControls, { target: host });
    });
  }
}
