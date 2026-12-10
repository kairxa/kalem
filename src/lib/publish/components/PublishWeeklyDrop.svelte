<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { ui } from '../../stores/ui.svelte';
  import { formatPublishBytes, tp } from '../i18n';
  import { publishStore } from '../store.svelte';
  import PublishBookDetails from './PublishBookDetails.svelte';

  const site = $derived(publishStore.status?.site ?? null);
  const account = $derived(publishStore.status?.account ?? null);
  const bookMeta = $derived(publishStore.status?.book_meta ?? null);
  const plan = $derived(publishStore.plan);
  const receipt = $derived(publishStore.receipt);

  const nextUp = $derived(plan?.chapters.find((c) => c.state === 'next_up') ?? null);
  const edited = $derived(plan?.chapters.filter((c) => c.state === 'edited') ?? []);
  const otherUnpub = $derived(plan?.chapters.filter((c) => c.state === 'unpublished') ?? []);
  const liveUnchanged = $derived(plan?.chapters.filter((c) => c.state === 'live_unchanged') ?? []);

  let selected = $state<Record<string, boolean>>({});
  let seededKey = $state<string | null>(null);
  let menuOpen = $state(false);
  let menuWrap = $state<HTMLDivElement | null>(null);
  let editingMeta = $state(false);
  let copiedLink = $state(false);

  onMount(() => {
    const onPointerDown = (e: PointerEvent) => {
      if (!menuOpen) return;
      if (menuWrap && e.target instanceof Node && menuWrap.contains(e.target)) return;
      menuOpen = false;
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (menuOpen && e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        menuOpen = false;
      }
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('keydown', onKeyDown, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('keydown', onKeyDown, true);
    };
  });

  $effect(() => {
    const p = plan;
    if (!p) return;
    const planKey = `${site?.site_id ?? ''}:${site?.active_release_id ?? ''}:${p.chapters.map((c) => `${c.node_id}:${c.state}`).join(',')}`;
    const focusId = publishStore.focusChapterId;
    const intent = publishStore.focusIntent;
    untrack(() => {
      if (focusId && intent === 'takedown') {
        const ch = p.chapters.find((c) => c.node_id === focusId);
        publishStore.clearFocusIntent();
        if (ch && (ch.state === 'live_unchanged' || ch.state === 'edited')) {
          confirmRemoveChapter(ch.node_id, ch.title);
        }
      }
      if (seededKey !== planKey || (focusId && intent !== 'takedown')) {
        const next: Record<string, boolean> = {};
        for (const ch of p.chapters) {
          if (ch.state === 'next_up' && ch.preselected) next[ch.node_id] = true;
          if (focusId && intent !== 'takedown' && ch.node_id === focusId && ch.state !== 'live_unchanged') {
            next[ch.node_id] = true;
          }
        }
        selected = next;
        seededKey = planKey;
        if (focusId && intent !== 'takedown') publishStore.clearFocusIntent();
      }
    });
  });

  const pickedIds = $derived(
    (plan?.chapters ?? []).filter((c) => selected[c.node_id]).map((c) => c.node_id),
  );
  const canPublish = $derived(pickedIds.length > 0 || (plan?.metadata_changed ?? false));

  function toggle(id: string) {
    selected = { ...selected, [id]: !selected[id] };
  }

  async function publishSelected() {
    if (!canPublish) return;
    await publishStore.runPublish({
      publish_node_ids: pickedIds,
      remove_node_ids: [],
      confirm_bring_online: false,
    });
  }

  function confirmRemoveChapter(nodeId: string, title: string) {
    ui.confirm = {
      title: tp('publish.drop.confirmRemoveTitle'),
      items: [],
      more: 0,
      note: tp('publish.drop.confirmRemoveBody', { title }),
      ok: tp('publish.drop.confirmRemoveOk'),
      tone: 'danger',
      run: () =>
        publishStore.runPublish({
          publish_node_ids: [],
          remove_node_ids: [nodeId],
          confirm_bring_online: false,
        }),
    };
  }

  function confirmUndo() {
    menuOpen = false;
    ui.confirm = {
      title: tp('publish.drop.confirmUndoTitle'),
      items: [],
      more: 0,
      note: tp('publish.drop.confirmUndoBody'),
      ok: tp('publish.receipt.undo'),
      tone: 'plain',
      run: () => publishStore.rollback(false),
    };
  }

  function confirmOffline() {
    if (!site) return;
    menuOpen = false;
    ui.confirm = {
      title: tp('publish.drop.confirmOfflineTitle'),
      items: [],
      more: 0,
      note: tp('publish.drop.confirmOfflineBody', { url: site.live_url }),
      ok: tp('publish.drop.takeSiteOffline'),
      tone: 'danger',
      run: () => publishStore.unpublishSite(),
    };
  }

  function confirmDelete() {
    if (!site) return;
    menuOpen = false;
    ui.confirm = {
      title: tp('publish.drop.confirmDeleteTitle'),
      items: [],
      more: 0,
      note: tp('publish.drop.confirmDeleteBody', { url: site.live_url }),
      ok: tp('publish.drop.deleteSite'),
      tone: 'danger',
      run: () => publishStore.deleteSite(),
    };
  }

  async function copyLiveLink(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      copiedLink = true;
      setTimeout(() => (copiedLink = false), 1800);
    } catch {
      ui.toast(url);
    }
  }

  function openPublishSettings() {
    menuOpen = false;
    ui.publishOpen = false;
    ui.openSettings?.('publish');
  }
