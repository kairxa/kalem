import type { Component } from 'svelte';

import type { BinderNode } from '../ipc/types/BinderNode';
import type { MenuItem } from '../components/binder/RowMenu.svelte';
import type { publishCapabilities as PublishCapabilitiesType } from './capabilities.svelte';
import { tp } from './i18n';
import { publishQuoteLinks } from './quoteLinks.svelte';
import { publishStore } from './store.svelte';
import PublishCompileCard from './components/PublishCompileCard.svelte';
import PublishStoryboardMenuItem from './components/PublishStoryboardMenuItem.svelte';
import PublishTitlebarBtn from './components/PublishTitlebarBtn.svelte';

function binderItemsFor(node: BinderNode): MenuItem[] {
  if (!publishStore.isLinked || node.kind !== 'doc') return [];
  if (node.doc_type === 'comic') {
    return [
      {
        id: 'publish-open-studio',
        label: tp('publish.binder.openInStudio'),
        separator: true,
        run: () => void publishStore.openStudio(),
      },
    ];
  }
  const cue = publishStore.nodeCue(node.id);
  const items: MenuItem[] = [];
  if (cue === 'live' || cue === 'edited') {
    items.push({
      id: 'publish-update-chapter',
      label: tp('publish.binder.updateChapter'),
      separator: true,
      run: () => publishStore.openSheet(node.id, 'publish'),
    });
    items.push({
      id: 'publish-takedown-chapter',
      label: tp('publish.binder.takeDownChapter'),
      run: () => publishStore.openSheet(node.id, 'takedown'),
    });
  } else {
    items.push({
      id: 'publish-chapter',
      label: tp('publish.binder.publishChapter'),
      separator: true,
      run: () => publishStore.openSheet(node.id, 'publish'),
    });
  }
  return items;
}

export async function startPublishRuntime(caps: typeof PublishCapabilitiesType): Promise<void> {
  caps.titlebarBtn = PublishTitlebarBtn as Component<{ inert?: boolean; tabindex?: number }>;
  caps.compileCard = PublishCompileCard as Component<{ onopen: () => void }>;
  caps.storyboardItem = PublishStoryboardMenuItem as Component<{ onclose: () => void }>;
  caps.nodeCue = (id: string) => publishStore.nodeCue(id);
  caps.binderMenu = binderItemsFor;
  caps.titlebarLabel = () => tp('publish.titlebar.label');
  caps.quoteTarget = (docId: string | null) => publishStore.quoteTarget(docId);
  caps.createQuoteLink = (input) => publishQuoteLinks.create(input);
  caps.deleteQuoteLink = (quoteId) => publishQuoteLinks.remove(quoteId);
  caps.openLiveUrl = (url?: string) => publishStore.openLiveUrl(url);
  caps.openSheet = () => publishStore.openSheet();
  caps.refresh = () => publishStore.onProjectChanged();
  $effect.root(() => {
    $effect(() => {
      caps.linked = publishStore.isLinked;
    });
  });
  await publishStore.startListeners();
}
