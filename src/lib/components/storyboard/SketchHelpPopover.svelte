<script lang="ts">
  import { t } from '../../i18n';

  let { onclose }: { onclose: () => void } = $props();

  const ROWS: readonly { key: string; label: () => string }[] = [
    { key: 'P / E / B / K', label: () => `${t('storyboard.sketchToolPen')} / ${t('storyboard.sketchToolEraser')} / ${t('storyboard.sketchToolBox')} / ${t('storyboard.sketchToolKnife')}` },
    { key: '1 – 4', label: () => t('storyboard.sketchInkColors') },
    { key: '[ / ]', label: () => t('storyboard.sketchSizes') },
    { key: 'L', label: () => `${t('storyboard.sketchLayerRough')} / ${t('storyboard.sketchLayerInk')}` },
    { key: 'G / D', label: () => `${t('storyboard.sketchGuides')} / ${t('storyboard.sketchDimPaper')}` },
    { key: '+ / − / 0', label: () => `${t('storyboard.sketchZoomIn')} / ${t('storyboard.sketchZoomOut')} / ${t('storyboard.sketchZoomFit')}` },
    { key: 'Space', label: () => t('storyboard.sketchWhisperPan') },
    { key: 'Shift + K', label: () => t('storyboard.sketchToolKnifeHint') },
    { key: 'Ctrl+Z / Y', label: () => `${t('storyboard.sketchUndo')} / ${t('storyboard.sketchRedo')}` },
    { key: 'Esc', label: () => t('storyboard.sketchDone') },
  ];
</script>

<div class="sk-help-pop" role="dialog" aria-label={t('storyboard.sketchShortcuts')} data-testid="sketch-help-popover">
  <div class="sk-help-head">
    <strong>{t('storyboard.sketchShortcuts')}</strong>
    <button type="button" class="sk-help-close" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
  </div>
  <dl class="sk-help-list">
    {#each ROWS as row (row.key)}
      <div class="sk-help-row">
        <dt><kbd>{row.key}</kbd></dt>
        <dd>{row.label()}</dd>
      </div>
    {/each}
  </dl>
</div>

<style>
  .sk-help-pop {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    z-index: 25;
    width: 280px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    padding: 10px 12px;
    box-shadow: 0 10px 28px color-mix(in oklch, var(--shadow) 36%, transparent);
    font-size: 0.76rem;
    color: var(--ink);
  }
  .sk-help-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 8px;
    font-size: 0.78rem;
  }
  .sk-help-close {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    font: inherit;
    font-size: 1rem;
    line-height: 1;
  }
  .sk-help-close:hover {
    color: var(--ink);
    background: var(--bg);
  }
  .sk-help-close:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .sk-help-list {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .sk-help-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .sk-help-row dt {
    margin: 0;
    flex-shrink: 0;
  }
  .sk-help-row kbd {
    font-family: ui-monospace, monospace;
    font-size: 0.68rem;
    padding: 1px 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
  }
  .sk-help-row dd {
    margin: 0;
    color: var(--ink-2);
    text-align: right;
  }
</style>
