<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { PageSide } from '../../ipc/types/PageSide';
  import type { PrevChapterEnd } from '../../ipc/types/PrevChapterEnd';
  import { storyboardStore } from '../../storyboard/store.svelte';
  import Select from '../ui/Select.svelte';

  let {
    docId,
    format,
    firstSide,
    firstFolio,
    pageTarget,
    onclose,
  }: {
    docId: string;
    format: ComicFormat;
    firstSide: PageSide;
    firstFolio: number;
    pageTarget: number;
    onclose: () => void;
  } = $props();

  let prevEnd = $state<PrevChapterEnd | null>(null);
  let folioInput = $state(1);
  let targetInput = $state(16);

  $effect(() => {
    folioInput = firstFolio;
    targetInput = pageTarget;
  });

  onMount(() => {
    void ipc.storyboardPrevChapterEnd(docId).then((res) => {
      prevEnd = res;
    }).catch(() => {
      prevEnd = null;
    });
  });

  function setFormat(next: ComicFormat) {
    const defaultSide: PageSide = next === 'manga' ? 'left' : 'right';
    void storyboardStore.updateLayout(docId, { format: next, first_page_side: defaultSide });
  }

  function setSide(next: PageSide) {
    void storyboardStore.updateLayout(docId, { first_page_side: next });
  }

  function commitFolio() {
    const n = Math.max(1, Math.min(9999, Math.round(Number(folioInput) || 1)));
    folioInput = n;
    if (n !== firstFolio) void storyboardStore.updateLayout(docId, { first_folio: n });
  }

  function commitTarget() {
    const n = Math.max(1, Math.min(500, Math.round(Number(targetInput) || 16)));
    targetInput = n;
    if (n !== pageTarget) void storyboardStore.updateLayout(docId, { page_target: n });
  }

  function applyContinuePrev() {
    if (!prevEnd) return;
    void storyboardStore.updateLayout(docId, {
      first_folio: prevEnd.folio,
      first_page_side: prevEnd.side,
    });
  }
</script>

<div class="layout-pop" role="dialog" aria-label={t('storyboard.layout')} data-testid="storyboard-layout-popover">
  <div class="pop-head">
    <span class="pop-title">{t('storyboard.layout')}</span>
    <button type="button" class="pop-close" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
  </div>

  <div class="pop-field">
    <span class="field-lbl" id="sb-format-lbl">{t('storyboard.format')}</span>
    <Select
      labelledby="sb-format-lbl"
      testid="storyboard-format-select"
      value={format}
      options={[
        { value: 'manga', label: t('storyboard.formatManga') },
        { value: 'comic', label: t('storyboard.formatComic') },
        { value: 'webtoon', label: t('storyboard.formatWebtoon') },
      ]}
      onchange={(next) => setFormat(next as ComicFormat)}
    />
  </div>

  {#if format !== 'webtoon'}
    <div class="pop-field">
      <span class="field-lbl">{t('storyboard.firstPageSide')}</span>
      <div class="seg" role="group" aria-label={t('storyboard.firstPageSide')}>
        <button
          type="button"
          class:active={firstSide === 'left'}
          data-testid="storyboard-side-left"
          onclick={() => setSide('left')}
        >{t('storyboard.sideLeft')}</button>
        <button
          type="button"
          class:active={firstSide === 'right'}
          data-testid="storyboard-side-right"
          onclick={() => setSide('right')}
        >{t('storyboard.sideRight')}</button>
      </div>
    </div>
  {/if}

  <div class="pop-row">
    <div class="pop-field">
      <label for="sb-folio">{t('storyboard.firstFolio')}</label>
      <input
        id="sb-folio"
        type="number"
        min="1"
        max="9999"
        data-testid="storyboard-first-folio"
        bind:value={folioInput}
        onblur={commitFolio}
        onkeydown={(e) => e.key === 'Enter' && commitFolio()}
      />
    </div>
    <div class="pop-field">
      <label for="sb-target">{t('storyboard.pageTarget')}</label>
      <input
        id="sb-target"
        type="number"
        min="1"
        max="500"
        data-testid="storyboard-page-target"
        bind:value={targetInput}
        onblur={commitTarget}
        onkeydown={(e) => e.key === 'Enter' && commitTarget()}
      />
    </div>
  </div>

  {#if prevEnd}
    <button
      type="button"
      class="continue-btn"
      data-testid="storyboard-continue-prev"
      onclick={applyContinuePrev}
    >
      {t('storyboard.continuePrev', {
        title: prevEnd.title,
        folio: prevEnd.folio,
        side: prevEnd.side === 'left' ? t('storyboard.sideLeft') : t('storyboard.sideRight'),
      })}
    </button>
  {/if}
</div>

<style>
  .layout-pop {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 40;
    width: 268px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    color: var(--ink);
    box-shadow: 0 8px 24px color-mix(in oklch, var(--shadow) 22%, transparent);
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-family: var(--sans);
    font-size: 0.82rem;
  }
  .pop-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .pop-title {
    font-weight: 600;
  }
  .pop-close {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
    font-size: 1rem;
    padding: 2px 6px;
  }
  .pop-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .pop-field label,
  .field-lbl {
    color: var(--ink-2);
    font-size: 0.75rem;
  }
  .pop-field input {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 5px 8px;
    font: inherit;
  }
  .pop-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .seg {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .seg button {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink-2);
    padding: 5px 8px;
    cursor: pointer;
    font: inherit;
  }
  .seg button.active {
    background: var(--akari);
    color: var(--bg);
    border-color: var(--akari);
  }
  .continue-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 6px 8px;
    text-align: left;
    cursor: pointer;
    font: inherit;
    font-size: 0.76rem;
  }
  .continue-btn:hover {
    border-color: var(--akari);
  }
</style>
