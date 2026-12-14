import type { Component } from 'svelte';

import type { BinderNode } from './ipc/types/BinderNode';
import type { PublishNodeCue } from './ipc/types/PublishNodeCue';
import type { MenuItem } from './components/binder/RowMenu.svelte';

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
  openSheet(): void;
  refresh(): void;
  start(): Promise<void>;
}
