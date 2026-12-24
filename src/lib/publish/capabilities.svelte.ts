import type { Component } from 'svelte';

import type { MenuItem } from '../components/binder/RowMenu.svelte';
import { fetchAppCapabilities, resetAppCapabilitiesCache } from '../ipc/capabilities';
import type { BinderNode } from '../ipc/types/BinderNode';
import type { PublishDeleteQuoteLinkOutcome } from '../ipc/types/PublishDeleteQuoteLinkOutcome';
import type { PublishNodeCue } from '../ipc/types/PublishNodeCue';
import type { PublishQuoteLinkInput } from '../ipc/types/PublishQuoteLinkInput';
import type { PublishQuoteLinkOutcome } from '../ipc/types/PublishQuoteLinkOutcome';
import type { PublishQuoteTarget } from '../publish-hooks';

class PublishCapabilities {
  enabled = $state(false);
  syncEnabled = $state(false);
  linked = $state(false);
  titlebarBtn = $state.raw<Component<{ inert?: boolean; tabindex?: number }> | null>(null);
  compileCard = $state.raw<Component<{ onopen: () => void }> | null>(null);
  storyboardItem = $state.raw<Component<{ onclose: () => void }> | null>(null);
  nodeCue = $state.raw<((id: string) => PublishNodeCue | null) | null>(null);
  binderMenu = $state.raw<((node: BinderNode) => MenuItem[]) | null>(null);
  titlebarLabel = $state.raw<(() => string) | null>(null);
  quoteTarget = $state.raw<((docId: string | null) => PublishQuoteTarget | null) | null>(null);
  createQuoteLink = $state.raw<((input: PublishQuoteLinkInput) => Promise<PublishQuoteLinkOutcome>) | null>(null);
  deleteQuoteLink = $state.raw<((quoteId: string) => Promise<PublishDeleteQuoteLinkOutcome>) | null>(null);
  openLiveUrl = $state.raw<((url?: string) => Promise<void>) | null>(null);
  openSheet = $state.raw<(() => void) | null>(null);
  refresh = $state.raw<(() => void) | null>(null);
  #asked = false;

  async init(): Promise<void> {
    if (this.#asked) return;
    this.#asked = true;
    try {
      const { publish, sync } = await fetchAppCapabilities();
      this.enabled = Boolean(publish);
      this.syncEnabled = Boolean(sync);
    } catch {
      this.enabled = false;
      this.syncEnabled = false;
    }
  }

  reset(): void {
    this.#asked = false;
    resetAppCapabilitiesCache();
    this.enabled = false;
    this.syncEnabled = false;
    this.linked = false;
    this.titlebarBtn = null;
    this.compileCard = null;
    this.storyboardItem = null;
    this.nodeCue = null;
    this.binderMenu = null;
    this.titlebarLabel = null;
    this.quoteTarget = null;
    this.createQuoteLink = null;
    this.deleteQuoteLink = null;
    this.openLiveUrl = null;
    this.openSheet = null;
    this.refresh = null;
  }
}

export const publishCapabilities = new PublishCapabilities();
