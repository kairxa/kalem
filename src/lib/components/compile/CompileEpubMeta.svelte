<script lang="ts">
  import { isTauri } from '@tauri-apps/api/core';
  import { coverSrc } from '../../compile/cover';
  import { normalizeCoverPath } from '../../compile/coverPath';
  import { isImageFile } from '../../editor/insertImage';
  import { t } from '../../i18n';
  import { assets } from '../../stores/assets.svelte';
  import { compile } from '../../stores/compile.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';

  let { disabled = false, seriesErrorId }: { disabled?: boolean; seriesErrorId: string } = $props();

  const uid = $props.id();
  let fileInput = $state<HTMLInputElement>();
  let dragging = $state(false);
  let loadFailed = $state(false);
  let detailsOpen = $state(false);
  let autoExpandedKey = $state<string | null>(null);

  const normalizedCover = $derived(normalizeCoverPath(compile.cover));
  const src = $derived(coverSrc(compile.cover, assets.version));
  const meta = $derived(normalizedCover ? assets.get(normalizedCover) : undefined);
  const missing = $derived(!!compile.cover && (!src || loadFailed));
  const fileName = $derived(compile.cover ? (compile.cover.split('/').pop() ?? compile.cover) : '');
  const hasDetails = $derived(!!(compile.series.trim() || compile.seriesNumber.trim() || compile.description.trim()));
  const hasLogline = $derived(!!project.info?.logline?.trim());

  $effect(() => {
    void src;
    void assets.version;
    loadFailed = false;
  });

  $effect(() => {
    const key = `${project.session}:${compile.config ? '1' : '0'}`;
    if (compile.config && autoExpandedKey !== key) {
      autoExpandedKey = key;
      detailsOpen = hasDetails;
    }
  });

  async function pick() {
    if (disabled || compile.coverBusy) return;
    if (!isTauri()) {
      fileInput?.click();
      return;
    }
    await compile.pickCover();
  }

  async function onFileChange(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file || disabled || compile.coverBusy) return;
    await compile.importCover(file);
  }

  async function remove() {
    if (disabled || compile.coverBusy || !compile.cover) return;
    await compile.removeCover();
  }

  function onDragOver(e: DragEvent) {
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    e.preventDefault();
    e.stopPropagation();
    if (disabled || compile.coverBusy) {
      e.dataTransfer.dropEffect = 'none';
      dragging = false;
      return;
    }
    e.dataTransfer.dropEffect = 'copy';
    dragging = true;
  }

  function onDragLeave(e: DragEvent) {
    if (e.currentTarget instanceof HTMLElement && e.currentTarget.contains(e.relatedTarget as Node | null)) return;
    dragging = false;
  }

  async function onDrop(e: DragEvent) {
    dragging = false;
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    e.preventDefault();
    e.stopPropagation();
    if (disabled || compile.coverBusy) return;
    const image = [...(e.dataTransfer.files ?? [])].find(isImageFile);
    if (!image) {
      ui.toast(t('image.unsupported', { reason: t('image.reason.format') }), 'error', { key: 'image-invalid' });
      return;
    }
    await compile.importCover(image);
  }
</script>

