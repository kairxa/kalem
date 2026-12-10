<script lang="ts">
  import { assertNever } from '../assertNever';
  import { formatIsoDate } from '../../i18n/dates';
  import { sync } from '../../ipc/sync';
  import { kitState } from '../account';
  import { ts, type SyncMessageKey } from '../i18n';
  import { keysHold } from '../keysHold.svelte';
  import { kitGateFocus } from '../kitGateFocus';
  import { syncStatus } from '../status.svelte';
  import { rejectionKey } from '../flows/shared';
  import KitGate from './KitGate.svelte';
  import PasswordSheet from './sheets/PasswordSheet.svelte';

  const account = $derived(syncStatus.snapshot?.account ?? null);
  const kit = $derived(account === null ? 'none' : kitState(account.kit_pending, account.kit_saved_day));
  const savedDay = $derived(account?.kit_saved_day ?? null);

  let wasPending = false;
  $effect(() => {
    const pending = kit === 'pending';
    if (wasPending && !pending) {
      const active = document.activeElement;
      if (active === null || active === document.body || !active.isConnected) {
        document.getElementById('sync-kit-head')?.focus();
      }
    }
    wasPending = pending;
  });

  let rotateOpen = $state(false);
  let rotateOpener = $state<HTMLElement | null>(null);
  let rotateBusy = $state(false);
  let rotateLine = $state<SyncMessageKey | null>(null);

  function openRotate(opener: HTMLElement): void {
    rotateOpener = opener;
    rotateLine = null;
    rotateOpen = true;
  }

  async function rotate(passwords: { password: string } | { current: string; fresh: string; strong: boolean; scored: boolean }): Promise<void> {
    if (!('password' in passwords)) return;
    if (rotateBusy) return;
    rotateBusy = true;
    rotateLine = null;
    try {
      const reply = await sync.syncRecoveryRotate(passwords.password);
      switch (reply.kind) {
        case 'rotated':
          rotateOpen = false;
          kitGateFocus.want();
          break;
        case 'bad_credentials':
          rotateLine = 'sync.flow.badPassword';
          break;
        case 'kdf_refused':
          rotateLine = 'sync.flow.kdfRefused';
          break;
        case 'unknown':
          rotateLine = 'sync.rotate.unknown';
          break;
        case 'kit_pending':
          rotateLine = 'sync.rotate.pending';
          break;
        case 'keys_unavailable':
          rotateLine = 'sync.keys.unavailable';
          break;
        default: return assertNever(reply);
      }
    } catch (e) {
      rotateLine = rejectionKey(e, keysHold.stands);
    } finally {
      rotateBusy = false;
    }
  }
</script>

<section class="group" aria-labelledby="sync-kit-head" data-testid="sync-kit">
  <h4 id="sync-kit-head" tabindex="-1" data-testid="sync-kit-heading">{ts('sync.kit.heading')}</h4>
  {#if kit === 'pending'}
    <div id="sync-kit-gate" tabindex="-1" data-testid="sync-kit-gate">
      <KitGate onMakeNew={(opener) => openRotate(opener)} />
    </div>
  {:else if kit === 'saved'}
    <p>{ts('sync.kit.savedOn', { day: formatIsoDate(savedDay ?? '') ?? savedDay ?? '' })}</p>
    <button
      type="button"
      class="quiet"
      data-testid="sync-kit-make"
      onclick={(e) => openRotate(e.currentTarget)}
    >
      {ts('sync.kit.makeNew')}
    </button>
  {:else}
    <p>{ts('sync.kit.none')}</p>
    <button
      type="button"
      class="quiet"
      data-testid="sync-kit-make"
      onclick={(e) => openRotate(e.currentTarget)}
    >
      {ts('sync.kit.makeNew')}
    </button>
  {/if}
</section>
{#if rotateOpen}
  <PasswordSheet
    testid="sync-rotate-sheet"
    title={ts('sync.kit.makeNew')}
    lines={[ts('sync.rotate.body')]}
    mode="single"
    fieldLabel={ts('sync.field.password')}
    action={ts('sync.kit.makeNew')}
    tone="plain"
    busy={rotateBusy}
    busyText={ts('sync.busy.makingKit')}
    line={rotateLine ? ts(rotateLine) : null}
    opener={rotateOpener}
    onsubmit={(passwords) => void rotate(passwords)}
    onclose={() => (rotateOpen = false)}
  />
{/if}

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h4 {
    margin: 0 0 12px;
    font-size: var(--ui-small);
    font-weight: 400;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .group h4:focus {
    outline: none;
  }
  .group p {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  #sync-kit-gate:focus {
    outline: none;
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
</style>
