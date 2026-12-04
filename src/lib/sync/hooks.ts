import type { Component } from 'svelte';

import type { SyncHooks } from '../sync-hooks';
import { capabilities } from './capabilities.svelte';

export const syncHooks: SyncHooks = {
  get settingsLabel(): string | null {
    return capabilities.sync ? 'Sync' : null;
  },
  settingsSection(): Promise<Component> | null {
    if (!capabilities.sync) return null;
    return import('./components/SyncSettings.svelte').then((m) => m.default as Component);
  },
  start(): Promise<void> {
    return capabilities.init().then(() => {
      if (capabilities.sync && capabilities.preview?.ready !== false) void import('./runtime.svelte').then(({ start }) => start(capabilities));
    });
  },
};
