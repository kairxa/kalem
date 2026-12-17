<script lang="ts">
  import { t } from '../../i18n';
  import { open } from '../../ipc/dialog';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import { mobile } from '../../mobile/hooks.svelte';
  import { isMobileOs } from '../../platform';
  import { deskRoom, hasWideMargin } from '../../stores/media.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { PageBlock } from '../../storyboard/index';
  import { aspectRatioCss, storyboardStore } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';
  import SketchThumb from './SketchThumb.svelte';

  let {
    docId,
    docPath,
    format,
    block,
    folioLabel,
    expanded = $bindable(false),
    bodyOnly = false,
  }: {
    docId: string;
    docPath: string;
    format: ComicFormat;
    block: PageBlock | null;
    folioLabel: string;
    expanded?: boolean;
    bodyOnly?: boolean;
  } = $props();

  const android = isMobileOs();
  let dragging = $state(false);

  const visible = $derived(
    !hasWideMargin() || deskRoom.tight || deskRoom.settingsDocked || mobile.isCompact,
  );
  const collapsed = $derived(!expanded || mobile.kbOpen);
  const roughIsSketch = $derived(Boolean(block?.rough && storyboardStore.isSketchPath(block.rough.path)));
  const roughHasFile = $derived(Boolean(block?.rough && storyboardStore.hasRough(docPath, block.rough.path)));
  const roughSrc = $derived(block?.rough ? storyboardStore.roughImageSrc(docPath, block.rough.path) : null);
  const roughMissing = $derived(Boolean(block?.rough && !roughHasFile));
  const aspect = $derived(aspectRatioCss(format, block?.kind === 'spread'));

  async function pickRough(): Promise<void> {
    if (!block || block.kind === 'blank') return;
    const picked = await open({
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
    });
    if (typeof picked === 'string' && picked) {
      await storyboardStore.attachRoughFromPath(docId, block.index, picked);
    }
  }

  function onDrop(e: DragEvent): void {
    e.preventDefault();
    dragging = false;
    if (android || !block) return;
    if (block.kind === 'blank') {
      ui.toast(t('storyboard.blankDropRefused'), 'info');
      return;
    }
    const files = e.dataTransfer?.files;
    if (files?.length) void storyboardStore.attachRoughFiles(docId, block.index, files);
  }
</script>

{#if visible && (!bodyOnly || !collapsed)}
  <aside
    class="sb-companion"
    class:is-drag={dragging}
    aria-label={t('storyboard.companionTitle')}
    data-testid="storyboard-companion"
    data-storyboard-drop
    ondragover={(e) => { if (!android) { e.preventDefault(); dragging = true; } }}
    ondragleave={() => (dragging = false)}
    ondrop={onDrop}
  >
    {#if !bodyOnly}
      <div class="comp-row">
        <button
          type="button"
          class="comp-toggle"
          aria-expanded={!collapsed}
          data-testid="companion-toggle"
          onclick={() => (expanded = !expanded)}
        >
          <span class="comp-mini" aria-hidden="true">
            {#if roughIsSketch && roughHasFile && block?.rough}
              {@const miniUri = storyboardStore.sketchPreviewUri(docPath, block.rough.path)}
              {#if miniUri}<img src={miniUri} alt="" />{/if}
            {:else if roughSrc}
              <img src={roughSrc} alt="" />
            {/if}
          </span>
          <span class="comp-folio">{folioLabel || t('storyboard.companionTitle')}</span>
          <span class="comp-cue" aria-hidden="true">
            <span>{t('storyboard.roughToggle')}</span>
            <Icon name="chev" size={11} class={collapsed ? 'comp-chev' : 'comp-chev open'} />
          </span>
          {#if roughMissing}
            <span class="comp-miss-dot" aria-hidden="true"></span>
          {/if}
        </button>

        {#if block && block.kind !== 'blank'}
          <button
            type="button"
            class="comp-btn primary"
            data-testid="companion-sketch-btn"
            onclick={() =>
              storyboardStore.requestSketchForBlock(
                docId,
                docPath,
                block.index,
                format,
                block.rough?.path ?? null,
              )
            }
          ><Icon name="pen" size={12} /><span>{roughIsSketch ? t('storyboard.editSketch') : t('storyboard.sketch')}</span></button>
        {/if}
      </div>
    {/if}

    {#if !collapsed}
      <div class="comp-body" data-testid="companion-body">
        {#if roughIsSketch && roughHasFile && block?.rough}
          <SketchThumb {docPath} rawPath={block.rough.path} alt={folioLabel} {aspect} maxHeight="160px" testid="companion-sketch-thumb" />
        {:else if roughSrc}
          <img class="comp-img" src={roughSrc} alt={folioLabel} />
        {:else if roughMissing}
          <div class="comp-missing">{t('storyboard.missingRough')}</div>
        {:else}
          <div class="comp-empty">{t(android ? 'storyboard.noRoughYet' : 'storyboard.dropRoughHint')}</div>
        {/if}
        {#if !android && block && block.kind !== 'blank'}
          <button type="button" class="comp-btn" onclick={() => void pickRough()}>
            {block.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}
          </button>
        {/if}
      </div>
    {/if}
  </aside>
{/if}

<style>
  .sb-companion {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    font-family: var(--sans);
    font-size: 0.76rem;
    flex-shrink: 0;
  }
  .sb-companion.is-drag {
    outline: 2px dashed var(--akari);
    outline-offset: -2px;
  }
  .comp-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .comp-cue {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--ink-3);
    font-size: 12px;
  }
  .comp-cue :global(.comp-chev) {
    transform: rotate(90deg);
    transition: transform 0.16s var(--ease);
  }
  .comp-cue :global(.comp-chev.open) {
    transform: rotate(-90deg);
  }
  .comp-toggle {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    padding: 2px 0;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font: inherit;
    text-align: left;
  }
  .comp-mini {
    width: 22px;
    height: 30px;
    border: 1px solid var(--line);
    border-radius: 2px;
    background: var(--bg);
    overflow: hidden;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .comp-mini img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .comp-folio {
    font-weight: 600;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .comp-miss-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--shu);
    flex-shrink: 0;
  }
  .comp-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 4px 8px;
    cursor: pointer;
    font: inherit;
    font-size: 0.74rem;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .comp-btn.primary {
    border-color: color-mix(in oklch, var(--akari) 52%, transparent);
    background: color-mix(in oklch, var(--akari) 16%, var(--bg));
  }
  .comp-body {
    display: flex;
    flex-direction: column;
    gap: 6px;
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
    padding: 6px 0;
  }
  .comp-toggle:focus-visible,
  .comp-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
