<script lang="ts">
  import './small-button.css';
  import { assertNever } from '../assertNever';
  import { onDestroy } from 'svelte';

  import { sync } from '../../ipc/sync';
  import { ts, type SyncMessageKey } from '../i18n';
  import { noticeCall, noticeError, serviceNotices } from '../notices.svelte';
  import { syncStatus } from '../status.svelte';

  let { id, description }: { id: string; description: string } = $props();
  let pending = false;
  let busy = $state(false);
  let line = $state<SyncMessageKey | null>(null);
  let alive = true;
  onDestroy(() => (alive = false));

  async function open(): Promise<void> {
    if (pending || !syncStatus.snapshot?.account) return;
    const epoch = serviceNotices.epoch;
    const current = () => alive && epoch === serviceNotices.epoch && !!syncStatus.snapshot?.account;
    pending = true;
    busy = true;
    line = null;
    try {
      const { kind } = await noticeCall(sync.syncNoticeOpen(id), () => {
        if (!current()) return;
        busy = false;
        line = 'sync.generic.unreachable';
      });
      if (!current()) return;
      switch (kind) {
        case 'opened': line = 'sync.openers.opened'; break;
        case 'refused': line = 'sync.openers.refused'; break;
        case 'no_customer':
        case 'hidden': break;
        case 'unknown': line = 'sync.notices.unknown'; break;
        case 'keys_unavailable': line = 'sync.keys.unavailable'; break;
        default: return assertNever(kind);
      }
    } catch (error) {
      if (current()) line = noticeError(error);
    } finally {
      pending = false;
      if (current()) busy = false;
    }
  }
</script>

<button type="button" class="notice-action" data-testid="sync-notice-open" aria-describedby={description}
  aria-disabled={busy} aria-busy={busy} onclick={open}>{ts('sync.notices.readMore')}</button>
<span role="status" class="answer" data-testid="sync-notice-open-line">
  {busy ? ts('sync.busy.opening') : line ? ts(line) : ''}
</span>

<style>
  .answer {
    font-size: 13px;
    color: var(--ink-2);
  }
</style>
