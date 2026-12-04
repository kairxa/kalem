<script lang="ts">
  import { onMount, tick } from 'svelte';

  import { t } from '../../i18n';
  import { formatIsoDate } from '../../i18n/dates';
  import { ts, type SyncMessageKey } from '../i18n';
  import { noticeText, serviceNotices } from '../notices.svelte';
  import NoticeLink from './NoticeLink.svelte';

  const uid = $props.id();
  let heading: HTMLHeadingElement;
  let dismissError = $state<SyncMessageKey | null>(null);
  let action = 0;
  onMount(() => { void serviceNotices.load(); });

  async function dismiss(id: string): Promise<void> {
    const mine = ++action;
    dismissError = null;
    const reply = serviceNotices.dismiss(id, () => {
      if (mine === action) dismissError = 'sync.generic.unreachable';
    });
    await tick();
    if (document.activeElement === document.body) heading?.focus();
    const answer = await reply;
    if (mine === action) dismissError = answer;
  }
</script>

<section class="group" aria-labelledby="{uid}-heading" data-testid="sync-notices">
  <h4 id="{uid}-heading" tabindex="-1" bind:this={heading}>{ts('sync.notices.heading')}</h4>
  <p role="status" class="line" data-testid="sync-notices-line">
    {#if dismissError}
      {ts(dismissError)}
    {:else if serviceNotices.error}
      {ts(serviceNotices.error)}
    {:else if serviceNotices.loading && serviceNotices.rows === null}
      {ts('sync.generic.loading')}
    {:else if serviceNotices.rows !== null && serviceNotices.visible.length === 0}
      {ts('sync.notices.empty')}
    {/if}
  </p>
  {#if serviceNotices.visible.length}
    <ul>
      {#each serviceNotices.visible as row, i (row.id)}
        {@const text = noticeText(row)}
        {@const title = `${uid}-n${i}-title`}
        <li data-testid="sync-notice-row" data-id={row.id}>
          <h5 class="name" id={title}>{text.title}</h5>
          <p>{text.body}</p>
          <p>{ts('sync.notices.published', { day: formatIsoDate(row.published_on) ?? row.published_on })}</p>
          <p>{ts('sync.notices.effective', { day: formatIsoDate(row.effective_on) ?? row.effective_on })}</p>
          <div class="actions">
            {#if row.has_link}
              <NoticeLink id={row.id} description={title} />
            {/if}
            <button type="button" class="notice-action" aria-describedby={title} data-testid="sync-notice-dismiss"
              onclick={() => void dismiss(row.id)}>{t('toast.dismiss')}</button>
          </div>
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
  p, ul {
    margin: 0 0 8px;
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
  .name {
    margin: 0;
    font-size: 13px;
    font-weight: inherit;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  p {
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .line:empty {
    margin: 0;
  }
  ul {
    list-style: none;
    padding: 0;
  }
  li + li {
    border-top: 1px solid var(--line-soft);
    margin-top: 12px;
    padding-top: 12px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
</style>