</script>

{#if editingMeta && bookMeta}
  <PublishBookDetails meta={bookMeta} onclose={() => (editingMeta = false)} />
{:else if site}
  <div class="drop" data-testid="publish-weekly-drop">
    <div class="site-head">
      <div class="site-info">
        <span class="state-pill" data-state={site.state} data-testid="publish-site-state">
          <i class="dot" aria-hidden="true"></i>
          {site.state === 'published'
            ? tp('publish.drop.live')
            : site.state === 'unpublished'
              ? tp('publish.drop.offline')
              : site.state === 'taken_down'
                ? tp('publish.drop.takenDown')
                : tp('publish.drop.draft')}
        </span>
        <button type="button" class="site-url" onclick={() => void publishStore.openLiveUrl()}>
          {site.live_url.replace(/^https:\/\//, '').replace(/\/$/, '')}
        </button>
      </div>
      <div class="menu-wrap" bind:this={menuWrap}>
        <button
          type="button"
          class="btn-micro"
          data-testid="publish-site-menu-btn"
          aria-label={tp('publish.drop.moreActions')}
          aria-expanded={menuOpen}
          onclick={() => (menuOpen = !menuOpen)}
        >⋯</button>
        {#if menuOpen}
          <div class="site-menu" role="menu" data-testid="publish-site-menu">
            <button type="button" role="menuitem" data-testid="publish-menu-studio" onclick={() => { menuOpen = false; void publishStore.openStudio(); }}>
              {tp('publish.openStudio')}
            </button>
            <button type="button" role="menuitem" data-testid="publish-menu-details" onclick={() => { menuOpen = false; editingMeta = true; }}>
              {tp('publish.drop.bookDetails')}
            </button>
            <button type="button" role="menuitem" data-testid="publish-menu-undo" disabled={!site.can_undo || publishStore.busy} onclick={confirmUndo}>
              {tp('publish.drop.undoRelease')}
            </button>
            <button type="button" role="menuitem" data-testid="publish-menu-offline" disabled={publishStore.busy || site.state !== 'published'} onclick={confirmOffline}>
              {tp('publish.drop.takeSiteOffline')}
            </button>
            <button type="button" role="menuitem" data-testid="publish-menu-delete" class="danger-item" disabled={publishStore.busy} onclick={confirmDelete}>
              {tp('publish.drop.deleteSite')}
            </button>
            <button type="button" role="menuitem" data-testid="publish-menu-settings" onclick={openPublishSettings}>
              {tp('publish.drop.publishSettings')}
            </button>
            {#if account}
              <div class="storage-line">
                {tp('publish.drop.storageUsed', {
                  used: formatPublishBytes(account.storage_bytes),
                  limit: formatPublishBytes(account.storage_limit_bytes),
                })}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>

    {#if publishStore.rollbackWholeSitePending}
      <div class="confirm-box" data-testid="publish-rollback-whole-confirm">
        <h4>{tp('publish.drop.confirmUndoWholeTitle')}</h4>
        <p>{tp('publish.drop.confirmUndoWholeBody')}</p>
        <div class="row">
          <button
            type="button"
            class="btn-danger"
            data-testid="publish-rollback-whole-ok"
            disabled={publishStore.busy}
            onclick={() => void publishStore.rollback(true)}
          >
            {tp('publish.drop.confirmUndoWholeOk')}
          </button>
          <button type="button" class="btn-secondary" onclick={() => (publishStore.rollbackWholeSitePending = false)}>
            {tp('publish.cancel')}
          </button>
        </div>
      </div>
    {/if}

    {#if receipt}
      <div class="receipt" data-testid="publish-receipt">
        <h4>{tp('publish.receipt.title')}</h4>
        <p>{tp('publish.receipt.body', { published: receipt.publishedCount, removed: receipt.removedCount })}</p>
        <div class="row">
          <button type="button" class="btn-secondary" data-testid="publish-receipt-copy" onclick={() => void copyLiveLink(receipt.liveUrl)}>
            {copiedLink ? tp('publish.copied') : tp('publish.copyLink')}
          </button>
          <button type="button" class="btn-secondary" data-testid="publish-receipt-view" onclick={() => void publishStore.openLiveUrl(receipt.liveUrl)}>
            {tp('publish.viewSite')}
          </button>
          {#if receipt.canUndo}
            <button type="button" class="btn-ghost" data-testid="publish-receipt-undo" onclick={confirmUndo}>
              {tp('publish.receipt.undo')}
            </button>
          {/if}
        </div>
        <p class="studio-invite">{tp('publish.receipt.studioInvite')}</p>
        <div class="row">
          <button type="button" class="btn-ghost" onclick={() => void publishStore.openStudio()}>
            {tp('publish.openStudio')}
          </button>
          <button type="button" class="btn-ghost" onclick={() => (publishStore.receipt = null)}>
            {tp('publish.receipt.done')}
          </button>
        </div>
      </div>
    {/if}

    {#if plan?.warnings.length}
      <div class="warn-box" data-testid="publish-plan-warnings">
        {#each plan.warnings as w, idx (idx)}
          <p>{w}</p>
        {/each}
      </div>
    {/if}

    {#if nextUp}
      <section class="sec" data-testid="publish-next-up">
        <div class="sec-head">{tp('publish.drop.nextUp')}</div>
        <label class="hero-row">
          <input type="checkbox" checked={!!selected[nextUp.node_id]} onchange={() => toggle(nextUp.node_id)} />
          <div class="chap-main">
            <span class="chap-title">{nextUp.title}</span>
            <span class="chap-sub">{tp('publish.drop.words', { count: nextUp.word_count })}</span>
          </div>
        </label>
      </section>
    {/if}

    {#if edited.length > 0}
      <section class="sec" data-testid="publish-edited-list">
        <div class="sec-head">{tp('publish.drop.editedSinceLive')}</div>
        {#each edited as ch (ch.node_id)}
          <div class="edited-row">
            <label class="chap-row">
              <input type="checkbox" checked={!!selected[ch.node_id]} onchange={() => toggle(ch.node_id)} />
              <div class="chap-main">
                <span class="chap-title">{ch.title}</span>
                {#if ch.diff_summary}
                  <span class="chap-sub">{ch.diff_summary}</span>
                {/if}
              </div>
            </label>
            <button
              type="button"
              class="btn-ghost"
              data-testid="publish-takedown-edited"
              disabled={publishStore.busy}
              onclick={() => confirmRemoveChapter(ch.node_id, ch.title)}
            >
              {tp('publish.drop.takeDownBtn')}
            </button>
          </div>
        {/each}
      </section>
    {/if}

    {#if otherUnpub.length > 0}
      <details class="coll">
        <summary>{tp('publish.drop.otherUnpublished', { count: otherUnpub.length })}</summary>
        {#each otherUnpub as ch (ch.node_id)}
          <label class="chap-row">
            <input type="checkbox" checked={!!selected[ch.node_id]} onchange={() => toggle(ch.node_id)} />
            <span class="chap-title">{ch.title}</span>
            <span class="chap-sub">{tp('publish.drop.words', { count: ch.word_count })}</span>
          </label>
        {/each}
      </details>
    {/if}

    {#if liveUnchanged.length > 0}
      <details class="coll" data-testid="publish-live-unchanged">
        <summary>{tp('publish.drop.liveUnchanged', { count: liveUnchanged.length })}</summary>
        {#each liveUnchanged as ch (ch.node_id)}
          <div class="live-row">
            <span class="chap-title">{ch.title}</span>
            <button
              type="button"
              class="btn-ghost"
              data-testid="publish-takedown-chapter"
              disabled={publishStore.busy}
              onclick={() => confirmRemoveChapter(ch.node_id, ch.title)}
            >
              {tp('publish.drop.takeDownBtn')}
            </button>
          </div>
        {/each}
      </details>
    {/if}

    {#if (plan?.studio_node_count ?? site.studio_node_count) > 0}
      <button
        type="button"
        class="studio-footer"
        data-testid="publish-studio-count"
        onclick={() => void publishStore.openStudio()}
      >
        {tp('publish.drop.studioFooter', { count: plan?.studio_node_count ?? site.studio_node_count })}
      </button>
    {/if}

    {#if plan?.metadata_changed}
      <p class="meta-note">{tp('publish.drop.metaChangedNote')}</p>
    {/if}

    <div class="cta-bar">
      {#if !canPublish}
        <p class="hint">{tp('publish.drop.nothingSelected')}</p>
      {/if}
      <button
        type="button"
        class="btn-primary full"
        data-testid="publish-run-btn"
        disabled={publishStore.busy || publishStore.refreshing || !canPublish}
        onclick={() => void publishSelected()}
      >
        {publishStore.busy
          ? tp('publish.drop.publishing')
          : pickedIds.length > 0
            ? tp('publish.drop.publishBtn', { count: pickedIds.length })
            : tp('publish.drop.publishMetaBtn')}
      </button>
    </div>
  </div>
{/if}

<style>
  .drop {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .site-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .site-info {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .state-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    font-size: 11px;
    color: var(--ink-2);
    flex: none;
  }
  .state-pill .dot {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--koke);
  }
  .state-pill[data-state='unpublished'] .dot {
    background: var(--ink-3);
  }
  .state-pill[data-state='taken_down'] .dot {
    background: var(--shu);
  }
  .site-url {
    background: none;
    border: 0;
    padding: 0;
    color: var(--ink-2);
    font-family: ui-monospace, monospace;
    font-size: 11.5px;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .site-url:hover {
    color: var(--ink);
    text-decoration: underline;
  }
  .menu-wrap {
    position: relative;
  }
  .btn-micro {
    width: 24px;
    height: 24px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
    display: grid;
    place-items: center;
  }
  .btn-micro:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .site-menu {
    position: absolute;
    right: 0;
    top: 28px;
    min-width: 210px;
    padding: 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-drawer, var(--bg));
    box-shadow: 0 8px 24px -12px var(--shadow);
    z-index: 20;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .site-menu button {
    text-align: left;
    padding: 6px 9px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .site-menu button:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .site-menu button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .site-menu button.danger-item {
    color: var(--shu);
  }
  .warn-box {
    padding: 8px 10px;
    border-radius: var(--radius-card);
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    background: color-mix(in oklch, var(--akari) 7%, transparent);
    font-size: 12px;
    color: var(--ink-2);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .warn-box p {
    margin: 0;
  }
  .edited-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .edited-row .chap-row {
    flex: 1;
    min-width: 0;
  }
  .storage-line {
    padding: 6px 9px 3px;
    margin-top: 3px;
    border-top: 1px solid var(--line-soft);
    font-size: 11px;
    color: var(--ink-3);
  }
  .sec {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sec-head {
    font-size: 10.5px;
    letter-spacing: 0.05em;
    color: var(--ink-3);
    font-weight: 600;
  }
  .hero-row,
  .chap-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    cursor: pointer;
  }
  .chap-main {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .chap-title {
    font-size: 12.5px;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chap-sub {
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .coll {
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    padding: 6px 10px;
  }
  .coll summary {
    font-size: 12px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .live-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 0;
  }
  .studio-footer {
    text-align: left;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .studio-footer:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .receipt,
  .confirm-box {
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .receipt h4,
  .confirm-box h4 {
    margin: 0;
    font-family: var(--serif);
    font-size: 14.5px;
    font-weight: 500;
  }
  .receipt p,
  .confirm-box p,
  .meta-note,
  .hint {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .studio-invite {
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .cta-bar {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 4px;
  }
  .btn-primary,
  .btn-secondary,
  .btn-danger,
  .btn-ghost {
    padding: 5px 12px;
    min-height: 30px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn-primary {
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
    font-weight: 500;
  }
  .btn-primary.full {
    width: 100%;
  }
  .btn-secondary {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
  .btn-danger {
    border: 1px solid color-mix(in srgb, var(--shu) 60%, transparent);
    background: color-mix(in srgb, var(--shu) 8%, transparent);
    color: var(--shu);
    font-weight: 500;
  }
  .btn-ghost {
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-3);
    padding: 3px 8px;
    min-height: 26px;
    font-size: 12px;
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
