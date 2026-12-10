<script lang="ts">
  import { assertNever } from '../assertNever';
  import { sync } from '../../ipc/sync';
  import type { SyncAccountView } from '../../ipc/types/SyncAccountView';
  import { ui } from '../../stores/ui.svelte';
  import { ts, type SyncMessageKey } from '../i18n';
  import { keysHold } from '../keysHold.svelte';
  import { rejectionKey } from '../flows/shared';
  import PasswordSheet from './sheets/PasswordSheet.svelte';

  let { view }: { view: SyncAccountView | null } = $props();

  type Use = 'change' | 'delete';
  let use = $state<Use | null>(null);
  let opener = $state<HTMLElement | null>(null);
  let busy = $state(false);
  let line = $state<SyncMessageKey | null>(null);
  let signOutOthers = $state(false);

  const onlyInSync = $derived(view === null || view.usage.vaults > 0);

  function open(which: Use, at: HTMLElement): void {
    use = which;
    opener = at;
    line = null;
    signOutOthers = false;
  }

  async function submit(passwords: { password: string } | { current: string; fresh: string; strong: boolean; scored: boolean }): Promise<void> {
    if (use === null || busy) return;
    if (use === 'change') {
      if (!('fresh' in passwords)) return;
      if (passwords.fresh.trim() === '' || !passwords.scored || !passwords.strong) {
        line = 'sync.strength.tooWeak';
        return;
      }
      busy = true;
      line = null;
      try {
        const reply = await sync.syncPasswordChange(passwords.current, passwords.fresh, signOutOthers);
        switch (reply.kind) {
          case 'changed':
            use = null;
            ui.toast(ts('sync.passwordChange.done'), 'info');
            break;
          case 'bad_credentials':
            line = 'sync.flow.badPassword';
            break;
          case 'kdf_refused':
            line = 'sync.flow.kdfRefused';
            break;
          case 'too_weak':
            line = 'sync.flow.tooCloseToLogin';
            break;
          case 'keys_unavailable':
            line = 'sync.keys.unavailable';
            break;
          default: return assertNever(reply);
        }
      } catch (e) {
        line = rejectionKey(e, keysHold.stands);
      } finally {
        busy = false;
      }
      return;
    }
    if (!('password' in passwords)) return;
    busy = true;
    line = null;
    try {
      const reply = await sync.syncAccountDelete(passwords.password);
      switch (reply.kind) {
        case 'deleted':
          use = null;
          ui.toast(ts('sync.delete.done'), 'info');
          break;
        case 'bad_credentials':
          line = 'sync.flow.badPassword';
          break;
        case 'kdf_refused':
          line = 'sync.flow.kdfRefused';
          break;
        case 'keys_unavailable':
          line = 'sync.keys.unavailable';
          break;
        default: return assertNever(reply);
      }
    } catch (e) {
      line = rejectionKey(e, keysHold.stands);
    } finally {
      busy = false;
    }
  }

  const deleteLines = $derived(
    onlyInSync
      ? [ts('sync.delete.body'), ts('sync.delete.onlyInSync'), ts('sync.delete.ask')]
      : [ts('sync.delete.body'), ts('sync.delete.ask')],
  );
</script>

<section class="group" data-testid="sync-security">
  <button
    type="button"
    class="quiet"
    data-testid="sync-password-change-open"
    onclick={(e) => open('change', e.currentTarget)}
  >
    {ts('sync.passwordChange.entry')}
  </button>
  <button type="button" class="quiet danger" data-testid="sync-delete-open" onclick={(e) => open('delete', e.currentTarget)}>
    {ts('sync.delete.entry')}
  </button>
</section>
{#if use === 'change'}
  <PasswordSheet
    testid="sync-password-sheet"
    title={ts('sync.passwordChange.action')}
    lines={[]}
    mode="change"
    newLogin=""
    action={ts('sync.passwordChange.action')}
    tone="plain"
    busy={busy}
    busyText={ts('sync.busy.changingPassword')}
    line={line ? ts(line) : null}
    opener={opener}
    onsubmit={(passwords) => void submit(passwords)}
    onclose={() => (use = null)}
  >
    {#snippet extra()}
      <label class="check">
        <input type="checkbox" data-testid="sync-password-others" bind:checked={signOutOthers} disabled={busy} />
        {ts('sync.passwordChange.signOutOthers')}
      </label>
      <p class="note">{ts('sync.passwordChange.signOutNote')}</p>
    {/snippet}
  </PasswordSheet>
{:else if use === 'delete'}
  <PasswordSheet
    testid="sync-delete-sheet"
    title={ts('sync.delete.title')}
    lines={deleteLines}
    mode="single"
    fieldLabel={ts('sync.field.password')}
    action={ts('sync.delete.action')}
    tone="danger"
    busy={busy}
    busyText={ts('sync.busy.deleting')}
    line={line ? ts(line) : null}
    opener={opener}
    onsubmit={(passwords) => void submit(passwords)}
    onclose={() => (use = null)}
  />
{/if}

<style>
  .group {
    padding: 0 0 6px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 10px;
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
  .quiet:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet.danger {
    color: color-mix(in oklch, var(--shu) 82%, var(--ink-2));
    border-color: color-mix(in oklch, var(--shu) 35%, var(--line));
  }
  .quiet.danger:hover {
    color: var(--shu);
    border-color: color-mix(in oklch, var(--shu) 60%, transparent);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-top: 12px;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  .check input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
  }
  .note {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
</style>
