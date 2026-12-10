<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../../i18n';
  import { formatDate, formatIsoDate } from '../../i18n/dates';
  import { onSyncAccountTransition, sync } from '../../ipc/sync';
  import type { SyncAccountView } from '../../ipc/types/SyncAccountView';
  import type { SyncMostSynced } from '../../ipc/types/SyncMostSynced';
  import type { SyncUnavailable } from '../../ipc/types/SyncUnavailable';
  import { later } from '../../timers';
  import { LOGIN_KEYS, STATE_KEYS, UNAVAILABLE_KEYS, noticeLine, showDeleteOn, showTrialUntil, trialReminder, nextTrialReminder } from '../account';
  import { capabilities } from '../capabilities.svelte';
  import { syncStatus } from '../status.svelte';
  import { formatSyncSize, ts } from '../i18n';
  import { watchMostSyncedRefresh } from '../mostSynced';
  import MostSyncedList from './MostSyncedList.svelte';

  let {
    view,
    unavailable,
    failed,
    onRetry,
  }: { view: SyncAccountView | null; unavailable: SyncUnavailable | null; failed: boolean; onRetry: () => void } =
    $props();

  const notice = $derived(noticeLine(view?.notice ?? null));
  let now = $state(Date.now());
  const trial = $derived(view ? trialReminder(view, now) : null);
  $effect(() => {
    view;
    now = Date.now();
  });
  $effect(() => {
    const next = view ? nextTrialReminder(view, now) : null;
    if (next !== null) return later('sync.trialReminder', Math.min(next - now, 86_400_000), () => { now = Date.now(); });
  });
  const noticeVars = $derived(
    (notice?.key === 'sync.account.noticeBreach' || notice?.key === 'sync.account.noticeHeavyUse') && notice.vars.act_by
      ? { act_by: formatIsoDate(notice.vars.act_by) ?? notice.vars.act_by }
      : (notice?.vars ?? {}),
  );
  const showHeavyUse = $derived(notice?.key === 'sync.account.noticeHeavyUse');
  let mostSynced = $state.raw<SyncMostSynced | null>(null);
  let tallyRequest = 0;
  let transitions = $state(0);
  $effect(() => onSyncAccountTransition(() => { transitions++; }));
  const worker = $derived(syncStatus.snapshot?.worker_session ?? 0);
  const session = (): string => `${syncStatus.accountEpoch}:${transitions}:${worker}`;

  async function loadMostSynced(): Promise<void> {
    const mine = ++tallyRequest;
    const asked = untrack(session);
    let result: SyncMostSynced | null = null;
    try {
      result = await sync.syncMostSynced();
    } catch {
    }
    if (mine === tallyRequest && asked === untrack(session)) mostSynced = result;
  }

  $effect(() => {
    void session();
    if (showHeavyUse) {
      const stopWatch = untrack(() => {
        mostSynced = null;
        void loadMostSynced();
        return watchMostSyncedRefresh(() => {
          void loadMostSynced();
        });
      });
      return () => {
        stopWatch();
        tallyRequest++;
      };
    }
    tallyRequest++;
    mostSynced = null;
    return () => { tallyRequest++; };
  });
</script>

<section class="group" aria-labelledby="sync-account-head" data-testid="sync-account">
  <h4 id="sync-account-head">{ts('sync.account.heading')}</h4>
  {#if capabilities.previewCopy}
    <p class="note" data-testid="sync-preview-account">{capabilities.previewCopy.account}</p>
  {/if}
  {#if failed}
    <p class="error" role="alert">{ts('sync.generic.unreachable')}</p>
    <button type="button" class="retry" data-testid="sync-account-retry" onclick={onRetry}>{t('clip.retry')}</button>
  {:else if view === null}
    {#if unavailable === null}
      <p class="note">{ts('sync.generic.loading')}</p>
    {:else}
      <p class="note">{ts(UNAVAILABLE_KEYS[unavailable])}</p>
      <button type="button" class="retry" data-testid="sync-account-retry" onclick={onRetry}>{t('clip.retry')}</button>
    {/if}
  {:else}
    <p>{ts(LOGIN_KEYS[view.login_kind])}</p>
    <p class="state">{ts(STATE_KEYS[view.state])}</p>
    {#if showTrialUntil(view.state)}
      {@const day = formatDate(new Date(view.trial_until))}
      <p>{ts('sync.account.trialUntil', { day })}</p>
      {#if trial === 'ending' || trial === 'today'}
        <p class="note">{ts(trial === 'today' ? 'sync.account.trialEndingToday' : 'sync.account.trialEnding', { day })}</p>
      {/if}
    {/if}
    {#if view.paid_until !== null}
      <p>{ts('sync.account.paidUntil', { day: formatDate(new Date(view.paid_until)) })}</p>
    {/if}
    {#if view.code_until !== null}
      <p>{ts('sync.account.codeUntil', { day: formatDate(new Date(view.code_until)) })}</p>
    {/if}
    {#if trial === 'ended'}
      <p>{ts('sync.account.trialEndedHistory', { day: formatDate(new Date(view.trial_until)), deleteDay: formatDate(new Date(view.delete_on)) })}</p>
    {/if}
    {#if showDeleteOn(view.state)}
      <p>{ts('sync.account.deleteOn', { day: formatDate(new Date(view.delete_on)) })}</p>
    {/if}
    <p>{ts('sync.account.usage', { used: formatSyncSize(view.usage.bytes), limit: formatSyncSize(view.limits.storage) })}</p>
    {#if notice}
      <p class="note">{ts(notice.key, noticeVars)}</p>
      {#if showHeavyUse && mostSynced !== null}
        <MostSyncedList data={mostSynced} testid="sync-account-most-synced" showEmpty={false} />
      {/if}
    {/if}
    {#if unavailable !== null}
      <p class="note">{ts(UNAVAILABLE_KEYS[unavailable])}</p>
      <button type="button" class="retry" data-testid="sync-account-retry" onclick={onRetry}>{t('clip.retry')}</button>
    {/if}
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
  .group p {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .group p.state {
    font-size: 12px;
    color: var(--ink-3);
  }
  .group p.note {
    font-size: 12px;
    color: var(--ink-2);
  }
  .group p.error {
    font-size: 12px;
    color: var(--shu);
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
</style>
