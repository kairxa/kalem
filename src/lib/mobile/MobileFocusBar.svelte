<script lang="ts">
  import Icon from '../components/ui/Icon.svelte';
  import { t } from '../i18n';
  import { editorSession, SAVE_HINT } from '../stores/editorSession.svelte';
  import { settings } from '../stores/settings.svelte';
  import { stats } from '../stores/stats.svelte';
  import { SAVE_LABEL } from './spineFormat';

  let { onexit }: { onexit: () => void } = $props();

  const active = $derived(editorSession.active);
  const progressPct = $derived(Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)));
</script>

<div class="m-fbar" data-testid="mobile-focus-bar">
  <button type="button" class="m-fexit" data-testid="focus-exit" onclick={onexit}>
    <Icon name="focus" size={16} />
    <span>{t('mobile.focusExit')}</span>
  </button>
  <div class="m-fprog">
    {#if active}
      {#if active.save === 'unsaved' && !active.orphan}
        {@const hint = `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}`}
        <button
          type="button"
          class="m-fsave m-save-retry"
          data-state="unsaved"
          data-testid="save-state"
          data-error={active.error ?? undefined}
          title={hint}
          aria-label={hint}
          onclick={() => void editorSession.flushAll()}
        >
          <i></i><span>{t(SAVE_LABEL.unsaved)}</span>
        </button>
      {:else}
        <span
          class="m-fsave"
          data-state={active.save}
          data-testid="save-state"
          data-error={active.error ?? undefined}
          title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
        >
          <i></i><span>{t(SAVE_LABEL[active.save])}</span>
        </span>
      {/if}
    {/if}
    {#if settings.showTargets}
      <div class="m-fmeter" aria-hidden="true"><span style:width="{progressPct}%"></span></div>
      <span class="m-fsess">{stats.mobileSessionText}</span>
    {/if}
  </div>
</div>

<style>
  .m-fbar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    z-index: 26;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px calc(16px + var(--safe-right, 0px)) calc(12px + var(--safe-bottom-eff, 0px)) calc(16px + var(--safe-left, 0px));
    background: var(--bg);
  }
  .m-fexit {
    min-height: 44px;
    padding: 0 16px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: color-mix(in oklch, var(--bg) 82%, transparent);
    color: var(--ink-2);
    font-size: 14px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .m-fprog {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 3px;
  }
  .m-fsave {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 18px;
    line-height: 18px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .m-save-retry {
    position: relative;
    min-height: 0;
    cursor: pointer;
    text-decoration: underline dotted color-mix(in oklch, var(--shu) 60%, transparent) 1px;
    text-underline-offset: 2px;
  }
  .m-save-retry::after {
    content: '';
    position: absolute;
    inset: -13px -8px;
  }
  .m-save-retry:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .m-fsave i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    display: none;
  }
  .m-fsave[data-state='dirty'] i {
    display: inline-block;
    background: var(--ink-3);
  }
  .m-fsave[data-state='saving'] i {
    display: inline-block;
    background: var(--akari);
  }
  .m-fsave[data-state='unsaved'] {
    color: var(--shu);
  }
  .m-fsave[data-state='unsaved'] i {
    display: inline-block;
    background: var(--shu);
  }
  .m-fmeter {
    width: 120px;
    height: 1px;
    border-radius: 2px;
    background: color-mix(in oklch, var(--ink-3) 40%, transparent);
    overflow: visible;
  }
  .m-fmeter span {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    border-radius: 2px;
    background: var(--akari);
  }
  .m-fsess {
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
</style>
