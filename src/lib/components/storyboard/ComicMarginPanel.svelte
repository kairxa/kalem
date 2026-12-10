<script lang="ts">
  import { t } from '../../i18n';
  import { open } from '../../ipc/dialog';
  import type { BinderNode } from '../../ipc';
  import { isMobileOs } from '../../platform';
  import { ui } from '../../stores/ui.svelte';
  import { aspectRatioCss, storyboardStore } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';
  import SketchThumb from './SketchThumb.svelte';

  let { doc }: { doc: BinderNode } = $props();

  const android = isMobileOs();
  let dragging = $state(false);

  const parsed = $derived(storyboardStore.activeDocId === doc.id ? storyboardStore.parsed : null);
  const spreadLayout = $derived(storyboardStore.activeDocId === doc.id ? storyboardStore.spreadLayout : null);
  const format = $derived(storyboardStore.activeFormat);
  const isRtl = $derived(format === 'manga');

  const block = $derived.by(() => {
    if (!parsed || !parsed.blocks.length) return null;
    const idx = storyboardStore.selectedBlock ?? 0;
    return parsed.blocks[idx] ?? parsed.blocks[0] ?? null;
  });

  const activeSlot = $derived.by(() => {
    if (!spreadLayout || !block) return null;
    for (const row of spreadLayout.rows) {
      for (const slot of row.slots) {
        if (slot.kind === 'block' && slot.block_index === block.index) {
          return slot;
        }
      }
    }
    return null;
  });

  const heading = $derived.by(() => {
    if (!activeSlot || !block) return t('storyboard.companionTitle');
    const folio =
      activeSlot.folio_start === activeSlot.folio_end
        ? t('storyboard.pageHeading', { folio: activeSlot.folio_start })
        : t('storyboard.spreadHeading', { start: activeSlot.folio_start, end: activeSlot.folio_end });
    if (block.kind === 'blank') return `${folio} · ${t('storyboard.blankPage')}`;
    if (block.kind === 'spread') return `${folio} · ${t('storyboard.spreadKind')}`;
    const sideText = activeSlot.side === 'left' ? t('storyboard.leftPage') : t('storyboard.rightPage');
    return `${folio} · ${sideText}`;
  });

  const roughIsSketch = $derived(Boolean(block?.rough && storyboardStore.isSketchPath(block.rough.path)));
  const roughHasFile = $derived(Boolean(block?.rough && storyboardStore.hasRough(doc.path, block.rough.path)));
  const roughSrc = $derived(block?.rough ? storyboardStore.roughImageSrc(doc.path, block.rough.path) : null);
  const roughMissing = $derived(Boolean(block?.rough && !roughHasFile));
  const aspect = $derived(aspectRatioCss(format, block?.kind === 'spread'));

  async function pickRough(): Promise<void> {
    if (!block || block.kind === 'blank') return;
    const picked = await open({
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
    });
    if (typeof picked === 'string' && picked) {
      await storyboardStore.attachRoughFromPath(doc.id, block.index, picked);
    }
  }

  function openSketchFor(blockIndex: number): void {
    const blk = parsed?.blocks[blockIndex];
    if (!blk || blk.kind === 'blank') return;
    storyboardStore.requestSketchForBlock(doc.id, doc.path, blk.index, format, blk.rough?.path ?? null);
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
    if (files?.length) void storyboardStore.attachRoughFiles(doc.id, block.index, files);
  }
</script>

