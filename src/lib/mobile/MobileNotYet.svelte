<script lang="ts">
  import { t, type MessageKey } from '../i18n';
  import { ui } from '../stores/ui.svelte';
  import { mobile } from './hooks.svelte';

  const VIEW_LABELS: Record<string, MessageKey> = {
    corkboard: 'view.corkboard',
    outliner: 'view.outliner',
    history: 'view.history',
    conflicts: 'history.tabConflicts',
    names: 'names.title',
    plot: 'view.plot',
    plan: 'plan.title',
    research: 'research.title',
    compile: 'compile.open',
    snapshot: 'snapshot.title',
  };

  const title = $derived(mobile.notYetView ? t(VIEW_LABELS[mobile.notYetView] ?? 'view.write') : '');

  function backToWrite(): void {
    mobile.closeNotYet();
    ui.view = 'write';
  }
</script>

{#if mobile.notYetView}
  <section
    class="m-notyet"
    class:phone-land={mobile.form === 'phone-land'}
    aria-label={title}
    data-testid="mobile-not-yet"
    data-view={mobile.notYetView}
  >
    <div class="m-ny-box">
      <div class="m-ny-kick">{title}</div>
      <p class="m-ny-line">{t('mobile.notYet')}</p>
      <p class="m-ny-detail">{t(mobile.notYetView === 'research' ? 'mobile.notYetResearch' : 'mobile.notYetOther')}</p>
      <button type="button" class="m-ny-back" data-testid="mobile-not-yet-back" onclick={backToWrite}>
        {t('mobile.notYetBack')}
      </button>
    </div>
  </section>
{/if}

<style>
  .m-notyet {
    position: fixed;
    inset: var(--safe-top, 0px) var(--safe-right, 0px) calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px)) var(--safe-left, 0px);
    z-index: 22;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--bg);
  }
  .m-notyet.phone-land {
    inset: var(--safe-top, 0px) var(--safe-right, 0px) calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px)) calc(72px + var(--safe-left, 0px));
  }
  .m-ny-box {
    max-width: 340px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }
  .m-ny-kick {
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-ny-line {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    line-height: 1.4;
    color: var(--ink);
    text-wrap: balance;
  }
  .m-ny-detail {
    margin: -4px 0 0;
    max-width: 34ch;
    font-size: 14px;
    line-height: 1.5;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .m-ny-back {
    position: relative;
    margin-top: 10px;
    min-height: 44px;
    padding: 0 22px;
    color: var(--akari);
    font-size: 15px;
    font-weight: 500;
    transition: color 0.15s;
  }
  .m-ny-back::before {
    content: '';
    position: absolute;
    inset: 4px 0;
    border-radius: 999px;
    border: 1px solid color-mix(in oklch, var(--akari) 58%, transparent);
    pointer-events: none;
    transition: background-color 0.15s;
  }
  .m-ny-back:hover,
  .m-ny-back:focus-visible {
    color: var(--ink);
    outline: none;
  }
  .m-ny-back:hover::before,
  .m-ny-back:focus-visible::before {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
  }
  .m-ny-back:focus-visible::before {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
