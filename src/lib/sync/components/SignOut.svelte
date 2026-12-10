<script lang="ts">
  import { sync } from '../../ipc/sync';
  import { ui } from '../../stores/ui.svelte';
  import { signoutToast } from '../account';
  import { focusKitGate, focusSyncHeading } from '../focus';
  import { ts, type SyncMessageKey } from '../i18n';
  import { keysHold } from '../keysHold.svelte';
  import { syncStatus } from '../status.svelte';

  let busy = $state(false);
  let line = $state<SyncMessageKey | null>(null);

  const kitPending = $derived(syncStatus.snapshot?.account?.kit_pending ?? false);

  function ask(opener: HTMLButtonElement): void {
    if (busy) return;
    if (kitPending) {
      line = 'sync.signout.kitPending';
      focusKitGate();
      return;
    }
    line = null;
    ui.confirm = {
      title: ts('sync.signout.title'),
      items: [],
      more: 0,
      note: ts('sync.signout.note'),
      ok: ts('sync.signout.button'),
      tone: 'plain',
      run: signOut,
      afterRun: () => {
        if (opener.isConnected) opener.focus();
        else focusSyncHeading();
      },
    };
  }

  async function signOut(): Promise<void> {
    if (busy) return;
    busy = true;
    line = null;
    try {
      const answer = await sync.syncSignout();
      if (answer.kind === 'signed_out') {
        keysHold.clear();
        const toast = signoutToast(answer.revoked, answer.keys_removed);
        ui.toast(toast.second ? `${ts(toast.first)} ${ts(toast.second)}` : ts(toast.first), 'info');
      } else if (answer.kind === 'kit_pending') {
        line = 'sync.signout.kitPending';
      } else {
        line = 'sync.keys.unavailable';
      }
    } catch {
      line = 'sync.generic.unreachable';
    } finally {
      busy = false;
    }
  }
</script>

<section class="group" data-testid="sync-signout">
  <h4>{ts('sync.security.heading')}</h4>
  <button
    type="button"
    class="quiet"
    data-testid="sync-signout-button"
    aria-disabled={busy}
    aria-busy={busy}
    onclick={(e) => ask(e.currentTarget)}
  >
    {ts('sync.signout.button')}
  </button>
  {#if busy}
    <p class="note">{ts('sync.busy.signingOut')}</p>
  {/if}
  {#if line}
    <p class="error" role="alert" data-testid="sync-signout-line">{ts(line)}</p>
  {/if}
  <p class="visually-hidden" role="status" data-testid="sync-signout-announce">{busy ? ts('sync.busy.signingOut') : ''}</p>
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 2px;
  }
  .group h4 {
    margin: 0 0 10px;
    font-size: var(--ui-small);
    font-weight: 400;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .group p.note {
    margin: 6px 0 8px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .group p.error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .quiet {
    flex: none;
    margin: 4px 0 8px;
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
</style>
