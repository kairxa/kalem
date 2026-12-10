<script lang="ts">
  import { t } from '../../i18n';
  import { isMobileOs } from '../../platform';
  import { notes } from '../../stores/notes.svelte';
  import { revision } from '../../stores/revision.svelte';
  import { ui } from '../../stores/ui.svelte';
  import RevisionPill from './RevisionPill.svelte';

  let { scene, comic = false }: { scene: boolean; comic?: boolean } = $props();
  const notesCount = $derived(notes.comments.length + notes.footnotes.length);
</script>

<div class="mtop" data-testid="margin-header" data-revising={revision.status.current !== null ? 'true' : 'false'}>
  {#if comic}
    <div class="mtabs" role="tablist" aria-label={t('editor.margin')} data-testid="margin-comic-tabs">
      <button
        type="button"
        role="tab"
        aria-selected={ui.comicMarginTab === 'page'}
        class:active={ui.comicMarginTab === 'page'}
        data-testid="margin-tab-page"
        onclick={() => (ui.comicMarginTab = 'page')}
      >{t('storyboard.marginTabPage')}</button>
      <button
        type="button"
        role="tab"
        aria-selected={ui.comicMarginTab === 'notes'}
        class:active={ui.comicMarginTab === 'notes'}
        data-testid="margin-tab-notes"
        onclick={() => (ui.comicMarginTab = 'notes')}
      >
        <span>{t('storyboard.marginTabNotes')}</span>
        {#if notesCount > 0}
          <span class="mcount">{notesCount}</span>
        {/if}
      </button>
    </div>
  {:else}
    <span class="label" data-testid="margin-header-label">{t('margin.header')}</span>
  {/if}
  <RevisionPill {scene} idleLabel={isMobileOs() ? t('mobile.startRevision') : undefined} />
</div>

<style>
  .mtop {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 5;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-3);
    letter-spacing: 0.02em;
  }
  .mtabs {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 1px;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
  }
  .mtabs button {
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    padding: 2px 7px;
    font: inherit;
    font-size: 11px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .mtabs button.active {
    background: var(--bg-raise);
    color: var(--ink);
    font-weight: 600;
  }
  .mtabs button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .mcount {
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
</style>
