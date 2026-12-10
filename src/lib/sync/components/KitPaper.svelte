<script lang="ts">
  import { save } from '../../ipc/dialog';
  import { sync } from '../../ipc/sync';
  import { isMobileOs, os } from '../../platform';
  import { ui } from '../../stores/ui.svelte';
  import { ts } from '../i18n';
  import { basename, kitGroups } from '../flows/shared';

  let { login, key }: { login: string; key: string } = $props();

  let saving = $state(false);
  let line = $state<string | null>(null);

  const groups = $derived(kitGroups(key));

  async function saveKit(): Promise<void> {
    if (saving) return;
    const path = await save();
    if (!path) return;
    saving = true;
    line = null;
    try {
      await sync.syncKitSave(path);
      ui.toast(ts('sync.kit.fileSaved', { name: basename(path) }), 'info');
    } catch {
      line = ts('sync.kit.saveFailed');
    } finally {
      saving = false;
    }
  }

  function printKit(): void {
    document.body.classList.add('print-kit');
    const done = () => {
      document.body.classList.remove('print-kit');
      window.removeEventListener('afterprint', done);
    };
    window.addEventListener('afterprint', done);
    try {
      window.print();
    } catch {
      done();
    }
  }
</script>

<div class="paper" data-testid="sync-kit-paper">
  <h5>{ts('sync.kit.paperHeading')}</h5>
  <p class="body">{ts('sync.kit.paperBody')}</p>
  <dl class="facts">
    <div>
      <dt>{ts('sync.field.login')}</dt>
      <dd data-testid="sync-kit-login">{login}</dd>
    </div>
    <div>
      <dt>{ts('sync.field.recoveryKey')}</dt>
      <dd class="key" data-testid="sync-kit-key">{#each groups as group, i (`group-${i}`)}{group}{#if i < groups.length - 1}-<wbr />{/if}{/each}</dd>
    </div>
  </dl>
  {#if !isMobileOs()}
    <div class="actions no-print">
      <button
        type="button"
        class="quiet"
        data-testid="sync-kit-save"
        aria-disabled={saving}
        aria-busy={saving}
        onclick={() => void saveKit()}
      >
        {ts('sync.kit.save')}
      </button>
      {#if os !== 'linux'}
        <button type="button" class="quiet" data-testid="sync-kit-print" onclick={printKit}>
          {ts('sync.kit.print')}
        </button>
      {/if}
    </div>
    <p class="note no-print" data-testid="sync-kit-save-warning">{ts('sync.kit.saveWarning')}</p>
  {/if}
  {#if saving}
    <p class="note no-print">{ts('sync.busy.saving')}</p>
  {/if}
  {#if line}
    <p class="error no-print" role="alert" data-testid="sync-kit-save-line">{line}</p>
  {/if}
  <p class="hand no-print">{ts('sync.kit.hand')}</p>
  <p class="visually-hidden no-print" role="status" data-testid="sync-kit-save-announce">
    {saving ? ts('sync.busy.saving') : ''}
  </p>
</div>

<style>
  .paper {
    margin: 0 0 8px;
    padding: 14px 16px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .paper h5 {
    margin: 0 0 6px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 16px;
    color: var(--ink);
  }
  .body {
    margin: 0 0 10px;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .facts {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .facts div {
    margin: 0;
  }
  .facts dt {
    font-size: 11px;
    color: var(--ink-3);
  }
  .facts dd {
    margin: 2px 0 0;
    font-size: 13px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .facts dd.key {
    overflow-wrap: normal;
  }
  .key {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 14px;
    letter-spacing: 0.04em;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 10px;
  }
  .quiet {
    flex: none;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .quiet:hover:not([aria-disabled='true']) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet[aria-disabled='true'] {
    opacity: 0.5;
    cursor: default;
  }
  .note {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .hand {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  @media print {
    :global(body.print-kit > :not(#app)) {
      display: none !important;
    }
    :global(body.print-kit #app [data-chrome='sheet']) {
      backdrop-filter: none !important;
      filter: none !important;
      transform: none !important;
      overflow: visible !important;
    }
    :global(body.print-kit #app *) {
      visibility: hidden;
    }
    :global(body.print-kit #app .paper),
    :global(body.print-kit #app .paper *) {
      visibility: visible;
    }
    :global(body.print-kit #app .paper) {
      position: fixed;
      inset: 0;
      border: 0;
      margin: 0;
    }
    :global(body.print-kit #app .paper .no-print) {
      display: none !important;
    }
  }
</style>
