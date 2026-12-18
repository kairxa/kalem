<script lang="ts">
  import { untrack } from 'svelte';
  import Icon from '../../components/ui/Icon.svelte';
  import { trapSheetTab } from '../../components/ui/sheet';
  import { publishErrorText, tp } from '../i18n';
  import { publishStore } from '../store.svelte';
  import PublishAuthGate from './PublishAuthGate.svelte';
  import PublishClashView from './PublishClashView.svelte';
  import PublishQuoteLinksSection from './PublishQuoteLinksSection.svelte';
  import PublishWeeklyDrop from './PublishWeeklyDrop.svelte';
  import PublishWizard from './PublishWizard.svelte';

  let { open, opener: given = null, onclose }: { open: boolean; opener?: HTMLElement | null; onclose: () => void } = $props();

  let sheet = $state<HTMLElement | null>(null);

  const err = $derived(publishStore.error);
  const progress = $derived(publishStore.progress);

  function tabbables(): HTMLElement[] {
    if (!sheet) return [];
    const all = sheet.querySelectorAll<HTMLElement>('button, input, select, textarea, summary, [tabindex]:not([tabindex="-1"])');
    return [...all].filter((el) => {
      if (el.matches(':disabled') || el.getAttribute('tabindex') === '-1') return false;
      if (typeof el.checkVisibility === 'function') return el.checkVisibility();
      return el.offsetParent !== null;
    });
  }

  $effect(() => {
    if (!open || !sheet) return;
    const rawOpener = untrack(() => given ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      tabbables()[0]?.focus();
      if (!publishStore.plan) void publishStore.refreshAll();
    });
    return () => {
      if (rawOpener?.isConnected) rawOpener.focus();
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key === 'Tab') {
      trapSheetTab(e, sheet, tabbables());
    }
  }

  function progressLabel(stage: string, done: number, total: number): string {
    if (stage === 'uploading') return tp('publish.progress.uploading', { done, total });
    if (stage === 'creating_site') return tp('publish.progress.creating_site');
    if (stage === 'preflight') return tp('publish.progress.preflight');
    if (stage === 'committing') return tp('publish.progress.committing');
    return tp('publish.progress.syncing_snapshot');
  }
</script>

{#if open}
  <div class="scrim" aria-hidden="true" onclick={onclose}></div>
  <div
    class="sheet"
    role="dialog"
    aria-modal="true"
    aria-label={tp('publish.sheetLabel')}
    data-testid="publish-sheet"
    tabindex="-1"
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <h2>{tp('publish.title')}</h2>
      <button
        type="button"
        class="close-btn"
        data-testid="publish-close"
        aria-label={tp('publish.close')}
        title={tp('publish.close')}
        onclick={onclose}
      >
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="body">
      {#if progress}
        <div class="progress-bar" role="status" data-testid="publish-progress">
          <span>{progressLabel(progress.stage, progress.done, progress.total)}</span>
        </div>
      {/if}

      {#if err}
        <div class="err-box" role="alert" data-testid="publish-error" data-error-code={err.code}>
          <p>{publishErrorText(err.code, err.message, err.chapter_titles)}</p>
          {#if err.code === 'not_found' && publishStore.isLinked}
            <button type="button" class="btn-secondary" data-testid="publish-unlink-btn" onclick={() => void publishStore.unlinkSite()}>
              {tp('publish.drop.unlinkSite')}
            </button>
          {/if}
        </div>
      {/if}

      {#if !publishStore.signedIn}
        <PublishAuthGate />
      {:else if publishStore.clash || publishStore.offlineConfirm}
        <PublishClashView />
      {:else if !publishStore.isLinked}
        <PublishWizard />
      {:else}
        <PublishWeeklyDrop />
        <PublishQuoteLinksSection />
      {/if}
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    outline: none;
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 20px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 20px;
    color: var(--ink);
  }
  .close-btn {
    width: 26px;
    height: 26px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    display: grid;
    place-items: center;
    cursor: pointer;
  }
  .close-btn:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 20px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .progress-bar {
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    font-size: 12px;
    color: var(--ink-2);
  }
  .err-box {
    padding: 9px 11px;
    border: 1px solid color-mix(in srgb, var(--shu) 55%, transparent);
    border-radius: var(--radius-card);
    background: color-mix(in srgb, var(--shu) 7%, transparent);
    color: var(--shu);
    font-size: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .err-box p {
    margin: 0;
  }
  .btn-secondary {
    align-self: flex-start;
    padding: 4px 10px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
</style>
