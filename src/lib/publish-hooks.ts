import type { Component } from 'svelte';

import type { BinderNode } from './ipc/types/BinderNode';
import type { PublishDeleteQuoteLinkOutcome } from './ipc/types/PublishDeleteQuoteLinkOutcome';
import type { PublishNodeCue } from './ipc/types/PublishNodeCue';
import type { PublishQuoteLinkInput } from './ipc/types/PublishQuoteLinkInput';
import type { PublishQuoteLinkOutcome } from './ipc/types/PublishQuoteLinkOutcome';
import type { MenuItem } from './components/binder/RowMenu.svelte';

export interface PublishQuoteTarget {
  readonly slug: string;
  readonly nodeId: string;
  readonly isFree: boolean;
  readonly customDomain: string | null;
}

export interface PublishHooks {
  readonly enabled: boolean;
  readonly isLinked: boolean;
  readonly settingsLabel: string | null;
  readonly titlebarLabel: string | null;
  readonly titlebarButton: Component<{ inert?: boolean; tabindex?: number }> | null;
  readonly compileDiscoveryCard: Component<{ onopen: () => void }> | null;
  readonly storyboardMenuItem: Component<{ onclose: () => void }> | null;
  settingsSection(): Promise<Component> | null;
  nodeCue(id: string): PublishNodeCue | null;
  binderMenuItems(node: BinderNode): MenuItem[];
  quoteTarget(docId: string | null): PublishQuoteTarget | null;
  createQuoteLink(input: PublishQuoteLinkInput): Promise<PublishQuoteLinkOutcome>;
  deleteQuoteLink(quoteId: string): Promise<PublishDeleteQuoteLinkOutcome>;
  openLiveUrl(url?: string): Promise<void>;
  openSheet(): void;
  refresh(): void;
  start(): Promise<void>;
}
