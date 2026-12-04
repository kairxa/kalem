<script lang="ts">
  import { tick } from 'svelte';

  import { t } from '../../i18n';
  import { ui } from '../../stores/ui.svelte';
  import { ts, type SyncMessageKey } from '../i18n';
  import { noticeText, serviceNotices } from '../notices.svelte';
  import { syncStatus } from '../status.svelte';
  import NoticeLink from './NoticeLink.svelte';

  let { inert, hidden }: { inert: boolean; hidden: boolean } = $props();
  const uid = $props.id();
  const notice = $derived(!hidden && syncStatus.snapshot?.account ? serviceNotices.banner : undefined);
  let announced = $state('');
  let error = $state<SyncMessageKey | null>(null);
  const heard = new Set<string>();
  let action = 0;

  $effect(() => {
    if (!syncStatus.snapshot?.account) {
      announced = '';
      error = null;
    }
    if (!notice || inert || heard.has(notice.id)) return;
    heard.add(notice.id);
    announced = `${ts('sync.notices.region')}: ${noticeText(notice).title}`;
  });

  async function remove(id: string, urgent: boolean): Promise<void> {
    const mine = ++action;
    error = null;
    let dismissal: ReturnType<typeof serviceNotices.dismiss> | undefined;
    if (urgent) serviceNotices.hide(id);
    else dismissal = serviceNotices.dismiss(id, () => {
      if (mine === action) error = 'sync.generic.unreachable';
    });
    await tick();
    if (document.activeElement === document.body) {
      (ui.syncPill ?? document.querySelector<HTMLElement>('[data-testid="settings-open"]'))?.focus();
    }
    const answer = await dismissal;
    if (mine === action) error = answer ?? null;
  }
</script>

<p class="visually-hidden" role="status" data-testid="sync-banner-announce">{announced}</p>
{#if notice}
  {@const text = noticeText(notice)}
  <section class="banner" aria-label={ts('sync.notices.region')} data-testid="sync-banner" {inert}>
    <div class="copy">
      <p id="{uid}-title"><strong>{text.title}</strong></p>
      <p>{text.body}</p>
      {#if error}<p>{ts(error)}</p>{/if}
    </div>
    <div class="actions">
      {#key notice.id}
        {#if notice.has_link}
          <NoticeLink id={notice.id} description="{uid}-title" />
        {/if}
        <button type="button" class="notice-action" data-testid="sync-banner-dismiss" aria-describedby="{uid}-title"
          onclick={() => void remove(notice.id, notice.severity === 'urgent')}>
          {notice.severity === 'urgent' ? ts('sync.notices.hide') : t('toast.dismiss')}
        </button>
      {/key}
    </div>
  </section>
{/if}
<p class="visually-hidden" role="status" data-testid="sync-banner-line">{error ? ts(error) : ''}</p>

<style>
  .banner {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px 16px;
    padding: 8px calc(16px + var(--aside-w, 0px)) 8px 16px;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
    color: var(--ink);
  }
  .copy {
    min-width: 0;
    font-size: 13px;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  p { margin: 0; }
  strong { font-weight: 500; }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
</style>
