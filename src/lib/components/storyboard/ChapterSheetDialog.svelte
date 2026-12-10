<script lang="ts">
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { save } from '../../ipc/dialog';
  import type { SheetMode } from '../../ipc/types/SheetMode';
  import { isMobileOs } from '../../platform';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { ui } from '../../stores/ui.svelte';
  import {
    formatLineForSheet,
    formatPageSheet,
    formatSheet,
    type SpreadLayout,
    type StoryboardDoc,
  } from '../../storyboard/index';

  let {
    docId,
    title,
    parsed,
    spreadLayout,
    onclose,
  }: {
    docId: string;
    title: string;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
    onclose: () => void;
  } = $props();

  let mode = $state<SheetMode>('lettering');
  let includeSfx = $state(false);
  let showAsText = $state(false);
  const android = isMobileOs();

  const fullText = $derived(formatSheet(parsed, spreadLayout, mode, includeSfx));

  async function copyText(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      ui.toast(t('storyboard.sheetCopied'), 'info');
    } catch (e) {
      ui.report(e);
    }
  }

  function pageText(blockIndex: number): string {
    const blk = parsed.blocks[blockIndex];
    return blk ? formatPageSheet(blk, mode, includeSfx) : '';
  }

  async function saveTxt() {
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return;
    }
    const flushed = await editorSession.flush(docId, { force: true });
    if (!flushed || editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'error');
      return;
    }
    const target = await save({
      defaultPath: `${title.trim() || 'chapter'}-${mode}.txt`,
      filters: [{ name: 'Text', extensions: ['txt'] }],
    });
    if (!target) return;
    try {
      const saved = await ipc.storyboardSheetSave(docId, mode, target, includeSfx);
      ui.toast(t('storyboard.sheetSaved', { path: saved }), 'info');
    } catch (e) {
      ui.report(e);
    }
  }
</script>

<div class="dlg-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dlg" role="dialog" aria-modal="true" aria-label={t('storyboard.sheetTitle')} data-testid="chapter-sheet-dialog">
    <header class="dlg-head">
      <h2>{t('storyboard.sheetTitle')}</h2>
      <button type="button" class="close-btn" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
    </header>

    <div class="sheet-bar">
      <div class="seg" role="tablist" aria-label={t('storyboard.sheetTitle')}>
        <button
          type="button"
          role="tab"
          aria-selected={mode === 'lettering'}
          class:active={mode === 'lettering'}
          data-testid="sheet-mode-lettering"
          onclick={() => (mode = 'lettering')}
        >{t('storyboard.sheetLettering')}</button>
        <button
          type="button"
          role="tab"
          aria-selected={mode === 'balloons'}
          class:active={mode === 'balloons'}
          data-testid="sheet-mode-balloons"
          onclick={() => (mode = 'balloons')}
        >{t('storyboard.sheetBalloons')}</button>
        <button
          type="button"
          role="tab"
          aria-selected={mode === 'full'}
          class:active={mode === 'full'}
          data-testid="sheet-mode-full"
          onclick={() => (mode = 'full')}
        >{t('storyboard.sheetFull')}</button>
      </div>

      <div class="sheet-acts">
        <button
          type="button"
          class="btn"
          class:active={showAsText}
          aria-pressed={showAsText}
          data-testid="sheet-show-text"
          onclick={() => (showAsText = !showAsText)}
        >{t('storyboard.sheetShowText')}</button>
        <button type="button" class="btn" data-testid="sheet-copy-all" onclick={() => void copyText(fullText)}>
          {t('storyboard.sheetCopyAll')}
        </button>
        {#if !android}
          <button type="button" class="btn primary" data-testid="sheet-save-txt" onclick={() => void saveTxt()}>
            {t('storyboard.sheetSaveTxt')}
          </button>
        {/if}
      </div>
    </div>

    {#if mode === 'balloons'}
      <div class="sheet-sub">
        <label class="sfx-check">
          <input type="checkbox" bind:checked={includeSfx} data-testid="sheet-include-sfx" />
          <span>{t('storyboard.sheetIncludeSfx')}</span>
        </label>
      </div>
    {/if}

    <div class="sheet-body" data-testid="sheet-body">
      {#if !fullText.trim()}
        <p class="empty">{t('storyboard.sheetEmpty')}</p>
      {:else if showAsText}
        <textarea
          readonly
          class="raw-text"
          aria-label={t('storyboard.sheetRawTextLabel')}
          data-testid="sheet-raw-text"
          value={fullText}
        ></textarea>
      {:else}
        {#each parsed.blocks as blk (blk.index)}
          {#if blk.kind !== 'blank'}
            {@const pTxt = pageText(blk.index)}
            {#if pTxt}
              <section class="page-sec">
                <div class="page-head">
                  <span>{blk.label ? `#${blk.index + 1} — ${blk.label}` : `#${blk.index + 1}`}</span>
                  <button
                    type="button"
                    class="mini-btn"
                    data-testid={`sheet-copy-page-${blk.index}`}
                    onclick={() => void copyText(pTxt)}
                  >{t('storyboard.sheetCopyPage')}</button>
                </div>
                {#each blk.panels as panel, pIdx (pIdx)}
                  {#each panel.lines as ln, lIdx (lIdx)}
                    {@const out = formatLineForSheet(ln, mode, includeSfx)}
                    {#if out !== null}
                      <button
                        type="button"
                        class="bubble-row"
                        onclick={() => void copyText(out)}
                      >{out}</button>
                    {/if}
                  {/each}
                {/each}
              </section>
            {/if}
          {/if}
        {/each}
      {/if}
    </div>
  </div>
</div>

<style>
  .dlg-back {
    position: fixed;
    inset: 0;
    z-index: 80;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }
  .dlg {
    width: 100%;
    max-width: 620px;
    max-height: 85vh;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--bg-raise);
    color: var(--ink);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--sans);
    font-size: 0.84rem;
  }
  .dlg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .dlg-head h2 {
    margin: 0;
    font-size: 1rem;
  }
  .close-btn {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 1.2rem;
    cursor: pointer;
  }
  .sheet-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .seg {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
  }
  .seg button {
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-2);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
  }
  .seg button.active {
    background: var(--akari);
    color: var(--bg);
    font-weight: 600;
  }
  .sheet-acts {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .sheet-sub {
    display: flex;
    align-items: center;
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: var(--bg);
  }
  .sfx-check {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    font-size: 0.8rem;
  }
  .raw-text {
    width: 100%;
    min-height: 260px;
    flex: 1 1 auto;
    resize: vertical;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: var(--bg);
    color: var(--ink);
    padding: 10px 12px;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.78rem;
    line-height: 1.5;
  }
  .btn.active {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 14%, var(--bg));
  }
  .sheet-body {
    flex: 1 1 auto;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .page-sec {
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-weight: 600;
    font-size: 0.78rem;
    color: var(--ink-2);
    margin-bottom: 4px;
  }
  .bubble-row {
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink);
    text-align: left;
    padding: 4px 6px;
    cursor: pointer;
    font-family: ui-monospace, monospace;
    font-size: 0.78rem;
    white-space: pre-wrap;
  }
  .bubble-row:hover {
    background: var(--bg-raise);
  }
  .empty {
    color: var(--ink-3);
    margin: 20px auto;
  }
  .btn,
  .mini-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
  }
  .btn.primary {
    background: var(--akari);
    border-color: var(--akari);
    color: var(--bg);
  }
</style>
