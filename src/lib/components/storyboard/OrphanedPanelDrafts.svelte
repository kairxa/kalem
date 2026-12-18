<script lang="ts">
  import { t } from '../../i18n';
  import { ui } from '../../stores/ui.svelte';
  import type { StoryboardDoc } from '../../storyboard/index';
  import { panelDrafts, type PanelDraftEntry } from '../../storyboard/panelDrafts.svelte';

  let {
    docId,
    parsed,
    blockIndex = null,
  }: {
    docId: string;
    parsed: StoryboardDoc;
    blockIndex?: number | null;
  } = $props();

  const orphaned = $derived(panelDrafts.orphanedFor(docId, parsed, blockIndex));

  async function copyDraft(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      ui.toast(t('storyboard.sheetCopied'), 'info');
    } catch {
      ui.toast(t('storyboard.errBodyChanged'), 'warn');
    }
  }

  function discardDraft(entry: PanelDraftEntry): void {
    panelDrafts.useLatest(entry.docId, entry.blockIndex, entry.blockKind, entry.panelKey);
  }
</script>

{#if orphaned.length > 0}
  <div class="orphan-list" data-testid="orphaned-panel-drafts">
    {#each orphaned as entry (`${entry.docId}:${entry.blockIndex}:${entry.blockKind}:${entry.panelKey}`)}
      <div class="orphan-card" data-testid={`orphan-draft-${entry.blockIndex}-${entry.panelKey}`}>
        <div class="orphan-head">
          <span class="orphan-dot" aria-hidden="true"></span>
          <span class="orphan-msg">{t('storyboard.panelChangedElsewhere')}</span>
        </div>
        {#if entry.draft.trim()}
          <pre class="orphan-preview">{entry.draft.trim()}</pre>
        {/if}
        <div class="orphan-acts">
          <button
            type="button"
            class="orphan-btn"
            data-testid={`orphan-copy-${entry.blockIndex}-${entry.panelKey}`}
            onclick={() => void copyDraft(entry.draft)}
          >{t('storyboard.copyMyText')}</button>
          <button
            type="button"
            class="orphan-btn"
            data-testid={`orphan-discard-${entry.blockIndex}-${entry.panelKey}`}
            onclick={() => discardDraft(entry)}
          >{t('storyboard.useLatest')}</button>
        </div>
      </div>
    {/each}
  </div>
{/if}

<style>
  .orphan-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 8px;
  }
  .orphan-card {
    border: 1px solid color-mix(in oklch, var(--shu) 45%, var(--line));
    border-radius: var(--radius-card);
    background: color-mix(in oklch, var(--shu) 7%, var(--bg));
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .orphan-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.76rem;
    color: var(--ink);
  }
  .orphan-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--shu);
    flex-shrink: 0;
  }
  .orphan-msg {
    line-height: 1.35;
  }
  .orphan-preview {
    margin: 0;
    padding: 6px 8px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink-2);
    font-family: var(--sans);
    font-size: 0.75rem;
    line-height: 1.4;
    white-space: pre-wrap;
    max-height: 84px;
    overflow: auto;
  }
  .orphan-acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .orphan-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 4px 10px;
    min-height: 32px;
    font: inherit;
    font-size: 0.75rem;
    cursor: pointer;
  }
  .orphan-btn:hover {
    border-color: var(--akari);
  }
  .orphan-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
