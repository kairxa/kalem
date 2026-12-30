<script lang="ts">
  import { t } from '../../i18n';
  import type { MergeCompileChoice, MergeSeparator } from '../../ipc';
  import { project } from '../../stores/project.svelte';
  import { sceneOps } from '../../stores/sceneOps.svelte';
  import { labelForMetadataDiff } from '../../writing/sceneOpsErrors';
  import { focusDialog, sheetKeys } from '../ui/sheet';

  const modal = $derived(sceneOps.mergeModal);
  let separator = $state<MergeSeparator>('blank_line');
  let compileChoice = $state<MergeCompileChoice | null>(null);
  let backdropEl = $state<HTMLDivElement | null>(null);

  $effect(() => {
    if (modal) {
      separator = 'blank_line';
      compileChoice = modal.mixed_compile && modal.target_folder_excluded ? 'exclude' : null;
    }
  });

  const needsCompileChoice = $derived(Boolean(modal?.mixed_compile && compileChoice === null));
  const canConfirm = $derived(Boolean(modal && !modal.exceeded_cap && !needsCompileChoice && !sceneOps.busy));
  const diffLabels = $derived(
    modal ? modal.metadata_diffs.map((k) => labelForMetadataDiff(k, project.info?.fields)) : [],
  );

  function wordLabel(n: number): string {
    return n === 1 ? t('count.word1', { n }) : t('count.words', { n });
  }

  async function submit(e: Event) {
    e.preventDefault();
    if (!canConfirm) return;
    await sceneOps.confirmMerge(separator, compileChoice);
  }

  function onKeydown(e: KeyboardEvent) {
    sheetKeys(e, backdropEl, () => {
      if (!sceneOps.busy) sceneOps.closeModals();
    });
  }
</script>

{#if modal}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class="backdrop"
    bind:this={backdropEl}
    {@attach focusDialog}
    role="dialog"
    aria-modal="true"
    aria-labelledby="merge-scenes-heading"
    data-testid="merge-scenes-modal"
    tabindex="-1"
    onkeydown={onKeydown}
    onclick={(e) => {
      if (e.target === e.currentTarget && !sceneOps.busy) sceneOps.closeModals();
    }}
  >
    <form class="card" onsubmit={submit}>
      <h2 id="merge-scenes-heading">{t('sceneOps.mergeTitle')}</h2>
      <ol class="scene-list">
        {#each modal.items as item, idx}
          <li>
            <span class="title">{item.title}</span>
            <span class="meta">
              {#if idx === 0}{t('sceneOps.keptScene')} · {/if}
              {wordLabel(item.words)}
            </span>
          </li>
        {/each}
      </ol>

      {#if modal.non_adjacent}
        <p class="notice">{t('sceneOps.nonAdjacentWarning')}</p>
      {/if}

      {#if diffLabels.length > 0}
        <p class="notice">
          {t('sceneOps.metadataDiffs', { fields: diffLabels.join(', ') })}
        </p>
      {/if}

      {#if modal.exceeded_cap}
        <p class="notice warn">{t('sceneOps.mergeTooLarge')}</p>
      {/if}

      <fieldset class="group">
        <legend>{t('sceneOps.separatorLabel')}</legend>
        <label class="radio">
          <input type="radio" name="merge-sep" value="blank_line" bind:group={separator} />
          <span>{t('sceneOps.sepBlankLine')}</span>
        </label>
        <label class="radio">
          <input type="radio" name="merge-sep" value="scene_break" bind:group={separator} />
          <span>{t('sceneOps.sepSceneBreak')}</span>
        </label>
      </fieldset>

      {#if modal.mixed_compile}
        <fieldset class="group" data-testid="merge-compile-group">
          <legend>{t('sceneOps.mixedCompileHeading')}</legend>
          <label class="radio" class:disabled={modal.target_folder_excluded}>
            <input
              type="radio"
              name="merge-compile"
              value="include"
              bind:group={compileChoice}
              disabled={modal.target_folder_excluded}
              data-testid="merge-compile-include"
            />
            <span>
              {t('sceneOps.compileInclude')}
              {#if modal.target_folder_excluded}
                <em class="reason">({t('sceneOps.folderLeftOut')})</em>
              {/if}
            </span>
          </label>
          <label class="radio">
            <input
              type="radio"
              name="merge-compile"
              value="exclude"
              bind:group={compileChoice}
              data-testid="merge-compile-exclude"
            />
            <span>{t('sceneOps.compileExclude')}</span>
          </label>
        </fieldset>
      {/if}

      {#if sceneOps.modalError}
        <p class="notice warn" role="alert" data-testid="merge-scenes-error">{sceneOps.modalError}</p>
      {/if}

      <div class="actions">
        <button
          type="button"
          class="btn"
          disabled={sceneOps.busy}
          onclick={() => sceneOps.closeModals()}
        >
          {t('common.cancel')}
        </button>
        <button
          type="submit"
          class="btn primary"
          data-testid="merge-scenes-confirm"
          disabled={!canConfirm}
        >
          {t('sceneOps.mergeConfirm')}
        </button>
      </div>
    </form>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: color-mix(in oklch, var(--shadow) 42%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
  }
  .card {
    width: min(480px, 100%);
    max-height: 90vh;
    overflow-y: auto;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: 0 12px 32px color-mix(in oklch, var(--shadow) 36%, transparent);
  }
  h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 21px;
    font-weight: 400;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .scene-list {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    color: var(--ink);
  }
  .scene-list li {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .meta {
    color: var(--ink-2);
    white-space: nowrap;
  }
  .notice {
    margin: 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--bg-raise);
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .notice.warn {
    color: var(--shu);
  }
  .group {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 10px 12px;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  legend {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--ink-2);
    padding: 0 4px;
  }
  .radio {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  .radio input {
    accent-color: var(--akari);
  }
  .radio.disabled {
    opacity: 0.6;
    cursor: default;
  }
  .reason {
    color: var(--ink-2);
    font-style: normal;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
  .btn {
    min-height: 36px;
    padding: 0 14px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .btn.primary {
    background: transparent;
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
  }
  .btn.primary:hover:not(:disabled),
  .btn.primary:focus-visible:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  @media (max-width: 640px) {
    .btn,
    .radio {
      min-height: 44px;
    }
  }
  :global([data-mobile-form]) .btn,
  :global([data-mobile-form]) .radio {
    min-height: 44px;
  }
</style>
