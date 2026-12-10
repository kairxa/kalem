<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { t } from '../../i18n';
  import { formatIsoDate } from '../../i18n/dates';
  import { sync } from '../../ipc/sync';
  import type { SyncDevice } from '../../ipc/types/SyncDevice';
  import { ui } from '../../stores/ui.svelte';
  import { PLATFORM_KEYS } from '../account';
  import { focusKitGate, focusSyncHeading } from '../focus';
  import { ts, type SyncMessageKey } from '../i18n';
  import { keysHold } from '../keysHold.svelte';
  import { syncStatus } from '../status.svelte';

  const uid = $props.id();

  let rows = $state<SyncDevice[] | null>(null);
  let failed = $state(false);
  let keysDown = $state(false);
  let editingId = $state<string | null>(null);
  let draft = $state('');
  let saving = $state(false);
  let removingId = $state<string | null>(null);
  let rowLine = $state<{ id: string; key: SyncMessageKey } | null>(null);
  let heading = $state<HTMLElement | null>(null);
  const renameId = (id: string): string => `${uid}-rename-${id}`;

  const kitPending = $derived(syncStatus.snapshot?.account?.kit_pending ?? false);

  const announce = $derived(
    [saving ? ts('sync.busy.saving') : '', removingId !== null ? ts('sync.busy.removing') : '']
      .filter((line) => line !== '')
      .join(' '),
  );

  function detail(row: SyncDevice): string {
    return ts('sync.devices.detail', {
      platform: ts(PLATFORM_KEYS[row.platform]),
      added: formatIsoDate(row.added_day) ?? row.added_day,
      seen: formatIsoDate(row.seen_day) ?? row.seen_day,
    });
  }

  async function load(): Promise<void> {
    failed = false;
    keysDown = false;
    try {
      const answer = await sync.syncDevices();
      if (answer.kind === 'keys_unavailable') {
        rows = null;
        keysDown = true;
        return;
      }
      rows = answer.devices;
    } catch {
      rows = null;
      failed = true;
    }
  }

  onMount(() => void load());

  function startRename(row: SyncDevice, i: number): void {
    editingId = row.id;
    draft = row.label ?? '';
    rowLine = null;
    void tick().then(() => document.getElementById(`${uid}-label-${i}`)?.focus());
  }

  function cancelRename(): void {
    if (saving) return;
    closeEdit(editingId);
  }

  function closeEdit(id: string | null): void {
    editingId = null;
    if (id) void tick().then(() => document.getElementById(renameId(id))?.focus());
  }

  async function saveRename(row: SyncDevice): Promise<void> {
    if (saving) return;
    if (draft === (row.label ?? '')) {
      cancelRename();
      return;
    }
    const sentId = row.id;
    const sent = draft;
    saving = true;
    rowLine = null;
    try {
      const answer = await sync.syncDeviceLabel(sentId, sent);
      if (answer.kind === 'ok') {
        rows = (rows ?? []).map((r) => (r.id === sentId ? { ...r, label: sent } : r));
        if (editingId === sentId) closeEdit(sentId);
      } else if (answer.kind === 'gone') {
        rowLine = { id: sentId, key: 'sync.devices.gone' };
      } else if (answer.kind === 'too_long') {
        rowLine = { id: sentId, key: 'sync.devices.tooLong' };
      } else {
        rowLine = { id: sentId, key: 'sync.keys.unavailable' };
      }
    } catch {
      rowLine = { id: sentId, key: 'sync.generic.unreachable' };
    } finally {
      saving = false;
    }
  }

  function askRemove(row: SyncDevice, opener: HTMLButtonElement): void {
    if (removingId) return;
    rowLine = null;
    if (row.this) {
      if (kitPending) {
        rowLine = { id: row.id, key: 'sync.signout.kitPending' };
        focusKitGate();
        return;
      }
      ui.confirm = {
        title: ts('sync.signout.title'),
        items: [],
        more: 0,
        note: ts('sync.signout.note'),
        ok: ts('sync.signout.button'),
        tone: 'plain',
        run: () => removeRow(row),
        afterRun: () => {
          if (opener.isConnected) opener.focus();
          else focusSyncHeading();
        },
      };
      return;
    }
    ui.confirm = {
      title: ts('sync.devices.removeTitle'),
      items: [],
      more: 0,
      note: ts('sync.devices.removeNote'),
      ok: ts('sync.devices.remove'),
      tone: 'danger',
      run: () => removeRow(row),
      afterRun: () => {
        if (opener.isConnected) opener.focus();
        else heading?.focus();
      },
    };
  }

  async function removeRow(row: SyncDevice): Promise<void> {
    if (removingId) return;
    removingId = row.id;
    try {
      const answer = await sync.syncDeviceRemove(row.id);
      if (answer.kind === 'removed') {
        rows = (rows ?? []).filter((r) => r.id !== row.id);
        if (row.this) keysHold.clear();
      } else if (answer.kind === 'kit_pending') {
        rowLine = { id: row.id, key: 'sync.signout.kitPending' };
      } else {
        rowLine = { id: row.id, key: 'sync.keys.unavailable' };
      }
    } catch {
      rowLine = { id: row.id, key: 'sync.generic.unreachable' };
    } finally {
      removingId = null;
    }
  }
