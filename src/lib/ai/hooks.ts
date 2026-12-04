import type { Component } from 'svelte';
import type { AiHooks } from '../ai-hooks';
import { ui } from '../stores/ui.svelte';

export const aiHooks: AiHooks = {
  flavour: 'ai',
  settingsSection: () => import('./components/AiSettings.svelte').then((m) => m.default as Component),
  start: () => {
    void import('./start')
      .then((m) => m.start())
      .catch((e: unknown) => ui.report(e));
  },
  editionLabel: () => import('./i18n').then((m) => m.ta('ai.about.withAi')),
  settingsLabel: 'AI',
};
