// Live-room presence for the views (mission M1): who else is here, and what
// this client tells them. Ephemeral: it goes through `doc.scopes.presence`
// (runtime/presence.ts), never the document, its log or undo. Only in a room,
// only the active view's camera and cursor, at most 15 updates a second and
// nothing when unchanged. The views share one subscription (`usePresence`).
import { controllerManager } from "../controller-manager.svelte";
import type { Peer, PresenceState } from "../runtime/presence";
import { sameView, type Camera, type Point } from "./presence_map";

const doc = controllerManager.docClient;
const MIN_MS = 1000 / 15;

/** The room's other clients, and the one this client follows (opt-in). */
export const presence: { peers: Peer[]; following: number | null } = $state({ peers: [], following: null });

const local: PresenceState = { selection: [], view: null, cursor: null };
let source: string | null = null;
let sent = "";
let last = 0;
let timer: ReturnType<typeof setTimeout> | undefined;

const hub = () => (doc.scope.room ? doc.scopes?.presence ?? null : null);

function flush() {
  timer = undefined;
  const h = hub();
  const text = JSON.stringify(local);
  if (!h || text === sent) return;
  sent = text;
  last = performance.now();
  h.update(JSON.parse(text));
}

function schedule() {
  timer ??= setTimeout(flush, Math.max(0, last + MIN_MS - performance.now()));
}

/** The active view's camera and the cursor over it, in composition units. */
export function publishView(panel: string, view: Camera | null, cursor: Point | null) {
  source = panel;
  if (!sameView(local.view, view)) local.view = view && { composition: view.composition, x: view.x, y: view.y, zoom: view.zoom };
  local.cursor = cursor && { x: cursor.x, y: cursor.y };
  schedule();
}

/** A view that stops being active (or closes) stops speaking for this client. */
export function releaseView(panel: string) {
  if (source !== panel) return;
  source = null;
  local.view = local.cursor = null;
  schedule();
}

export const follow = (client: number | null) => void (presence.following = client);

let users = 0, stop: (() => void) | null = null;

/** Called by each mounted view; the first subscribes, the last unsubscribes. */
export function usePresence(): () => void {
  if (users++ === 0) {
    stop = $effect.root(() => {
      const room = $derived(!!doc.scope.room);
      $effect(() => {
        const h = room ? doc.scopes?.presence : null;
        if (!h) return;
        sent = ""; // a (re)joined room hears this client's state again
        schedule();
        const off = h.subscribe((peers) => {
          presence.peers = peers;
          if (presence.following !== null && !peers.some((p) => p.client === presence.following)) presence.following = null;
        });
        return () => {
          off();
          presence.peers = [];
          presence.following = null;
        };
      });
      $effect(() => {
        local.selection = [...doc.selection];
        schedule();
      });
    });
  }
  return () => {
    if (--users > 0) return;
    stop?.();
    stop = null;
  };
}