<div
  class="cover-well"
  class:dragging
  role="group"
  aria-labelledby="{uid}-cover-lbl"
  data-compile-drop
  data-testid="compile-cover"
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={(e) => void onDrop(e)}
>
  <input
    bind:this={fileInput}
    class="file-input"
    type="file"
    hidden
    tabindex="-1"
    aria-hidden="true"
    {disabled}
    accept="image/png,image/jpeg,image/gif,image/webp,image/bmp,image/tiff"
    aria-label={t('compile.coverChoose')}
    data-testid="compile-cover-input"
    onchange={(e) => void onFileChange(e)}
  />
  <div class="thumb" class:missing class:has-img={!!src && !loadFailed}>
    {#if src && !loadFailed}
      <img
        {src}
        alt={project.info?.title ?? t('compile.cover')}
        data-testid="compile-cover-img"
        onerror={() => (loadFailed = true)}
      />
    {:else}
      <Icon name="image" size={18} />
    {/if}
  </div>
  <div class="cover-info">
    <span class="cover-lbl" id="{uid}-cover-lbl">{t('compile.cover')}</span>
    {#if missing}
      <p class="cover-meta warn" data-testid="compile-cover-missing">{t('compile.coverMissing')}</p>
    {:else if src}
      <p class="cover-meta" data-testid="compile-cover-meta">
        <span class="cover-name" title={fileName}>{fileName}</span>
        {#if meta && meta.width > 0 && meta.height > 0}
          <span class="cover-dims">{meta.width} × {meta.height}</span>
        {/if}
      </p>
    {:else}
      <p class="cover-meta">{t('compile.coverHint')}</p>
    {/if}
    <div class="cover-actions">
      <button
        type="button"
        class="cover-btn"
        data-testid="compile-cover-pick"
        disabled={disabled || compile.coverBusy}
        onclick={() => void pick()}
      >
        <Icon name="image" size={12} />
        {compile.cover ? t('compile.coverChange') : t('compile.coverChoose')}
      </button>
      {#if compile.cover}
        <button
          type="button"
          class="cover-btn ghost"
          data-testid="compile-cover-remove"
          disabled={disabled || compile.coverBusy}
          onclick={() => void remove()}
        >
          {t('compile.coverRemove')}
        </button>
      {/if}
    </div>
  </div>
</div>

<div class="details" data-testid="compile-epub-details">
  <button
    type="button"
    class="details-toggle"
    aria-expanded={detailsOpen}
    aria-controls="{uid}-details-panel"
    data-testid="compile-epub-details-toggle"
    onclick={() => (detailsOpen = !detailsOpen)}
  >
    <span class="chev" class:open={detailsOpen}><Icon name="chev" size={12} /></span>
    <span>{t('compile.epubDetails')}</span>
  </button>

  {#if detailsOpen}
    <div class="details-body" id="{uid}-details-panel">
      <div class="series-row">
        <div class="field">
          <label for="{uid}-series">{t('compile.series')}</label>
          <input
            id="{uid}-series"
            type="text"
            class="text"
            data-testid="compile-series"
            placeholder={t('compile.seriesPlaceholder')}
            {disabled}
            bind:value={compile.series}
            onblur={() => void compile.saveMeta()}
            autocomplete="off"
          />
        </div>
        <div class="field">
          <label for="{uid}-series-num">{t('compile.seriesNumber')}</label>
          <input
            id="{uid}-series-num"
            type="text"
            inputmode="decimal"
            class="text num"
            class:bad={compile.seriesNumberInvalid}
            data-testid="compile-series-number"
            placeholder={t('compile.seriesNumberPlaceholder')}
            disabled={disabled || !compile.series.trim()}
            aria-invalid={compile.seriesNumberInvalid ? 'true' : undefined}
            aria-describedby={compile.seriesNumberInvalid ? seriesErrorId : undefined}
            bind:value={compile.seriesNumber}
            onblur={() => void compile.saveMeta()}
            autocomplete="off"
          />
        </div>
      </div>
      {#if compile.seriesNumberInvalid}
        <p class="field-err" id={seriesErrorId} role="alert" data-testid="compile-series-number-error">
          {t('compile.seriesNumberInvalid')}
        </p>
      {/if}
      <div class="field">
        <label for="{uid}-desc">{t('compile.description')}</label>
        <textarea
          id="{uid}-desc"
          rows={2}
          class="text area"
          data-testid="compile-description"
          placeholder={hasLogline ? t('compile.descriptionLoglineFallback') : t('compile.descriptionPlaceholder')}
          {disabled}
          bind:value={compile.description}
          onblur={() => void compile.saveMeta()}
        ></textarea>
      </div>
    </div>
  {:else if compile.seriesNumberInvalid}
    <p class="field-err collapsed-err" id={seriesErrorId} role="alert" data-testid="compile-series-number-error">
      {t('compile.seriesNumberInvalid')}
    </p>
  {/if}
</div>

<style>
  .file-input {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
    border: 0;
  }
  .cover-well {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 4px 0 10px;
    padding: 8px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg);
    transition:
      border-color 0.15s var(--ease),
      background-color 0.15s var(--ease);
  }
  .cover-well.dragging {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 7%, var(--bg));
  }
  .thumb {
    flex: none;
    width: 48px;
    height: 72px;
    border-radius: var(--radius-card);
    border: 1px solid var(--line-soft);
    background: var(--bg-drawer);
    color: var(--ink-3);
    display: grid;
    place-items: center;
    overflow: hidden;
  }
  .thumb.has-img {
    background: var(--bg);
  }
  .thumb.missing {
    border-style: dashed;
    border-color: color-mix(in oklch, var(--shu) 55%, var(--line));
    color: var(--shu);
  }
  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .cover-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .cover-lbl {
    font-size: 13px;
    color: var(--ink-2);
    line-height: 1.2;
  }
  .cover-meta {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
  }
  .cover-meta.warn {
    color: var(--shu);
  }
  .cover-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .cover-dims {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .cover-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }
  .cover-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    line-height: 1.2;
    cursor: pointer;
    transition:
      background-color 0.15s,
      border-color 0.15s,
      color 0.15s;
  }
  .cover-btn:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .cover-btn.ghost {
    border-color: transparent;
  }
  .cover-btn.ghost:hover:not(:disabled) {
    border-color: var(--line-soft);
  }
  .cover-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .cover-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .details {
    margin: 2px 0 8px;
  }
  .details-toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 0;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    transition: color 0.15s;
  }
  .details-toggle:hover {
    color: var(--ink);
  }
  .details-toggle:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .chev {
    display: inline-grid;
    place-items: center;
    color: var(--ink-3);
    transition: transform 0.15s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .details-body {
    margin-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .series-row {
    display: grid;
    grid-template-columns: 1fr 78px;
    gap: 8px;
  }
  .field {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .field label {
    margin-bottom: 5px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .text {
    width: 100%;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid color-mix(in srgb, var(--ink-3) 72%, var(--bg-drawer));
    border-radius: var(--radius-sm);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .text::placeholder {
    color: var(--ink-3);
  }
  .text:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 0;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .text:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .text.num {
    font-variant-numeric: tabular-nums;
  }
  .text.bad {
    border-color: var(--shu);
  }
  .text.area {
    resize: vertical;
    min-height: 48px;
    line-height: 1.4;
  }
  .field-err {
    margin: -2px 0 2px;
    font-size: 12px;
    color: var(--shu);
  }
  .field-err.collapsed-err {
    margin: 2px 0 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .chev,
    .cover-well,
    .cover-btn {
      transition: none;
    }
  }
</style>
