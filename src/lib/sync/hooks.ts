import type { Component } from 'svelte';

import type { SyncHooks } from '../sync-hooks';
import { capabilities } from './capabilities.svelte';

export const syncHooks: SyncHooks = {
  get settingsLabel(): string | null {
    return capabilities.sync ? 'Sync' : null;
  },
  get onlineHistoryAvailable(): boolean {
    return capabilities.sync && capabilities.onlineHistoryBound;
  },
  settingsSection(): Promise<Component> | null {
    if (!capabilities.sync) return null;
    return import('./components/SyncSettings.svelte').then((m) => m.default as Component);
  },
  onlineHistorySection(): Promise<Component> | null {
    if (!capabilities.sync) return null;
    return import('./components/OnlineHistoryTab.svelte').then((m) => m.default as Component);
  },
  start(): Promise<void> {
    return capabilities.init().then(() => {
      if (capabilities.sync && capabilities.preview?.ready !== false) void import('./runtime.svelte').then(({ start }) => start(capabilities));
    });
  },
};