<div class="cm-panel" data-testid="comic-margin-panel">
  {#if !parsed || !spreadLayout}
    <p class="cm-empty">{t('storyboard.companionTitle')}</p>
  {:else if !block}
    <p class="cm-empty">{t(android ? 'storyboard.emptyGuideAndroid' : 'storyboard.emptyGuide')}</p>
  {:else}
    <div class="cm-head">
      <span class="cm-folio" data-testid="margin-page-heading">{heading}</span>
      {#if activeSlot?.reveal === 'pass'}
        <span class="cm-badge pass" title={t('storyboard.revealPass')}>{t('storyboard.revealTag')}</span>
      {:else if activeSlot?.reveal === 'warn'}
        <span class="cm-badge warn" title={t('storyboard.revealWarn')}>{t('storyboard.revealTag')}</span>
      {/if}
    </div>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="cm-preview"
      class:is-drag={dragging}
      class:is-blank={block.kind === 'blank'}
      class:is-spread={block.kind === 'spread'}
      style:aspect-ratio={aspect}
      data-storyboard-drop
      data-testid="margin-page-preview"
      ondragover={(e) => { if (!android) { e.preventDefault(); dragging = true; } }}
      ondragleave={() => (dragging = false)}
      ondrop={onDrop}
      ondblclick={() => openSketchFor(block.index)}
    >
      {#if block.kind === 'spread'}
        <span class="cm-fold" aria-hidden="true"></span>
      {/if}
      {#if block.kind === 'blank'}
        <div class="cm-blank">{t('storyboard.blankPage')}</div>
      {:else if roughIsSketch && roughHasFile && block.rough}
        <SketchThumb
          docPath={doc.path}
          rawPath={block.rough.path}
          alt={heading}
          {aspect}
          fill
          testid="margin-sketch-thumb"
        />
      {:else if roughSrc}
        <img class="cm-img" src={roughSrc} alt={heading} />
      {:else if roughMissing}
        <div class="cm-missing">{t('storyboard.missingRough')}</div>
      {:else}
        <div class="cm-placeholder">{t('storyboard.noRoughYet')}</div>
      {/if}
    </div>

    {#if block.kind !== 'blank'}
      <div class="cm-actions">
        <button
          type="button"
          class="cm-btn primary"
          data-testid="margin-sketch-btn"
          onclick={() => openSketchFor(block.index)}
        ><Icon name="pen" size={12} /><span>{roughIsSketch ? t('storyboard.editSketch') : t('storyboard.sketch')}</span></button>
        {#if !android}
          <button
            type="button"
            class="cm-btn"
            data-testid="margin-attach-btn"
            onclick={() => void pickRough()}
          >{block.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}</button>
        {/if}
      </div>
    {/if}

    {#if !spreadLayout.script_only && spreadLayout.rows.length > 0}
      <div class="cm-rhythm-sec">
        <div class="cm-rhythm-head">
          <span>{t('storyboard.chapterRhythm')}</span>
          <span class="cm-count">{spreadLayout.page_count}</span>
        </div>
        <div
          class="cm-rhythm"
          class:is-rtl={isRtl}
          role="list"
          aria-label={t('storyboard.chapterRhythm')}
          data-testid="margin-chapter-rhythm"
        >
          {#each spreadLayout.rows as row, rIdx (rIdx)}
            <div
              class="r-pair"
              class:is-span={row.kind === 'span' || row.kind === 'diag'}
              class:is-diag={row.kind === 'diag'}
              role="listitem"
            >
              {#if row.kind === 'span' || row.kind === 'diag'}
                {@const slot = row.slots[0]}
                {#if slot?.kind === 'block'}
                  {@const blk = parsed.blocks[slot.block_index]}
                  {@const hasRough = Boolean(blk?.rough && storyboardStore.hasRough(doc.path, blk.rough.path))}
                  {@const miss = Boolean(blk?.rough && !hasRough)}
                  <button
                    type="button"
                    class="r-cell r-wide"
                    class:is-active={block.index === slot.block_index}
                    class:has-rough={hasRough}
                    data-testid={`rhythm-cell-${slot.block_index}`}
                    onclick={() => void storyboardStore.jumpToScript(doc.id, slot.block_index)}
                    ondblclick={() => openSketchFor(slot.block_index)}
                  >
                    <span class="r-num">{slot.folio_start}–{slot.folio_end}</span>
                    {#if miss}<span class="r-dot" aria-hidden="true"></span>{/if}
                  </button>
                {/if}
              {:else}
                {#each row.slots as slot, sIdx (sIdx)}
                  {#if slot.kind === 'ghost'}
                    <span
                      class="r-cell r-ghost"
                      class:is-straddle={slot.ghost === 'straddle_end'}
                      class:side-left={slot.side === 'left'}
                      class:side-right={slot.side === 'right'}
                      aria-hidden="true"
                    ></span>
                  {:else}
                    {@const blk = parsed.blocks[slot.block_index]}
                    {@const hasRough = Boolean(blk?.rough && storyboardStore.hasRough(doc.path, blk.rough.path))}
                    {@const miss = Boolean(blk?.rough && !hasRough)}
                    <button
                      type="button"
                      class="r-cell"
                      class:side-left={slot.side === 'left'}
                      class:side-right={slot.side === 'right'}
                      class:is-active={block.index === slot.block_index}
                      class:is-blank={slot.block_kind === 'blank'}
                      class:has-rough={hasRough}
                      data-testid={`rhythm-cell-${slot.block_index}`}
                      onclick={() => void storyboardStore.jumpToScript(doc.id, slot.block_index)}
                      ondblclick={() => openSketchFor(slot.block_index)}
                    >
                      <span class="r-num">{slot.folio_start}</span>
                      {#if miss}<span class="r-dot" aria-hidden="true"></span>{/if}
                    </button>
                  {/if}
                {/each}
              {/if}
            </div>
          {/each}
        </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  .cm-panel {
    position: sticky;
    top: 34px;
    padding-top: 34px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-family: var(--sans);
    font-size: 0.76rem;
    color: var(--ink);
  }
  .cm-empty {
    margin: 0;
    color: var(--ink-3);
    line-height: 1.45;
  }
  .cm-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .cm-folio {
    font-weight: 600;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cm-badge {
    font-size: 0.65rem;
    padding: 1px 5px;
    border-radius: 3px;
    font-family: ui-monospace, monospace;
    flex-shrink: 0;
  }
  .cm-badge.pass {
    background: color-mix(in oklch, var(--koke) 18%, transparent);
    color: var(--ink);
  }
  .cm-badge.warn {
    background: color-mix(in oklch, var(--shu) 16%, transparent);
    color: var(--shu);
  }
  .cm-preview {
    position: relative;
    width: 100%;
    max-height: min(310px, 40vh);
    border: 1px solid color-mix(in oklch, var(--ink-3) 55%, var(--line));
    border-radius: 3px;
    background: var(--bg-raise);
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .cm-preview.is-blank {
    background: repeating-linear-gradient(
      -45deg,
      var(--bg-drawer),
      var(--bg-drawer) 6px,
      color-mix(in oklch, var(--line) 45%, var(--bg-drawer)) 6px,
      color-mix(in oklch, var(--line) 45%, var(--bg-drawer)) 7px
    );
  }
  .cm-preview.is-drag {
    border-style: dashed;
    border-color: var(--akari);
  }
  .cm-fold {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    width: 1px;
    background: color-mix(in oklch, var(--ink-3) 34%, transparent);
    pointer-events: none;
    z-index: 2;
  }
  .cm-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .cm-blank,
  .cm-placeholder {
    color: var(--ink-3);
    font-size: 0.74rem;
    text-align: center;
    padding: 10px;
  }
  .cm-missing {
    color: var(--shu);
    font-size: 0.74rem;
    text-align: center;
    padding: 10px;
  }
  .cm-actions {
    display: flex;
    gap: 6px;
  }
  .cm-btn {
    flex: 1;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    color: var(--ink);
    padding: 5px 8px;
    font: inherit;
    font-size: 0.74rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .cm-btn.primary {
    background: color-mix(in oklch, var(--akari) 16%, var(--bg-raise));
    border-color: color-mix(in oklch, var(--akari) 52%, transparent);
    font-weight: 500;
  }
  .cm-btn:hover {
    border-color: var(--akari);
  }
  .cm-rhythm-sec {
    border-top: 1px solid var(--line);
    padding-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .cm-rhythm-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--ink-3);
  }
  .cm-count {
    font-variant-numeric: tabular-nums;
  }
  .cm-rhythm {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px 4px;
    max-height: 96px;
    overflow-y: auto;
    padding: 1px;
  }
  .cm-rhythm.is-rtl {
    direction: rtl;
  }
  .r-pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1px;
    direction: ltr;
    border-radius: 3px;
  }
  .r-pair.is-span {
    grid-template-columns: 1fr;
  }
  .r-pair.is-diag {
    outline: 1px solid var(--shu);
  }
  .r-cell {
    position: relative;
    height: 24px;
    border: 1px solid var(--line);
    border-radius: 2px;
    background: var(--bg-raise);
    color: var(--ink-2);
    font: inherit;
    font-size: 0.66rem;
    padding: 0;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
  }
  .r-cell.side-left {
    grid-column: 1;
    grid-row: 1;
  }
  .r-cell.side-right {
    grid-column: 2;
    grid-row: 1;
  }
  .r-cell.r-wide {
    grid-column: 1 / -1;
  }
  .r-cell.has-rough {
    background: color-mix(in oklch, var(--akari) 10%, var(--bg-raise));
    color: var(--ink);
  }
  .r-cell.is-blank {
    background: repeating-linear-gradient(
      -45deg,
      var(--bg-drawer),
      var(--bg-drawer) 3px,
      color-mix(in oklch, var(--line) 55%, var(--bg-drawer)) 3px,
      color-mix(in oklch, var(--line) 55%, var(--bg-drawer)) 4px
    );
    color: var(--ink-3);
  }
  .r-cell.r-ghost {
    border-style: dashed;
    background: transparent;
    cursor: default;
  }
  .r-cell.r-ghost.is-straddle {
    border-color: color-mix(in oklch, var(--shu) 45%, var(--line));
  }
  .r-cell.is-active {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 22%, var(--bg-raise));
    color: var(--ink);
    font-weight: 600;
  }
  .r-num {
    unicode-bidi: isolate;
    direction: ltr;
    font-variant-numeric: tabular-nums;
  }
  .r-dot {
    position: absolute;
    top: 2px;
    right: 2px;
    width: 4px;
    height: 4px;
    border-radius: 999px;
    background: var(--shu);
  }
  .cm-btn:focus-visible,
  .r-cell:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
</style>
