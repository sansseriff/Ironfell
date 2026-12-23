import type { DockviewApi, DockviewGroupPanel } from 'dockview-core';
import { onMount } from 'svelte';
import { dockState } from './dock_state.svelte';

/** Whether `group`'s tab bar is the leftmost or rightmost of those showing
 *  along the window's top. The document's own controls sit there, one of
 *  each; a group with its tab bar hidden passes them on (panel-primitives.md). */
export function atTop(api: () => DockviewApi, group: () => DockviewGroupPanel, side: 'left' | 'right') {
  const state = $state({ shown: false });
  const edge = (g: DockviewGroupPanel) => {
    const r = g.element.getBoundingClientRect();
    return side === 'left' ? r.left : -r.right;
  };
  const place = () => {
    const top = api().groups.filter((g) => !g.header.hidden && g.element.getBoundingClientRect().top < 2).sort((a, b) => edge(a) - edge(b));
    state.shown = top[0]?.id === group().id;
  };
  onMount(() => {
    place();
    const d = api().onDidLayoutChange(place);
    return () => d.dispose();
  });
  $effect(() => {
    void dockState.hidden;
    place();
  });
  return state;
}
