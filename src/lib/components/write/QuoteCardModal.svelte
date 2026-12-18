<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import { isMobileOs } from '../../platform';
  import { copyQuoteCardImage, saveOrShareQuoteCard } from '../../quoteCard/export';
  import { QUOTE_CARD_SOFT_LIMIT, renderQuoteCardCanvas } from '../../quoteCard/render';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import {
    QUOTE_CARD_THEMES,
    findQuoteCardTheme,
    type QuoteCardAspect,
    type QuoteCardTheme,
  } from '../../themes/quoteCards';
  import Icon from '../ui/Icon.svelte';
  import { isImeKey } from '../../editor/ime';

  let {
    open = false,
    onclose,
  }: {
    open?: boolean;
    onclose: () => void;
  } = $props();

  const SOFT_CHAR_LIMIT = QUOTE_CARD_SOFT_LIMIT;
  const ASPECTS: readonly { id: QuoteCardAspect; key: 'quoteCard.aspectSquare' | 'quoteCard.aspectPortrait' | 'quoteCard.aspectWide'; ratio: string }[] = [
    { id: 'square', key: 'quoteCard.aspectSquare', ratio: '1:1' },
    { id: 'portrait', key: 'quoteCard.aspectPortrait', ratio: '4:5' },
    { id: 'wide', key: 'quoteCard.aspectWide', ratio: '16:9' },
  ];

  let dialogEl = $state<HTMLDivElement>();
  let canvasEl = $state<HTMLCanvasElement>();
  let textEl = $state<HTMLTextAreaElement>();
  let quoteText = $state('');
  let bookTitle = $state('');
  let author = $state('');
  let busy = $state(false);
  let wasOpen = false;
  let renderGen = 0;

  const isMobile = isMobileOs();
  const activeTheme = $derived(findQuoteCardTheme(settings.quoteCardTheme));
  const activeAspect = $derived(settings.quoteCardAspect);
  const canExport = $derived(quoteText.trim().length > 0 && !busy);
  const charCount = $derived([...quoteText.trim()].length);
  const overSoftLimit = $derived(charCount > SOFT_CHAR_LIMIT);

  $effect(() => {
    if (open && !wasOpen) {
      wasOpen = true;
      quoteText = ui.quoteCardInitialText;
      bookTitle = project.info?.title ?? '';
      author = '';
      void tick().then(() => {
        if (!textEl) return;
        textEl.focus();
        textEl.setSelectionRange(0, 0);
        textEl.scrollTop = 0;
      });
    } else if (!open && wasOpen) {
      wasOpen = false;
    }
  });

  $effect(() => {
    if (!open || !canvasEl) return;
    const canvas = canvasEl;
    const theme = activeTheme;
    const aspect = activeAspect;
    const colophon = settings.quoteCardColophon;
    const quote = quoteText;
    const title = bookTitle;
    const byline = author;
    const gen = ++renderGen;
    void renderQuoteCardCanvas(
      canvas,
      {
        quote,
        bookTitle: title,
        author: byline,
        themeId: theme.id,
        aspect,
        showColophon: colophon,
      },
      {
        isStale: () => gen !== renderGen,
        scale: isMobile ? 0.5 : 1,
      },
    ).catch(() => {
      if (gen !== renderGen) return;
    });
  });

  function swatchBackground(theme: QuoteCardTheme): string {
    if (theme.frameStyle !== 'matted' || !theme.matteStops?.length) return theme.bg;
    const stops = theme.matteStops
      .map((s) => `radial-gradient(circle at ${Math.round(s.x * 100)}% ${Math.round(s.y * 100)}%, ${s.color}, transparent 72%)`)
      .join(', ');
    return `${stops}, ${theme.matteBase ?? theme.bg}`;
  }

  function selectTheme(id: string): void {
    settings.set('quoteCardTheme', id);
  }

  function onThemeKeydown(e: KeyboardEvent, index: number): void {
    if (isImeKey(e)) return;
    const len = QUOTE_CARD_THEMES.length;
    let next = -1;
    if (e.key === 'ArrowRight') next = (index + 1) % len;
    else if (e.key === 'ArrowLeft') next = (index - 1 + len) % len;
    else if (e.key === 'ArrowDown') next = Math.min(len - 1, index + 4);
    else if (e.key === 'ArrowUp') next = Math.max(0, index - 4);
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = len - 1;
    if (next < 0) return;
    e.preventDefault();
    const target = QUOTE_CARD_THEMES[next];
    if (!target) return;
    selectTheme(target.id);
    void tick().then(() => {
      dialogEl?.querySelector<HTMLButtonElement>(`[data-testid="quote-card-theme-${target.id}"]`)?.focus();
    });
  }

  function onAspectKeydown(e: KeyboardEvent, index: number): void {
    if (isImeKey(e)) return;
    let next = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') next = (index + 1) % ASPECTS.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') next = (index - 1 + ASPECTS.length) % ASPECTS.length;
    if (next < 0) return;
    e.preventDefault();
    const target = ASPECTS[next];
    if (!target) return;
    settings.set('quoteCardAspect', target.id);
    void tick().then(() => {
      dialogEl?.querySelector<HTMLButtonElement>(`[data-testid="quote-card-aspect-${target.id}"]`)?.focus();
    });
  }

  function trapFocus(e: KeyboardEvent): void {
    if (e.key !== 'Tab' || !dialogEl) return;
    const focusables = [...dialogEl.querySelectorAll<HTMLElement>(
      'button:not([disabled]), textarea:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
    )].filter((el) => el.offsetParent !== null);
    if (focusables.length === 0) return;
    const first = focusables[0]!;
    const last = focusables[focusables.length - 1]!;
    const cur = document.activeElement as HTMLElement | null;
    if (e.shiftKey && (cur === first || !dialogEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && cur === last) {
      e.preventDefault();
      first.focus();
    }
  }

  function onDialogKeydown(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (!busy) onclose();
      return;
    }
    trapFocus(e);
  }

  async function renderExportCanvas(): Promise<HTMLCanvasElement> {
    const offscreen = document.createElement('canvas');
    const snapshot = {
      quote: quoteText,
      bookTitle,
      author,
      themeId: activeTheme.id,
      aspect: activeAspect,
      showColophon: settings.quoteCardColophon,
    };
    await renderQuoteCardCanvas(offscreen, snapshot, { scale: 1 });
    return offscreen;
  }

  async function handleSaveOrShare(): Promise<void> {
    if (!canExport) return;
    const titleForFile = bookTitle;
    busy = true;
    try {
      const canvas = await renderExportCanvas();
      await saveOrShareQuoteCard(canvas, titleForFile);
    } catch (e) {
      ui.report(e);
    } finally {
      busy = false;
    }
  }

  async function handleCopy(): Promise<void> {
    if (!canExport) return;
    busy = true;
    try {
      const canvas = await renderExportCanvas();
      await copyQuoteCardImage(canvas);
    } catch (e) {
      ui.report(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if open}
  <div
    class="qc-backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget && !busy) onclose();
    }}
  >
    <div
      class="qc-dialog"
      bind:this={dialogEl}
      role="dialog"
      aria-modal="true"
      aria-labelledby="qc-title"
      tabindex="-1"
      data-testid="quote-card-modal"
      onkeydown={onDialogKeydown}
    >
      <header class="qc-head">
        <div class="qc-head-copy">
          <h2 id="qc-title">{t('quoteCard.title')}</h2>
          <p class="qc-sub">{t('quoteCard.localNote')}</p>
        </div>
        <button
          type="button"
          class="qc-close"
          aria-label={t('quoteCard.close')}
          data-testid="quote-card-close"
          disabled={busy}
          onclick={() => onclose()}
        >
          <Icon name="close" size={16} />
        </button>
      </header>

      <div class="qc-body">
        <div class="qc-stage" data-aspect={activeAspect}>
          <canvas
            bind:this={canvasEl}
            class="qc-canvas"
            aria-label={t('quoteCard.previewAria')}
            data-testid="quote-card-canvas"
          ></canvas>
        </div>

        <div class="qc-controls">
          <label class="qc-field">
            <span class="qc-label-row">
              <span class="qc-label">{t('quoteCard.passage')}</span>
              <span class="qc-count" class:warn={overSoftLimit} data-testid="quote-card-count">
                {charCount} / {SOFT_CHAR_LIMIT}
              </span>
            </span>
            <textarea
              bind:this={textEl}
              bind:value={quoteText}
              rows={3}
              class="qc-textarea"
              placeholder={t('quoteCard.passagePlaceholder')}
              data-testid="quote-card-text"
            ></textarea>
          </label>

          <div class="qc-section">
            <span class="qc-label" id="qc-theme-label">{t('quoteCard.themeLabel')}</span>
            <div class="qc-themes" role="radiogroup" aria-labelledby="qc-theme-label" data-testid="quote-card-themes">
              {#each QUOTE_CARD_THEMES as theme, idx (theme.id)}
                {@const selected = activeTheme.id === theme.id}
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  tabindex={selected ? 0 : -1}
                  class="qc-swatch"
                  class:on={selected}
                  data-testid="quote-card-theme-{theme.id}"
                  onclick={() => selectTheme(theme.id)}
                  onkeydown={(e) => onThemeKeydown(e, idx)}
                >
                  <span
                    class="qc-chip"
                    class:matted={theme.frameStyle === 'matted'}
                    style:background={swatchBackground(theme)}
                    style:border-color={theme.rule}
                    aria-hidden="true"
                  >
                    {#if theme.frameStyle === 'matted'}
                      <span class="qc-chip-mat" style:background={theme.bg}>
                        <span class="qc-chip-line" style:background={theme.ink}></span>
                        <span class="qc-chip-accent" style:background={theme.accent}></span>
                      </span>
                    {:else}
                      <span class="qc-chip-accent" style:background={theme.accent}></span>
                      <span class="qc-chip-line" style:background={theme.ink}></span>
                    {/if}
                  </span>
                  <span class="qc-swatch-name">{t(theme.labelKey)}</span>
                </button>
              {/each}
            </div>
          </div>

          <div class="qc-section">
            <span class="qc-label" id="qc-aspect-label">{t('quoteCard.aspectLabel')}</span>
            <div class="qc-aspects" role="radiogroup" aria-labelledby="qc-aspect-label">
              {#each ASPECTS as aspect, idx (aspect.id)}
                {@const selected = activeAspect === aspect.id}
                <button
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  tabindex={selected ? 0 : -1}
                  class="qc-aspect"
                  class:on={selected}
                  data-testid="quote-card-aspect-{aspect.id}"
                  onclick={() => settings.set('quoteCardAspect', aspect.id)}
                  onkeydown={(e) => onAspectKeydown(e, idx)}
                >
                  <span>{t(aspect.key)}</span>
                  <small>{aspect.ratio}</small>
                </button>
              {/each}
            </div>
          </div>

          <div class="qc-meta-grid">
            <label class="qc-field">
              <span class="qc-label">{t('quoteCard.bookTitle')}</span>
              <input
                type="text"
                class="qc-input"
                bind:value={bookTitle}
                placeholder={t('quoteCard.bookTitlePlaceholder')}
                data-testid="quote-card-title"
              />
            </label>
            <label class="qc-field">
              <span class="qc-label">{t('quoteCard.author')}</span>
              <input
                type="text"
                class="qc-input"
                bind:value={author}
                placeholder={t('quoteCard.authorPlaceholder')}
                data-testid="quote-card-author"
              />
            </label>
          </div>

          <label class="qc-check">
            <input
              type="checkbox"
              checked={settings.quoteCardColophon}
              data-testid="quote-card-colophon"
              onchange={(e) => settings.set('quoteCardColophon', (e.currentTarget as HTMLInputElement).checked)}
            />
            <span>{t('quoteCard.colophon')}</span>
          </label>
        </div>
      </div>

      <footer class="qc-foot">
        {#if isMobile}
          <button
            type="button"
            class="qc-btn primary full"
            disabled={!canExport}
            data-testid="quote-card-share"
            onclick={() => void handleSaveOrShare()}
          >
            {t('quoteCard.sharePng')}
          </button>
        {:else}
          <button
            type="button"
            class="qc-btn"
            disabled={!canExport}
            data-testid="quote-card-copy"
            onclick={() => void handleCopy()}
          >
            {t('quoteCard.copyImage')}
          </button>
          <button
            type="button"
            class="qc-btn primary"
            disabled={!canExport}
            data-testid="quote-card-save"
            onclick={() => void handleSaveOrShare()}
          >
            {t('quoteCard.savePng')}
          </button>
        {/if}
      </footer>
    </div>
  </div>
{/if}

<style>
  .qc-backdrop {
    position: fixed;
    inset: 0;
    z-index: 64;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }
  .qc-dialog {
    width: min(980px, 100%);
    max-height: calc(100dvh - 40px);
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    box-shadow: 0 28px 64px -26px var(--shadow);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .qc-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 18px 12px 22px;
    border-bottom: 1px solid var(--line-soft);
    flex: none;
  }
  .qc-head-copy {
    min-width: 0;
  }
  .qc-head h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 19px;
    font-weight: 500;
    color: var(--ink);
    line-height: 1.25;
  }
  .qc-sub {
    margin: 3px 0 0;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .qc-close {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-2);
    flex: none;
  }
  .qc-close:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .qc-close:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .qc-body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 404px;
    min-height: 0;
    flex: 1 1 auto;
    overflow: hidden;
  }
  .qc-stage {
    background: var(--bg-rail);
    padding: 22px;
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    border-right: 1px solid var(--line-soft);
  }
  .qc-canvas {
    display: block;
    max-width: 100%;
    max-height: 480px;
    width: auto;
    height: auto;
    border-radius: var(--radius-sm);
    box-shadow: 0 22px 46px -24px var(--shadow);
  }
  .qc-controls {
    padding: 16px 18px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
  }
  .qc-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .qc-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }
  .qc-label-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .qc-label {
    font-size: 11.5px;
    font-weight: 500;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .qc-count {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .qc-count.warn {
    color: var(--shu);
  }
  .qc-textarea,
  .qc-input {
    width: 100%;
    box-sizing: border-box;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
    font-family: var(--sans);
    font-size: 13.5px;
    line-height: 1.45;
    padding: 8px 10px;
  }
  .qc-textarea {
    resize: none;
    height: 78px;
    min-height: 78px;
    font-family: var(--serif);
    font-size: 14px;
  }
  .qc-textarea:focus-visible,
  .qc-input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .qc-themes {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 4px;
  }
  .qc-swatch {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 5px 2px;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-2);
    min-width: 0;
    transition: background 0.15s var(--ease), border-color 0.15s var(--ease);
  }
  .qc-swatch:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .qc-swatch.on {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 10%, transparent);
    color: var(--ink);
  }
  .qc-swatch:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .qc-chip {
    width: 100%;
    height: 30px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    padding: 4px;
    box-sizing: border-box;
    overflow: hidden;
  }
  .qc-chip-mat {
    width: 78%;
    height: 100%;
    border-radius: 3px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
  }
  .qc-chip-accent {
    width: 14px;
    height: 2px;
    border-radius: 2px;
  }
  .qc-chip-line {
    width: 22px;
    height: 2px;
    border-radius: 2px;
    opacity: 0.72;
  }
  .qc-swatch-name {
    font-size: 10.5px;
    line-height: 1.15;
    text-align: center;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .qc-aspects {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
  }
  .qc-aspect {
    min-height: 36px;
    padding: 6px 8px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    font-size: 12.5px;
  }
  .qc-aspect small {
    font-size: 10.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .qc-aspect.on {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .qc-aspect.on small {
    color: var(--ink-2);
  }
  .qc-aspect:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .qc-meta-grid {
    display: grid;
    grid-template-columns: minmax(0, 1.85fr) minmax(0, 1fr);
    gap: 8px;
  }
  .qc-check {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--ink-2);
    cursor: pointer;
    min-height: 32px;
  }
  .qc-check input {
    accent-color: var(--akari);
    width: 16px;
    height: 16px;
  }
  .qc-foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg-rail);
    flex: none;
  }
  .qc-btn {
    min-height: 36px;
    padding: 0 16px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font-size: 13.5px;
    font-weight: 500;
  }
  .qc-btn:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .qc-btn.primary {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: transparent;
    color: var(--akari);
  }
  .qc-btn.primary:hover:not(:disabled),
  .qc-btn.primary:focus-visible {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .qc-btn.full {
    width: 100%;
    min-height: 44px;
  }
  .qc-btn:disabled {
    opacity: 0.42;
    cursor: not-allowed;
  }
  .qc-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  @media (max-width: 779px) {
    .qc-backdrop {
      align-items: flex-end;
      padding: 0;
      bottom: var(--kb, 0px);
    }
    .qc-dialog {
      width: 100%;
      max-height: calc(100dvh - var(--safe-top, 0px) - var(--kb, 0px) - 16px);
      border-radius: var(--radius-sheet-float) var(--radius-sheet-float) 0 0;
      border-left: 0;
      border-right: 0;
      border-bottom: 0;
    }
    .qc-body {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
    .qc-stage {
      padding: 10px 14px;
      border-right: 0;
      border-bottom: 1px solid var(--line-soft);
      flex: none;
    }
    .qc-canvas {
      max-height: 196px;
    }
    .qc-controls {
      overflow-y: visible;
      padding: 12px 16px;
      gap: 11px;
    }
    .qc-close {
      min-width: 44px;
      min-height: 44px;
    }
    .qc-aspect,
    .qc-check {
      min-height: 44px;
    }
    .qc-foot {
      padding: 12px 16px calc(12px + var(--safe-bottom-eff, 0px));
    }
  }
</style>
