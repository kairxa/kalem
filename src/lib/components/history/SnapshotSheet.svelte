<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { history } from '../../stores/history.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let title = $state('');
  let saving = $state(false);

  $effect(() => {
    if (!ui.snapshotOpen || !sheet) return;
    const opener = untrack(() => document.activeElement) as HTMLElement | null;
    untrack(() => {
      title = '';
      sheet?.querySelector<HTMLInputElement>('input')?.focus();
    });
    return () => {
      if (opener?.isConnected) opener.focus();
      else editorSession.focus();
    };
  });

  function close() {
    ui.snapshotOpen = false;
  }

  async function save() {
    if (saving) return;
    saving = true;
    try {
      await editorSession.flushAll();
      await ipc.historySnapshot(title.trim() || null);
      close();
      ui.toast(t('snapshot.saved'), 'info', { key: 'snapshot' });
      history.onCommitted();
    } catch (e) {
      ui.report(e);
    } finally {
      saving = false;
    }
  }

  function tabbables(): HTMLElement[] {
    return sheetTabbables(sheet);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Enter' && e.target instanceof HTMLInputElement) {
      e.preventDefault();
      void save();
    } else if (e.key === 'Tab') {
      trapSheetTab(e, sheet, tabbables());
    }
  }
</script>

{#if ui.snapshotOpen}
  <div class="scrim" role="presentation" data-testid="snapshot-scrim" onclick={close}></div>
  <div
    class="sheet"
    role="dialog" data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-h"
    aria-describedby="{uid}-d"
    tabindex="-1"
    data-testid="snapshot-sheet"
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <h2 id="{uid}-h">{t('snapshot.title')}</h2>
      <button class="x" title={t('snapshot.cancel')} aria-label={t('snapshot.cancel')} onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </header>
    <p class="lede" id="{uid}-d">{t('snapshot.lede')}</p>
    <div class="field">
      <label for="{uid}-t">{t('snapshot.name')}</label>
      <input id="{uid}-t" type="text" bind:value={title} placeholder={t('snapshot.namePlaceholder')} data-testid="snapshot-title" autocomplete="off" spellcheck="false" />
    </div>
    <div class="sheet-actions">
      <button class="btn-cancel" onclick={close}>{t('snapshot.cancel')}</button>
      <button class="btn-action" data-testid="snapshot-save" disabled={saving} onclick={() => void save()}>
        <Icon name="snapshot" size={14} />{t('snapshot.save')}
      </button>
    </div>
    <p class="hint"><kbd>{t('snapshot.key')}</kbd>{t('snapshot.keyHint')}</p>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.24s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 12px 22px 32px;
    z-index: 41;
    animation: slide 0.32s var(--ease);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    text-wrap: balance;
  }
  .x {
    width: 28px;
    height: 28px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    align-self: center;
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .lede {
    margin: 18px 0 18px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 18px;
  }
  .field label {
    font-size: 13px;
    color: var(--ink-2);
  }
  .field input {
    padding: 7px 9px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-family: var(--serif);
    font-size: 16px;
  }
  .field input::placeholder {
    color: var(--ink-3);
    font-style: italic;
  }
  .field input:focus {
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    outline: none;
  }
  .hint {
    margin: 22px 0 0;
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 12px;
    color: var(--ink-3);
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .scrim {
      animation: none;
    }
  }
</style>
