<script lang="ts">
  import { t } from '../../i18n';
  import { open } from '../../ipc/dialog';
  import type { PageBlock } from '../../storyboard/index';
  import { storyboardStore } from '../../storyboard/store.svelte';
  import SketchThumb from './SketchThumb.svelte';

  let {
    docId,
    docPath,
    block,
    folioLabel,
  }: {
    docId: string;
    docPath: string;
    block: PageBlock | null;
    folioLabel: string;
  } = $props();

  let dragging = $state(false);
  const roughIsSketch = $derived(Boolean(block?.rough && storyboardStore.isSketchPath(block.rough.path)));
  const roughHasFile = $derived(Boolean(block?.rough && storyboardStore.hasRough(docPath, block.rough.path)));
  const roughSrc = $derived(block?.rough ? storyboardStore.roughImageSrc(docPath, block.rough.path) : null);
  const roughMissing = $derived(Boolean(block?.rough && !roughHasFile));

  async function pickRough() {
    if (!block || block.kind === 'blank') return;
    const picked = await open({
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
    });
    if (typeof picked === 'string' && picked) {
      await storyboardStore.attachRoughFromPath(docId, block.index, picked);
    }
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    if (!block || block.kind === 'blank') return;
    const files = e.dataTransfer?.files;
    if (files?.length) void storyboardStore.attachRoughFiles(docId, block.index, files);
  }
</script>

<aside
  class="sb-companion"
  class:is-drag={dragging}
  aria-label={t('storyboard.companionTitle')}
  data-testid="storyboard-companion"
  data-storyboard-drop
  ondragover={(e) => { e.preventDefault(); dragging = true; }}
  ondragleave={() => (dragging = false)}
  ondrop={onDrop}
>
  <div class="comp-head">
    <span>{folioLabel || t('storyboard.companionTitle')}</span>
    {#if block && block.kind !== 'blank'}
      <button type="button" class="comp-btn" onclick={() => void pickRough()}>
        {block.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}
      </button>
    {/if}
  </div>
  {#if roughIsSketch && roughHasFile && block?.rough}
    <SketchThumb {docPath} rawPath={block.rough.path} alt={folioLabel} maxHeight="160px" testid="companion-sketch-thumb" />
  {:else if roughSrc}
    <img class="comp-img" src={roughSrc} alt={folioLabel} />
  {:else if roughMissing}
    <div class="comp-missing">{t('storyboard.missingRough')}</div>
  {:else}
    <div class="comp-empty">{t('storyboard.dropRoughHint')}</div>
  {/if}
</aside>

<style>
  .sb-companion {
    display: none;
    flex-direction: column;
    gap: 6px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    font-family: var(--sans);
    font-size: 0.76rem;
  }
  :global(:root:not([data-platform='android'])) .sb-companion {
    display: none;
  }
  @media (max-width: 780px) {
    :global(:root:not([data-platform='android'])) .sb-companion {
      display: flex;
    }
  }
  .sb-companion.is-drag {
    outline: 2px dashed var(--akari);
    outline-offset: -2px;
  }
  .comp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .comp-btn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    padding: 3px 8px;
    cursor: pointer;
    font: inherit;
  }
  .comp-img {
    max-height: 160px;
    object-fit: contain;
    background: var(--bg-drawer);
    border-radius: 4px;
  }
  .comp-missing {
    color: var(--shu);
  }
  .comp-empty {
    color: var(--ink-3);
    padding: 8px 0;
  }
</style>
