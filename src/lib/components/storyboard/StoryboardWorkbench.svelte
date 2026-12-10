<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { setComicExtension } from '../../editor/setup';
  import { comicEditorExtension } from '../../editor/extensions/comic';
  import type { BinderNode } from '../../ipc';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { PageSide } from '../../ipc/types/PageSide';
  import { codex } from '../../stores/codex.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { layoutStoryboard, parseStoryboard } from '../../storyboard/index';
  import { storyboardStore } from '../../storyboard/store.svelte';
  import ChapterSheetDialog from './ChapterSheetDialog.svelte';
  import ComicPdfDialog from './ComicPdfDialog.svelte';
  import RefreshRoughsDialog from './RefreshRoughsDialog.svelte';
  import ScriptCompanion from './ScriptCompanion.svelte';
  import StoryboardBar from './StoryboardBar.svelte';
  import StoryboardBoard from './StoryboardBoard.svelte';
  import StoryboardRead from './StoryboardRead.svelte';

  let { doc }: { doc: BinderNode } = $props();

  onMount(() => {
    setComicExtension(comicEditorExtension);
    void storyboardStore.ensureListening();
  });

  onDestroy(() => {
    ui.comicPageBudget = null;
  });

  const defaults = $derived(project.info?.storyboard);
  const format = $derived<ComicFormat>(doc.comic?.format ?? defaults?.format ?? 'manga');
  const firstSide = $derived<PageSide>(
    doc.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right'),
  );
  const firstFolio = $derived(doc.comic?.first_folio ?? 1);
  const pageTarget = $derived(doc.comic?.page_target ?? defaults?.page_target ?? 16);

  const codexNames = $derived(
    codex.entries
      .filter((e) => e.kind === 'character')
      .flatMap((e) => [e.title, ...e.aliases.filter((a) => !a.disabled).map((a) => a.text)]),
  );

  const body = $derived.by(() => {
    void editorSession.docRev;
    return editorSession.bodyOf(doc.id) ?? '';
  });

  const parsed = $derived(parseStoryboard(body, codexNames));
  const spreadLayout = $derived(layoutStoryboard(parsed, format, firstSide, firstFolio, pageTarget));
  const selectedBlock = $derived(
    parsed.blocks[storyboardStore.selectedBlock ?? 0] ?? parsed.blocks[0] ?? null,
  );
  const selectedFolio = $derived.by(() => {
    if (!selectedBlock) return '';
    for (const row of spreadLayout.rows) {
      for (const slot of row.slots) {
        if (slot.kind === 'block' && slot.block_index === selectedBlock.index) {
          return slot.folio_start === slot.folio_end
            ? `p. ${slot.folio_start}`
            : `pp. ${slot.folio_start}–${slot.folio_end}`;
        }
      }
    }
    return '';
  });

  $effect(() => {
    ui.comicPageBudget = pageTarget > 0 ? { pages: spreadLayout.page_count, target: pageTarget } : null;
  });

  $effect(() => {
    let close: (() => void) | null = null;
    if (storyboardStore.pdfOpen) close = () => { storyboardStore.pdfOpen = false; };
    else if (storyboardStore.sheetOpen) close = () => { storyboardStore.sheetOpen = false; };
    else if (storyboardStore.refreshOpen) close = () => { storyboardStore.refreshOpen = false; };
    else if (storyboardStore.layoutOpen) close = () => { storyboardStore.layoutOpen = false; };
    ui.comicDialogClose = close;
    return () => {
      if (close && ui.comicDialogClose === close) ui.comicDialogClose = null;
    };
  });

  $effect(() => {
    const exit = storyboardStore.mode === 'read'
      ? () => { storyboardStore.mode = 'script'; }
      : null;
    ui.comicReadExit = exit;
    return () => {
      if (exit && ui.comicReadExit === exit) ui.comicReadExit = null;
    };
  });
</script>

<StoryboardBar
  docId={doc.id}
  {format}
  {firstSide}
  {firstFolio}
  {pageTarget}
  totalPages={spreadLayout.page_count}
/>

{#if storyboardStore.mode === 'script'}
  <ScriptCompanion docId={doc.id} docPath={doc.path} block={selectedBlock} folioLabel={selectedFolio} />
{:else}
  <div class="sb-surface" data-testid="storyboard-surface">
    {#if storyboardStore.mode === 'storyboard'}
      {#key doc.id}
        <StoryboardBoard docId={doc.id} docPath={doc.path} {body} {parsed} {spreadLayout} />
      {/key}
    {:else}
      <StoryboardRead docPath={doc.path} {parsed} {spreadLayout} />
    {/if}
  </div>
{/if}

{#if storyboardStore.refreshOpen}
  <RefreshRoughsDialog
    docId={doc.id}
    {parsed}
    onclose={() => (storyboardStore.refreshOpen = false)}
  />
{/if}

{#if storyboardStore.sheetOpen}
  <ChapterSheetDialog
    docId={doc.id}
    title={doc.title}
    {parsed}
    {spreadLayout}
    onclose={() => (storyboardStore.sheetOpen = false)}
  />
{/if}

{#if storyboardStore.pdfOpen}
  <ComicPdfDialog
    docId={doc.id}
    title={doc.title}
    onclose={() => (storyboardStore.pdfOpen = false)}
  />
{/if}

<style>
  :global(.write[data-comic]) {
    display: flex;
    flex-direction: column;
  }
  :global(.write[data-comic] > .scroller) {
    position: relative;
    inset: auto;
    flex: 1 1 auto;
    min-height: 0;
  }
  :global(.write[data-comic-full] > .scroller) {
    display: none;
  }
  .sb-surface {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
</style>
