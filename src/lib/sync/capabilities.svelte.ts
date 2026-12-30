import type { Component } from 'svelte';

import { fetchAppCapabilities, resetAppCapabilitiesCache } from '../ipc/capabilities';
import type { SyncPreview } from '../ipc/types/SyncPreview';
import { localeState } from '../i18n/locale.svelte';

class Capabilities {
  sync = $state(false);
  preview = $state.raw<SyncPreview>();
  get previewCopy() {
    return this.preview?.[localeState.current === 'id' ? 'id' : 'en'];
  }
  pill = $state.raw<Component | null>(null);
  banner = $state.raw<Component<{ inert: boolean; hidden: boolean }> | null>(null);
  onlineHistoryBound = $state(false);
  #asked = false;

  async init(): Promise<void> {
    if (this.#asked) return;
    this.#asked = true;
    try {
      const { sync, preview } = await fetchAppCapabilities();
      this.sync = sync;
      this.preview = preview;
    } catch {
      this.sync = false;
    }
  }

  reset(): void {
    this.#asked = false;
    resetAppCapabilitiesCache();
    this.sync = false;
    this.preview = undefined;
    this.pill = null;
    this.banner = null;
    this.onlineHistoryBound = false;
  }
}

export const capabilities = new Capabilities();
