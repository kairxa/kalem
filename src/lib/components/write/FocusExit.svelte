<script lang="ts">
  import { t } from '../../i18n';
  import { craftLenses } from '../../stores/craftLenses.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { readAloud } from '../../stores/readAloud.svelte';
  import FocusProgress from '../targets/FocusProgress.svelte';

  let { onexit }: { onexit: () => void } = $props();
  const loadComfortBar = () => import('./FocusComfortBar.svelte');
  const lensActive = $derived(craftLenses.active !== null && craftLenses.activeDocIsProse);
</script>

<button
  type="button"
  class="fhint"
  data-testid="focus-hint"
  onclick={() => {
    if (lensActive) {
      craftLenses.clear();
      editorSession.focus();
    } else {
      onexit();
    }
  }}
>
  <kbd>{t('focus.exitKey')}</kbd>{lensActive ? t('lenses.focusEscHint') : t('focus.exitHint')}
</button>
{#await loadComfortBar() then mod}
  <mod.default />
{:catch}{/await}
{#if !readAloud.visible}
  <div class="fprog-slot">
    <FocusProgress />
  </div>
{/if}

<style>
  .fhint {
    position: absolute;
    top: 14px;
    left: 22px;
    z-index: 2;
    display: inline-flex;
    gap: 8px;
    align-items: center;
    padding: 4px 10px 4px 6px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
    cursor: pointer;
    animation: fade-in 0.45s var(--ease);
    transition:
      color 0.15s var(--ease),
      background-color 0.15s var(--ease);
  }
  .fhint:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .fhint:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    color: var(--ink);
  }
  .fprog-slot {
    position: absolute;
    bottom: 26px;
    left: 50%;
    transform: translateX(-50%);
    width: 180px;
    animation: fade-in 0.45s var(--ease);
  }
  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fhint,
    .fprog-slot {
      animation: none;
    }
  }
</style>
