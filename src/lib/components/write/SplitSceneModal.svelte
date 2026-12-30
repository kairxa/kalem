<script lang="ts">
  import { t } from '../../i18n';
  import { sceneOps } from '../../stores/sceneOps.svelte';
  import { focusDialog, sheetKeys } from '../ui/sheet';

  const modal = $derived(sceneOps.splitModal);
  let title = $state('');
  let backdropEl = $state<HTMLDivElement | null>(null);

  $effect(() => {
    if (modal) title = modal.defaultTitle;
  });

  function wordLabel(n: number): string {
    return n === 1 ? t('count.word1', { n }) : t('count.words', { n });
  }

  async function submit(e: Event) {
    e.preventDefault();
    if (!modal || sceneOps.busy) return;
    await sceneOps.confirmSplit(title);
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
    aria-labelledby="split-scene-heading"
    data-testid="split-scene-modal"
    tabindex="-1"
    onkeydown={onKeydown}
    onclick={(e) => {
      if (e.target === e.currentTarget && !sceneOps.busy) sceneOps.closeModals();
    }}
  >
    <form class="card" onsubmit={submit}>
      <h2 id="split-scene-heading">{t('sceneOps.splitTitle')}</h2>
      <p class="counts">
        {t('sceneOps.splitCountsWords', { first: wordLabel(modal.part1Words), second: wordLabel(modal.part2Words) })}
      </p>
      {#if modal.part2Preview}
        <p class="preview">“{modal.part2Preview}”</p>
      {/if}
      <label class="field">
        <span>{t('sceneOps.newSceneTitle')}</span>
        <input
          type="text"
          bind:value={title}
          data-testid="split-scene-title"
          maxlength="160"
          disabled={sceneOps.busy}
          required
        />
      </label>
      {#if sceneOps.modalError}
        <p class="error-msg" role="alert" data-testid="split-scene-error">{sceneOps.modalError}</p>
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
          data-testid="split-scene-confirm"
          disabled={sceneOps.busy || !title.trim()}
        >
          {t('sceneOps.splitConfirm')}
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
    width: min(440px, 100%);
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
  .counts {
    margin: 0;
    font-size: 13px;
    color: var(--ink-2);
  }
  .preview {
    margin: 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--bg-raise);
    font-family: var(--prose-font);
    font-size: 13px;
    color: var(--ink-2);
  }
  .error-msg {
    margin: 0;
    padding: 8px 10px;
    border-radius: 6px;
    background: var(--bg-raise);
    font-size: 12.5px;
    color: var(--shu);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  input {
    min-height: 36px;
    padding: 6px 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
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
    input {
      min-height: 44px;
    }
  }
  :global([data-mobile-form]) .btn,
  :global([data-mobile-form]) input {
    min-height: 44px;
  }
</style>