</script>

<section class="group" aria-labelledby="{uid}-head" data-testid="sync-devices">
  <h4 id="{uid}-head" bind:this={heading} tabindex="-1">{ts('sync.devices.heading')}</h4>
  <p class="visually-hidden" role="status" data-testid="sync-devices-announce">{announce}</p>
  {#if failed}
    <p class="error" role="alert">{ts('sync.generic.unreachable')}</p>
    <button type="button" class="retry" data-testid="sync-devices-retry" onclick={() => void load()}>{t('clip.retry')}</button>
  {:else if keysDown}
    <p class="note">{ts('sync.keys.unavailable')}</p>
    <button type="button" class="retry" data-testid="sync-devices-retry" onclick={() => void load()}>{t('clip.retry')}</button>
  {:else if rows === null}
    <p class="note">{ts('sync.generic.loading')}</p>
  {:else if rows.length === 0}
    <p class="note">{ts('sync.devices.empty')}</p>
  {:else}
    <ul>
      {#each rows as row, i (row.id)}
        <li data-testid="sync-device-row" data-id={row.id}>
          <div class="line">
            <p class="name" id="{uid}-row-{i}">{row.label?.trim() ? row.label : ts('sync.devices.unnamed')}</p>
            {#if row.this}
              <p class="state">{ts('sync.devices.thisDevice')}</p>
            {/if}
          </div>
          <p class="detail">{detail(row)}</p>
          {#if editingId === row.id}
            <form
              class="rename"
              onsubmit={(e) => {
                e.preventDefault();
                void saveRename(row);
              }}
            >
              <label class="small" for="{uid}-label-{i}">{ts('sync.devices.rename')}</label>
              <input
                id="{uid}-label-{i}"
                class="text"
                type="text"
                autocomplete="off"
                spellcheck="false"
                data-testid="sync-device-input"
                aria-describedby="{uid}-row-{i}"
                aria-invalid={rowLine?.id === row.id}
                readonly={saving}
                bind:value={draft}
              />
              <div class="actions">
                <button
                  type="submit"
                  class="act"
                  data-testid="sync-device-save"
                  aria-disabled={saving}
                  aria-busy={saving}
                >
                  {ts('sync.devices.save')}
                </button>
                <button
                  type="button"
                  class="link"
                  data-testid="sync-device-cancel"
                  aria-disabled={saving}
                  onclick={cancelRename}
                >
                  {t('confirm.cancel')}
                </button>
              </div>
            </form>
          {:else}
            <div class="actions">
              <button
                type="button"
                class="link"
                id={renameId(row.id)}
                data-testid="sync-device-rename"
                aria-describedby="{uid}-row-{i}"
                onclick={() => startRename(row, i)}
              >
                {ts('sync.devices.rename')}
              </button>
              <button
                type="button"
                class="link danger"
                data-testid="sync-device-remove"
                aria-describedby="{uid}-row-{i}"
                aria-disabled={removingId !== null}
                aria-busy={removingId === row.id}
                onclick={(e) => askRemove(row, e.currentTarget)}
              >
                {ts('sync.devices.remove')}
              </button>
            </div>
          {/if}
          {#if saving && editingId === row.id}
            <p class="note">{ts('sync.busy.saving')}</p>
          {/if}
          {#if removingId === row.id}
            <p class="note">{ts('sync.busy.removing')}</p>
          {/if}
          {#if rowLine?.id === row.id}
            <p class="error" role="alert" data-testid="sync-device-error">{ts(rowLine.key)}</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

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
  .group ul {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }
  .group li {
    padding: 9px 0 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .group li:last-child {
    border-bottom: 0;
  }
  .line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .name {
    margin: 0;
    font-size: 13px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .state {
    flex: none;
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .detail {
    margin: 2px 0 0;
    font-size: 12px;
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 6px;
  }
  .retry {
    flex: none;
    margin: 4px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .retry:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .act {
    padding: 4px 12px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--akari);
  }
  .act:hover:not([aria-disabled='true']) {
    background: var(--bg-raise);
  }
  .act[aria-disabled='true'] {
    color: var(--ink-3);
    border-color: var(--line);
    cursor: default;
  }
  .link {
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .link:hover:not([aria-disabled='true']) {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .link[aria-disabled='true'] {
    color: var(--ink-3);
    text-decoration-color: transparent;
    cursor: default;
  }
  .link.danger:hover:not([aria-disabled='true']) {
    color: var(--shu);
  }
  .small {
    display: block;
    padding: 0;
    margin: 8px 0 5px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .text {
    width: 100%;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-size: 13px;
  }
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring, transparent);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
</style>
