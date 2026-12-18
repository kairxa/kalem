import type { Component } from 'svelte';

import type { BinderNode } from '../ipc/types/BinderNode';
import type { PublishDeleteQuoteLinkOutcome } from '../ipc/types/PublishDeleteQuoteLinkOutcome';
import type { PublishNodeCue } from '../ipc/types/PublishNodeCue';
import type { PublishQuoteLinkInput } from '../ipc/types/PublishQuoteLinkInput';
import type { PublishQuoteLinkOutcome } from '../ipc/types/PublishQuoteLinkOutcome';
import type { MenuItem } from '../components/binder/RowMenu.svelte';
import type { PublishHooks, PublishQuoteTarget } from '../publish-hooks';
import { publishCapabilities } from './capabilities.svelte';

export const publishHooks: PublishHooks = {
  get enabled(): boolean {
    return publishCapabilities.enabled;
  },
  get isLinked(): boolean {
    return publishCapabilities.enabled && publishCapabilities.linked;
  },
  get settingsLabel(): string | null {
    return publishCapabilities.enabled ? 'Publish' : null;
  },
  get titlebarLabel(): string | null {
    if (!publishCapabilities.enabled) return null;
    return publishCapabilities.titlebarLabel?.() ?? 'Publish';
  },
  get titlebarButton(): Component<{ inert?: boolean; tabindex?: number }> | null {
    return publishCapabilities.enabled ? publishCapabilities.titlebarBtn : null;
  },
  get compileDiscoveryCard(): Component<{ onopen: () => void }> | null {
    return publishCapabilities.enabled ? publishCapabilities.compileCard : null;
  },
  get storyboardMenuItem(): Component<{ onclose: () => void }> | null {
    return publishCapabilities.enabled ? publishCapabilities.storyboardItem : null;
  },
  settingsSection(): Promise<Component> | null {
    if (!publishCapabilities.enabled) return null;
    return import('./components/PublishSettingsSection.svelte').then((m) => m.default as Component);
  },
  nodeCue(id: string): PublishNodeCue | null {
    if (!publishCapabilities.enabled || !publishCapabilities.nodeCue) return null;
    return publishCapabilities.nodeCue(id);
  },
  binderMenuItems(node: BinderNode): MenuItem[] {
    if (!publishCapabilities.enabled || !publishCapabilities.binderMenu) return [];
    return publishCapabilities.binderMenu(node);
  },
  quoteTarget(docId: string | null): PublishQuoteTarget | null {
    if (!publishCapabilities.enabled || !publishCapabilities.quoteTarget) return null;
    return publishCapabilities.quoteTarget(docId);
  },
  async createQuoteLink(input: PublishQuoteLinkInput): Promise<PublishQuoteLinkOutcome> {
    if (!publishCapabilities.enabled || !publishCapabilities.createQuoteLink) {
      return {
        kind: 'error',
        error: {
          code: 'quote_links_unsupported',
          message: 'Publish is not available.',
          retry_after_secs: null,
          chapter_titles: [],
          hard_stop: false,
        },
      };
    }
    return publishCapabilities.createQuoteLink(input);
  },
  async deleteQuoteLink(quoteId: string): Promise<PublishDeleteQuoteLinkOutcome> {
    if (!publishCapabilities.enabled || !publishCapabilities.deleteQuoteLink) {
      return {
        kind: 'error',
        error: {
          code: 'quote_links_unsupported',
          message: 'Publish is not available.',
          retry_after_secs: null,
          chapter_titles: [],
          hard_stop: false,
        },
      };
    }
    return publishCapabilities.deleteQuoteLink(quoteId);
  },
  async openLiveUrl(url?: string): Promise<void> {
    if (publishCapabilities.enabled && publishCapabilities.openLiveUrl) {
      await publishCapabilities.openLiveUrl(url);
    }
  },
  openSheet(): void {
    if (publishCapabilities.enabled) publishCapabilities.openSheet?.();
  },
  refresh(): void {
    publishCapabilities.refresh?.();
  },
  start(): Promise<void> {
    return publishCapabilities.init().then(() => {
      if (publishCapabilities.enabled) {
        void import('./runtime.svelte').then(({ startPublishRuntime }) => startPublishRuntime(publishCapabilities));
      }
    });
  },
};
