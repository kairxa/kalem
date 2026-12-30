<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core';
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { codex } from '../../stores/codex.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import {
    KEEP_BESIDE_PANE_MAX,
    KEEP_BESIDE_PANE_MIN,
    keepBeside,
    type ResolvedKeepBeside,
  } from '../../stores/keepBeside.svelte';
  import { project } from '../../stores/project.svelte';
  import CodexPortrait from '../codex/CodexPortrait.svelte';
  import { entryFieldText, fieldLabel } from '../codex/fields';
  import Icon from '../ui/Icon.svelte';
  import ProseReadOnly from './ProseReadOnly.svelte';

  let {
    width,
    maxWidth = KEEP_BESIDE_PANE_MAX,
  }: {
    width: number;
    maxWidth?: number;
  } = $props();

  const resolved = $derived<ResolvedKeepBeside | null>(keepBeside.resolveTarget());
  const resolvedDocId = $derived(resolved?.docId ?? null);
  const resolvedIsPdf = $derived(resolved?.kind === 'research' && resolved.item.kind === 'pdf');
  const resolvedExists = $derived(resolved !== null);
  const activeDocId = $derived(editorSession.activeId);
  const isSameAsEditor = $derived(!!resolvedDocId && resolvedDocId === activeDocId);
  const canSwap = $derived(!!resolvedDocId && !isSameAsEditor && !keepBeside.swapping);

  let loadedDocId = $state<string | null>(null);
  let loadedBody = $state<string | null>(null);
  let loading = $state(false);
  let loadError = $state(false);
  let loadSeq = 0;

  let PdfViewerComp = $state<(typeof import('../research/PdfViewer.svelte'))['default'] | null>(null);

  const openBody = $derived.by((): string | null => {
    void editorSession.docRev;
    if (!resolvedDocId) return null;
    return editorSession.bodyOf(resolvedDocId) ?? null;
  });

  const bodyText = $derived.by((): string => {
    if (openBody !== null) return openBody;
    if (resolvedDocId && loadedDocId === resolvedDocId && loadedBody !== null) return loadedBody;
    return '';
  });

  const showLoadingState = $derived(loading && loadedDocId !== resolvedDocId);

  $effect(() => {
    if (!resolvedIsPdf || PdfViewerComp) return;
    void import('../research/PdfViewer.svelte')
      .then((m) => {
        PdfViewerComp = m.default;
      })
      .catch(() => {
        loadError = true;
      });
  });

  $effect(() => {
    const exists = resolvedExists;
    const docId = resolvedDocId;
    const seqTrigger = keepBeside.reloadSeq;
    const hasOpen = openBody !== null;
    const inst = project.openContext?.instance ?? null;
    void seqTrigger;

    if (!exists) {
      untrack(() => {
        loadSeq++;
        loadedDocId = null;
        loadedBody = null;
        loading = false;
        loadError = false;
        keepBeside.clearIfGone();
      });
      return;
    }

    if (!docId || hasOpen) {
      untrack(() => {
        loadSeq++;
        loading = false;
        loadError = false;
      });
      return;
    }

    const mine = ++loadSeq;
    untrack(() => {
      loading = true;
      loadError = false;
    });
    void keepBeside
      .readUnopenedDoc(docId, inst)
      .then((text) => {
        if (mine !== loadSeq) return;
        if (text === null) return;
        loadedDocId = docId;
        loadedBody = text;
        loading = false;
      })
      .catch(() => {
        if (mine !== loadSeq) return;
        loading = false;
        if (loadedDocId !== docId) loadError = true;
      });
  });

  let dragging = $state(false);
  let dragStartX = 0;
  let dragStartW = 0;

  function onSepPointerDown(e: PointerEvent): void {
    if (e.button !== 0) return;
    e.preventDefault();
    dragging = true;
    dragStartX = e.clientX;
    dragStartW = width;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onSepPointerMove(e: PointerEvent): void {
    if (!dragging) return;
    const next = dragStartW + (dragStartX - e.clientX);
    keepBeside.setWidth(Math.min(maxWidth, next));
  }

  function onSepPointerUp(): void {
    dragging = false;
  }

  function onSepKeydown(e: KeyboardEvent): void {
    if (e.key === 'ArrowLeft') {
      e.preventDefault();
      keepBeside.setWidth(Math.min(maxWidth, width + 16));
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      keepBeside.setWidth(Math.max(KEEP_BESIDE_PANE_MIN, width - 16));
    }
  }

  function onPaneKeydown(e: KeyboardEvent): void {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editorSession.focus();
    }
  }

  const codexKindLabel = $derived(resolved?.kind === 'codex' ? codex.labelFor(resolved.entry.kind) : '');
  const codexAliases = $derived(
    resolved?.kind === 'codex'
      ? resolved.entry.aliases.filter((a) => !a.disabled).map((a) => a.text)
      : [],
  );
  const codexFields = $derived.by((): [string, string][] => {
    if (resolved?.kind !== 'codex') return [];
    const out: [string, string][] = [];
    for (const [k, v] of Object.entries(resolved.entry.meta)) {
      if (v === null || v === undefined) continue;
      const formatted = entryFieldText(v).text.trim();
      if (formatted) out.push([fieldLabel(k), formatted]);
    }
    return out;
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (pane-scoped Escape returns focus to editor) -->
<aside
  class="kb-pane"
  class:dragging
  style:width="{width}px"
  aria-label={t('keepBeside.region')}
  data-testid="keep-beside-pane"
  onkeydown={onPaneKeydown}
>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (ARIA vertical resize separator) -->
  <div
    class="kb-sep"
    role="separator"
    aria-orientation="vertical"
    aria-label={t('keepBeside.resize')}
    aria-valuemin={KEEP_BESIDE_PANE_MIN}
    aria-valuemax={maxWidth}
    aria-valuenow={width}
    tabindex="0"
    data-testid="keep-beside-resize"
    onpointerdown={onSepPointerDown}
    onpointermove={onSepPointerMove}
    onpointerup={onSepPointerUp}
    onpointercancel={onSepPointerUp}
    onkeydown={onSepKeydown}
  ></div>

  {#if resolved}
    <header class="kb-head">
      <div class="kb-titles">
        <span class="kb-kicker">
          {#if resolved.kind === 'codex'}
            {codexKindLabel}
          {:else if resolved.kind === 'research'}
            {t('research.title')}
          {:else}
            {t('keepBeside.kicker')}
          {/if}
        </span>
        <h2 class="kb-title" data-testid="keep-beside-title">{resolved.title}</h2>
      </div>
      <div class="kb-actions">
        {#if resolved.docId}
          <button
            type="button"
            class="kb-btn"
            disabled={!canSwap}
            onclick={() => void keepBeside.swap()}
            data-testid="keep-beside-swap"
            title={t('keepBeside.swap')}
          >
            {t('keepBeside.swap')}
          </button>
        {:else if resolved.kind === 'research'}
          <button
            type="button"
            class="kb-btn"
            onclick={() => keepBeside.openInResearch()}
            data-testid="keep-beside-open-research"
          >
            {t('keepBeside.openInResearch')}
          </button>
        {/if}
        <button
          type="button"
          class="kb-icon"
          aria-label={t('keepBeside.close')}
          title={t('keepBeside.close')}
          onclick={() => {
            keepBeside.close();
            editorSession.focus();
          }}
          data-testid="keep-beside-close"
        >
          <Icon name="close" size={14} />
        </button>
      </div>
    </header>

    {#if isSameAsEditor}
      <p class="kb-banner" data-testid="keep-beside-same">{t('keepBeside.openInEditor')}</p>
    {/if}

    <div class="kb-body" class:kb-body-pdf={resolved.kind === 'research' && resolved.item.kind === 'pdf'}>
      {#if resolved.kind === 'codex'}
        <div class="kb-codex-card">
          <div class="kb-codex-top">
            <CodexPortrait entry={resolved.entry} size="sm" decorative />
            <div class="kb-codex-meta">
              {#if codexAliases.length > 0}
                <p class="kb-aliases">{codexAliases.join(' · ')}</p>
              {/if}
              {#if resolved.entry.summary}
                <p class="kb-summary">{resolved.entry.summary}</p>
              {/if}
            </div>
          </div>
          {#if codexFields.length > 0}
            <dl class="kb-fields">
              {#each codexFields as [label, val]}
                <div class="kb-field">
                  <dt>{label}</dt>
                  <dd>{val}</dd>
                </div>
              {/each}
            </dl>
          {/if}
        </div>
        {#if showLoadingState}
          <p class="kb-state">{t('keepBeside.loading')}</p>
        {:else if loadError}
          <p class="kb-state">{t('keepBeside.loadFailed')}</p>
        {:else}
          <ProseReadOnly text={bodyText} docPath={resolved.path} />
        {/if}
      {:else if resolved.kind === 'scene'}
        {#if showLoadingState}
          <p class="kb-state">{t('keepBeside.loading')}</p>
        {:else if loadError}
          <p class="kb-state">{t('keepBeside.loadFailed')}</p>
        {:else}
          <ProseReadOnly text={bodyText} docPath={resolved.path} comic={resolved.comic} />
        {/if}
      {:else if resolved.item.kind === 'note' && resolved.docId}
        {#if showLoadingState}
          <p class="kb-state">{t('keepBeside.loading')}</p>
        {:else if loadError}
          <p class="kb-state">{t('keepBeside.loadFailed')}</p>
        {:else}
          <ProseReadOnly text={bodyText} docPath={resolved.path} />
        {/if}
      {:else if resolved.item.kind === 'image'}
        <div class="kb-figure">
          <img
            src={convertFileSrc(resolved.item.path, 'kalem-asset')}
            alt={resolved.title}
            data-testid="keep-beside-image"
          />
        </div>
      {:else if resolved.item.kind === 'pdf'}
        {#if PdfViewerComp}
          {#key resolved.item.path}
            <PdfViewerComp
              path={resolved.item.path}
              autofocus={false}
              placeKey={`beside:${resolved.item.path}`}
            />
          {/key}
        {:else}
          <p class="kb-state">{t('keepBeside.loading')}</p>
        {/if}
      {:else}
        <p class="kb-state" data-testid="keep-beside-unsupported">{t('keepBeside.unsupported')}</p>
      {/if}
    </div>
  {/if}
</aside>

<style>
  .kb-pane {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 6;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    border-left: 1px solid var(--line);
    min-width: 0;
  }
  .kb-sep {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -4px;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
    z-index: 2;
  }
  .kb-sep:hover::after,
  .kb-sep:focus-visible::after,
  .kb-pane.dragging .kb-sep::after {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 3px;
    width: 2px;
    background: var(--ink-dim);
  }
  .kb-head {
    flex: none;
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    padding: 14px 14px 12px 18px;
    border-bottom: 1px solid var(--line);
  }
  .kb-titles {
    min-width: 0;
    flex: 1;
  }
  .kb-kicker {
    display: block;
    font-size: 12px;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-dim);
    margin-bottom: 2px;
  }
  .kb-title {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--ink);
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .kb-actions {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .kb-btn {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    padding: 4px 9px;
    border-radius: var(--radius-btn);
    cursor: pointer;
    white-space: nowrap;
  }
  .kb-btn:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--line);
    background: var(--bg-raise);
  }
  .kb-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .kb-icon {
    width: 28px;
    height: 28px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
  }
  .kb-icon:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .kb-banner {
    flex: none;
    margin: 0;
    padding: 8px 18px;
    font-size: 12px;
    color: var(--ink-2);
    background: var(--bg-raise);
    border-bottom: 1px solid var(--line);
  }
  .kb-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 18px 28px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .kb-body-pdf {
    padding: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }
  .kb-codex-card {
    margin-bottom: 14px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line);
  }
  .kb-codex-top {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .kb-codex-meta {
    min-width: 0;
    flex: 1;
  }
  .kb-aliases {
    margin: 0 0 4px;
    font-size: 12px;
    color: var(--ink-dim);
  }
  .kb-summary {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .kb-fields {
    margin: 10px 0 0;
    display: grid;
    gap: 4px;
    font-size: 12px;
  }
  .kb-field {
    display: flex;
    gap: 8px;
  }
  .kb-field dt {
    color: var(--ink-dim);
    flex: none;
  }
  .kb-field dd {
    margin: 0;
    color: var(--ink-2);
    min-width: 0;
    word-break: break-word;
  }
  .kb-figure {
    display: flex;
    align-items: flex-start;
    justify-content: center;
  }
  .kb-figure img {
    max-width: 100%;
    height: auto;
    border-radius: 6px;
  }
  .kb-state {
    margin: 8px 0;
    font-size: 13px;
    color: var(--ink-3);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .kb-btn,
  :global(:is([data-platform='android'], [data-platform='ios'])) .kb-icon {
    min-height: 44px;
    min-width: 44px;
  }
</style>
