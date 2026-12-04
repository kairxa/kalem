import { mount } from 'svelte';

let mounted: Promise<void> | null = null;

export function showPanel(): Promise<void> {
  mounted ??= import('./components/AiPanel.svelte').then((m) => {
    mount(m.default, { target: document.body });
  });
  return mounted;
}
