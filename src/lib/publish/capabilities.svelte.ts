import type { Component } from 'svelte';

import type { MenuItem } from '../components/binder/RowMenu.svelte';
import { fetchAppCapabilities, resetAppCapabilitiesCache } from '../ipc/capabilities';
import type { BinderNode } from '../ipc/types/BinderNode';
import type { PublishNodeCue } from '../ipc/types/PublishNodeCue';

class PublishCapabilities {
  enabled = $state(false);
  linked = $state(false);
  titlebarBtn = $state.raw<Component<{ inert?: boolean; tabindex?: number }> | null>(null);
  compileCard = $state.raw<Component<{ onopen: () => void }> | null>(null);
  storyboardItem = $state.raw<Component<{ onclose: () => void }> | null>(null);
  nodeCue: ((id: string) => PublishNodeCue | null) | null = null;
  binderMenu: ((node: BinderNode) => MenuItem[]) | null = null;
  titlebarLabel: (() => string) | null = null;
  openSheet: (() => void) | null = null;
  refresh: (() => void) | null = null;
  #asked = false;

  async init(): Promise<void> {
    if (this.#asked) return;
    this.#asked = true;
    try {
      const { publish } = await fetchAppCapabilities();
      this.enabled = Boolean(publish);
    } catch {
      this.enabled = false;
    }
  }

  reset(): void {
    this.#asked = false;
    resetAppCapabilitiesCache();
    this.enabled = false;
    this.linked = false;
    this.titlebarBtn = null;
    this.compileCard = null;
    this.storyboardItem = null;
    this.nodeCue = null;
    this.binderMenu = null;
    this.titlebarLabel = null;
    this.openSheet = null;
    this.refresh = null;
  }
}

export const publishCapabilities = new PublishCapabilities();
