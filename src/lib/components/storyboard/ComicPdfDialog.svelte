<script lang="ts">
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { save } from '../../ipc/dialog';
  import type { ComicPdfMode } from '../../ipc/types/ComicPdfMode';
  import type { CompileWarning } from '../../ipc/types/CompileWarning';
  import type { PageSize } from '../../ipc/types/PageSize';
  import { warningText } from '../../stores/compile.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Select from '../ui/Select.svelte';

  let {
    docId,
    title,
    onclose,
  }: {
    docId: string;
    title: string;
    onclose: () => void;
  } = $props();

  let mode = $state<ComicPdfMode>('artist_script');
  let pageSize = $state<PageSize>('a4');
  let spreadPairs = $state(true);
  let includeSketchUnderlay = $state(false);
  let exporting = $state(false);
  let warnings = $state<CompileWarning[]>([]);

  async function runExport() {
    if (exporting) return;
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return;
    }
    const flushed = await editorSession.flush(docId, { force: true });
    if (!flushed || editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'error');
      return;
    }
    const suffix = mode === 'artist_script' ? 'script' : 'storyboard';
    const target = await save({
      defaultPath: `${title.trim() || 'chapter'}-${suffix}.pdf`,
      filters: [{ name: 'PDF', extensions: ['pdf'] }],
    });
    if (!target) return;
    exporting = true;
    warnings = [];
    try {
      const res = await ipc.comicExportPdf(
        docId,
        {
          mode,
          page: pageSize,
          spread_pairs: spreadPairs,
          include_sketch_underlay: includeSketchUnderlay,
        },
        target,
      );
      warnings = res.warnings;
      ui.toast(t('storyboard.pdfExported', { pages: res.pages, path: res.path }), 'info');
      if (res.warnings.length === 0) onclose();
    } catch (e) {
      ui.report(e);
    } finally {
      exporting = false;
    }
  }
</script>

<div class="dlg-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dlg" role="dialog" aria-modal="true" aria-label={t('storyboard.pdfTitle')} data-testid="comic-pdf-dialog">
    <header class="dlg-head">
      <h2>{t('storyboard.pdfTitle')}</h2>
      <button type="button" class="close-btn" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
    </header>

    <div class="field">
      <span class="lbl" id="comic-pdf-mode-lbl">{t('storyboard.pdfMode')}</span>
      <Select
        labelledby="comic-pdf-mode-lbl"
        testid="comic-pdf-mode"
        value={mode}
        options={[
          { value: 'artist_script', label: t('storyboard.pdfArtistScript') },
          { value: 'rough_storyboard', label: t('storyboard.pdfRoughStoryboard') },
        ]}
        onchange={(v) => (mode = v as ComicPdfMode)}
      />
    </div>

    <div class="field">
      <span class="lbl" id="comic-pdf-size-lbl">{t('storyboard.pdfPageSize')}</span>
      <Select
        labelledby="comic-pdf-size-lbl"
        testid="comic-pdf-page-size"
        value={pageSize}
        options={[
          { value: 'a4', label: 'A4' },
          { value: 'letter', label: 'Letter' },
        ]}
        onchange={(v) => (pageSize = v as PageSize)}
      />
    </div>

    {#if mode === 'rough_storyboard'}
      <label class="check-row">
        <input type="checkbox" data-testid="comic-pdf-spread-pairs" bind:checked={spreadPairs} />
        <span>{t('storyboard.pdfSpreadPairs')}</span>
      </label>
      <label class="check-row">
        <input
          type="checkbox"
          data-testid="comic-pdf-include-underlay"
          bind:checked={includeSketchUnderlay}
        />
        <span>{t('storyboard.pdfIncludeUnderlay')}</span>
      </label>
    {/if}

    {#if warnings.length > 0}
      <ul class="warn-list" data-testid="comic-pdf-warnings">
        {#each warnings as w, idx (idx)}
          <li>{warningText(w)}</li>
        {/each}
      </ul>
    {/if}

    <footer class="dlg-foot">
      <button
        type="button"
        class="btn primary"
        disabled={exporting}
        data-testid="comic-pdf-export-btn"
        onclick={() => void runExport()}
      >{t('storyboard.pdfExportAction')}</button>
    </footer>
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
    max-width: 440px;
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
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lbl {
    font-size: 0.76rem;
    color: var(--ink-2);
  }
  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.82rem;
  }
  .warn-list {
    margin: 0;
    padding-left: 18px;
    color: var(--shu);
    font-size: 0.78rem;
  }
  .dlg-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 6px 12px;
    cursor: pointer;
    font: inherit;
    font-size: 0.82rem;
  }
  .btn.primary {
    background: var(--akari);
    border-color: var(--akari);
    color: var(--bg);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
