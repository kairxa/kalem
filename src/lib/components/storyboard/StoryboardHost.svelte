<script lang="ts">
  import type { Component } from 'svelte';
  import type { BinderNode } from '../../ipc';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { defaultComicMode } from '../../storyboard/defaultMode';

  type WorkbenchProps = { doc: BinderNode };
  type StoreHandle = { mode: 'script' | 'storyboard' | 'read'; activeDocId: string | null; reset: () => void };

  let { doc }: { doc: BinderNode | null } = $props();

  let anchor = $state<HTMLSpanElement | null>(null);
  let Workbench = $state<Component<WorkbenchProps> | null>(null);
  let store = $state<StoreHandle | null>(null);
  let lastSession = -1;

  const activeDoc = $derived(doc?.doc_type === 'comic' ? doc : null);
  const wantStudio = $derived.by(() => {
    if (!activeDoc) return false;
    const fmt = activeDoc.comic?.format ?? project.info?.storyboard?.format ?? 'manga';
    return defaultComicMode(fmt, ui.focus, ui.comicScriptIntent === activeDoc.id) === 'storyboard';
  });
  const fullMode = $derived(
    Boolean(activeDoc && (store && store.activeDocId === activeDoc.id ? store.mode !== 'script' : wantStudio)),
  );

  $effect(() => {
    const sess = project.session;
    if (store && lastSession !== -1 && lastSession !== sess) {
      store.reset();
    }
    lastSession = sess;
  });

  $effect(() => {
    if (!activeDoc) return;
    if (Workbench && store) return;
    let alive = true;
    void (async () => {
      const { default: Comp } = await import('./StoryboardWorkbench.svelte');
      const { storyboardStore } = await import('../../storyboard/store.svelte');
      if (!alive) return;
      Workbench = Comp;
      store = storyboardStore;
    })();
    return () => {
      alive = false;
    };
  });

  $effect(() => {
    if (!activeDoc && doc && ui.comicScriptIntent === doc.id) {
      ui.comicScriptIntent = null;
    }
  });

  $effect(() => {
    ui.comicFullMode = fullMode;
    return () => {
      ui.comicFullMode = false;
    };
  });

  $effect(() => {
    const sec = anchor?.closest('section.write') as HTMLElement | null;
    if (!sec) return;
    if (activeDoc) sec.dataset.comic = '1';
    else delete sec.dataset.comic;
    if (fullMode) sec.dataset.comicFull = '1';
    else delete sec.dataset.comicFull;
    return () => {
      delete sec.dataset.comic;
      delete sec.dataset.comicFull;
    };
  });
</script>

<span class="sb-anchor" bind:this={anchor} hidden></span>
{#if activeDoc && Workbench}
  <Workbench doc={activeDoc} />
{/if}

<style>
  :global(.write[data-comic-full] > .scroller),
  :global(.write[data-comic-full] > .meter-slot) {
    display: none;
  }
</style>
