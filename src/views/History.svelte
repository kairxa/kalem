<script lang="ts">
  import { ariaKeys } from '../lib/platform';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { onDestroy, tick, untrack } from 'svelte';
  import { viewFade } from '../lib/actions/motion';
  import CompareView from '../lib/components/history/CompareView.svelte';
  import ConflictsTab from '../lib/components/history/ConflictsTab.svelte';
  import { dayLabel, restoreWhat, timeOf, versionLabel } from '../lib/components/history/labels';
  import VersionList from '../lib/components/history/VersionList.svelte';
  import WritingTab from '../lib/components/history/WritingTab.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import type { SelectOption } from '../lib/components/ui/select';
  import type { Version } from '../lib/ipc';
  import { t, type MessageKey } from '../lib/i18n';
  import { listMove, localDay } from '../lib/stores/history';
  import { history, type HistoryScope, type HistoryTab } from '../lib/stores/history.svelte';
  import { binder } from '../lib/stores/binder.svelte';
  import { conflicts } from '../lib/stores/conflicts.svelte';
  import { project } from '../lib/stores/project.svelte';
  import { formatCount, formatNumber, stats } from '../lib/stores/stats.svelte';
  import { ui } from '../lib/stores/ui.svelte';
  import { syncHooks } from '../lib/sync/hooks';

  const uid = $props.id();
  const BASE_TABS: { id: HistoryTab; label: MessageKey }[] = [
    { id: 'versions', label: 'history.tabVersions' },
    { id: 'writing', label: 'history.tabWriting' },
    { id: 'conflicts', label: 'history.tabConflicts' },
  ];
  const visibleTabs = $derived<{ id: HistoryTab; label: MessageKey }[]>(
    syncHooks.onlineHistoryAvailable
      ? [...BASE_TABS, { id: 'online', label: 'history.tabOnline' }]
      : BASE_TABS,
  );
  const activeTab = $derived<HistoryTab>(
    visibleTabs.some((tab) => tab.id === history.tab) ? history.tab : 'versions',
  );
  let onlineRetry = $state(0);
  const onlineSection = $derived.by(() => {
    void onlineRetry;
    return activeTab === 'online' ? syncHooks.onlineHistorySection() : null;
  });
  let panelEl = $state<HTMLElement>();
  const SCOPES: { id: HistoryScope; label: MessageKey }[] = [
    { id: 'scene', label: 'history.scopeScene' },
    { id: 'project', label: 'history.scopeProject' },
  ];

  const sceneId = $derived(history.sceneId);
  const scope = $derived(history.scope);
  const scoped = $derived(activeTab === 'versions');
  const title = $derived(scoped && scope === 'scene' && sceneId ? (binder.find(sceneId)?.node.title ?? '') : (project.info?.title ?? ''));
  const selected = $derived(history.selected);
  const comparePair = $derived(history.comparePair);
  const comparingVersions = $derived(comparePair?.newer !== null && comparePair !== null);
  const unit = $derived(stats.unit);
  const compareOptions = $derived<SelectOption[]>([
    { value: '', label: t('history.now') },
    ...history.versions.map((v) => ({
      value: v.id,
      label: optionLabel(v),
      disabled: !history.canCompareWith(v),
    })),
  ]);
  const compareTitle = $derived(
    history.compareDoc
      ? (binder.find(history.compareDoc)?.node.title ?? history.changes?.find((c) => c.id === history.compareDoc)?.title ?? '')
      : '',
  );
  let changesEl = $state<HTMLElement>();
  let alive = true;
  let autoTried = false;

  async function loadHistory(key: string, sess: number): Promise<void> {
    await history.load();
    if (autoTried) return;
    autoTried = true;
    if (
      !alive ||
      project.session !== sess ||
      ui.view !== 'history' ||
      mobile.isPhone ||
      history.key !== key ||
      history.tab !== 'versions' ||
      history.scope !== 'scene' ||
      history.selectedId ||
      !history.versions.length
    ) {
      return;
    }
    const initial = history.versions.find((v) => v.kind === 'snapshot') ?? history.versions[0];
    void history.select(initial.id);
  }

  $effect(() => {
    const key = history.key;
    untrack(() => {
      if (project.info) void loadHistory(key, project.session);
    });
  });

  $effect(() => {
    if (activeTab === 'conflicts') untrack(() => void conflicts.load());
  });

  $effect.pre(() => {
    const avail = syncHooks.onlineHistoryAvailable;
    if (!avail && history.tab === 'online') {
      untrack(() => {
        const active = document.activeElement;
        const focusInside = Boolean(
          active && (panelEl?.contains(active) || active.id === `${uid}-tab-online`),
        );
        history.tab = 'versions';
        ui.toast(t('history.onlineDisconnected'), 'info');
        if (focusInside) {
          void tick().then(() => document.getElementById(`${uid}-tab-versions`)?.focus());
        }
      });
    }
  });

  onDestroy(() => {
    alive = false;
    history.confirming = false;
  });

  function whenOf(iso: string): string {
    return t('history.when', { day: dayLabel(localDay(iso)), time: timeOf(iso) });
  }

  function optionLabel(v: Version): string {
    return `${versionLabel(v)} · ${whenOf(v.at)}`;
  }

  async function onTabKey(e: KeyboardEvent, i: number) {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const list = visibleTabs;
    const next = list[(i + step + list.length) % list.length];
    history.tab = next.id;
    await tick();
    document.getElementById(`${uid}-tab-${next.id}`)?.focus();
  }

  async function onChangesKey(e: KeyboardEvent) {
    const list = history.changes ?? [];
    const i = list.findIndex((c) => c.id === history.docId);
    const next = listMove(e.key, Math.max(0, i), list.length);
    if (next === null) return;
    e.preventDefault();
    await history.chooseDoc(list[next].id);
    await tick();
    changesEl?.querySelector<HTMLElement>(`[data-doc-id="${CSS.escape(list[next].id)}"]`)?.focus();
  }

  function openSnapshot() {
    ui.snapshotOpen = true;
  }

  let restoreBtn = $state<HTMLButtonElement>();
  let confirmBtn = $state<HTMLButtonElement>();

  async function ask() {
    history.confirming = true;
    await tick();
    confirmBtn?.focus();
  }

  async function unask() {
    history.confirming = false;
    await tick();
    restoreBtn?.focus();
  }

  async function restore() {
    await history.restore();
    await tick();
    restoreBtn?.focus();
  }

  function onAskKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    void unask();
  }
</script>

<section class="history" aria-labelledby="{uid}-title" data-testid="history-view" in:viewFade out:viewFade>
  <header class="hhead">
    <div class="kicker room-kicker">
      <span>{t('history.kicker')}</span>
      <span class="dot" aria-hidden="true"></span>
      <span>{t(scoped && scope === 'scene' ? 'history.scopeScene' : 'history.scopeProject')}</span>
    </div>
    <h1 class="room-title" id="{uid}-title">{title}</h1>
    <div class="tools">
      <fieldset class="seg" data-testid="history-scope" hidden={!scoped}>
        <legend class="visually-hidden">{t('history.scope')}</legend>
        {#each SCOPES as s (s.id)}
          <label class="opt" class:on={scope === s.id} class:off={s.id === 'scene' && !sceneId}>
            <input
              type="radio"
              name="{uid}-scope"
              value={s.id}
              checked={scope === s.id}
              disabled={s.id === 'scene' && !sceneId}
              onchange={() => history.setScope(s.id)}
            />
            {t(s.label)}
          </label>
        {/each}
      </fieldset>
      <button class="take" data-testid="snapshot-take" aria-keyshortcuts={ariaKeys('Control+Shift+S')} onclick={openSnapshot}>
        <Icon name="snapshot" size={14} />{t('snapshot.take')}
      </button>
    </div>
    {#if history.trouble}
      <p class="trouble" role="status" data-testid="history-store-trouble">
        {history.trouble.kind === 'sync_paused'
          ? t('history.storeTroubleSyncPaused')
          : history.trouble.kind === 'folder_unopenable'
            ? (history.trouble.folder
              ? t('history.storeTroubleFolder', { folder: history.trouble.folder })
              : t('history.storeTroubleFolderUnknown'))
            : t('history.storeTrouble')}
      </p>
    {/if}
  </header>

  <div class="tabs" role="tablist" aria-label={t('history.kicker')}>
    {#each visibleTabs as tab, i (tab.id)}
      <button
        class="tab"
        role="tab"
        id="{uid}-tab-{tab.id}"
        aria-selected={activeTab === tab.id}
        aria-controls="{uid}-panel"
        tabindex={activeTab === tab.id ? 0 : -1}
        data-testid="history-tab-{tab.id}"
        onclick={() => (history.tab = tab.id)}
        onkeydown={(e) => void onTabKey(e, i)}
      >
        {t(tab.label)}
        {#if tab.id === 'conflicts' && conflicts.count}
          <span class="count">{formatNumber(conflicts.count)}</span>
        {/if}
      </button>
    {/each}
  </div>

  <div class="panel" role="tabpanel" id="{uid}-panel" aria-labelledby="{uid}-tab-{activeTab}" data-tab={activeTab} bind:this={panelEl}>
    {#if activeTab === 'versions'}
      <div class="versions" data-phone-detail={mobile.isPhone && selected ? 'true' : undefined}>
        <div class="list-col">
          {#if history.versions.length}
            <VersionList
              days={history.days}
              selectedId={history.selectedId}
              open={history.openFolds}
              {unit}
              label={t('history.listLabel', { title })}
              onselect={(id) => void history.select(id)}
              ontoggle={(key) => history.toggleFold(key)}
            />
          {:else if history.failed}
            <p class="empty" data-testid="history-empty">{t('history.unavailable')}</p>
          {:else if !history.loading && history.loadedKey}
            <p class="empty" data-testid="history-empty">{t(scope === 'scene' ? 'history.emptyScene' : 'history.emptyProject')}</p>
          {/if}
        </div>
        <div class="compare-col">
          {#if selected}
            {#if mobile.isPhone}
              <button type="button" class="back-list" data-testid="history-back-list" onclick={() => history.clearSelection()}>
                <Icon name="chev" size={12} class="back-chev" /><span>{t('history.backToList')}</span>
              </button>
            {/if}
            <div class="vhead">
              <div class="vtitle">
                <span class="label-caps">{whenOf(selected.at)}</span>
                <h2 class:snap={selected.kind === 'snapshot'}>{versionLabel(selected)}</h2>
              </div>
              <div class="vacts">
                {#if history.versions.length > 1}
                  <div class="cmp-with">
                    <span class="cmp-lbl" id="{uid}-cmp-lbl">{t('history.compareWith')}</span>
                    <Select
                      class="cmp-select"
                      testid="history-compare-with"
                      labelledby="{uid}-cmp-lbl"
                      width="auto"
                      value={history.compareToId ?? ''}
                      options={compareOptions}
                      onchange={(val) => void history.setCompareTo(val || null)}
                    />
                  </div>
                {/if}
                {#if scope === 'scene' && selected.absent}
                  <p class="absent" data-testid="restore-absent">{t('history.notYet')}</p>
                {:else if !history.confirming}
                  <button class="restore-btn" data-testid="restore-version" bind:this={restoreBtn} onclick={() => void ask()}>
                    <Icon name="restore" size={13} />{comparingVersions && scope === 'scene'
                      ? t('history.restoreNamed', { what: restoreWhat(selected) })
                      : t(scope === 'scene' ? 'history.restoreScene' : 'history.restoreProject')}
                  </button>
                {/if}
              </div>
            </div>
            {#if history.confirming && !(scope === 'scene' && selected.absent)}
              <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc cancels the question) -->
              <div class="asking" role="group" aria-labelledby="{uid}-ask" onkeydown={onAskKey}>
                <p class="ask" id="{uid}-ask">
                  {t(scope === 'scene' ? 'history.restoreAskScene' : 'history.restoreAskProject', { what: restoreWhat(selected) })}
                </p>
                <div class="ask-acts">
                  <button class="quiet" onclick={() => void unask()}>{t('history.restoreCancel')}</button>
                  <button class="confirm" data-testid="restore-confirm" bind:this={confirmBtn} disabled={history.busy} onclick={() => void restore()}>
                    <Icon name="restore" size={13} />{t('history.restoreConfirm')}
                  </button>
                </div>
              </div>
            {/if}
            {#if scope === 'project' && history.changes}
              {#if history.changes.length}
                <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow keys move between the buttons inside) -->
                <div class="changes" role="group" aria-label={t(comparingVersions ? 'history.changesBetween' : 'history.changesLabel')} data-testid="version-changes" bind:this={changesEl} onkeydown={(e) => void onChangesKey(e)}>
                  <h3 class="label-caps">{t(comparingVersions ? 'history.changesBetween' : 'history.changesLabel')}</h3>
                  <ul>
                    {#each history.changes as c (c.id)}
                      <li>
                        <button
                          class="chg"
                          class:sel={c.id === history.docId}
                          data-doc-id={c.id}
                          aria-current={c.id === history.docId ? 'true' : undefined}
                          tabindex={c.id === history.docId ? 0 : -1}
                          onclick={() => void history.chooseDoc(c.id)}
                        >
                          <span class="ct">{c.title}</span>
                          <span class="cc">
                            {c.then ? formatCount(c.then[unit], unit) : t('history.notThen')}
                            <Icon name="arrow" size={11} /><span class="visually-hidden">{t(comparingVersions ? 'history.toVersion' : 'history.toNow')}</span>
                            {c.now ? formatCount(c.now[unit], unit) : t(comparingVersions ? 'history.goneInVersion' : 'history.goneNow')}
                          </span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                </div>
              {:else}
                <p class="empty small" data-testid="version-changes">{t(comparingVersions ? 'history.noChangesBetween' : 'history.noChanges')}</p>
              {/if}
            {/if}
            {#if history.diff && history.compareDoc && comparePair}
              {#if scope === 'project'}<p class="label-caps doc">{compareTitle}</p>{/if}
              <CompareView
                diff={history.diff}
                layout={history.layout}
                granularity={history.granularity}
                {unit}
                oldLabel={comparingVersions ? optionLabel(comparePair.older) : t('history.then')}
                newLabel={comparePair.newer ? optionLabel(comparePair.newer) : t('history.now')}
                sumLead={comparingVersions && comparePair.newer
                  ? t('compare.betweenVersions', { older: optionLabel(comparePair.older), newer: optionLabel(comparePair.newer) })
                  : t('compare.sinceThen')}
                sameText={comparingVersions ? t('compare.sameBetween') : undefined}
                fadeKey={history.diffKey}
                onlayout={(l) => history.setLayout(l)}
                ongranularity={(g) => void history.setGranularity(g)}
              >
              </CompareView>
            {/if}
          {:else if history.versions.length}
            <p class="hint">{t('history.chooseHint')}</p>
          {/if}
        </div>
      </div>
    {:else if activeTab === 'writing'}
      <WritingTab />
    {:else if activeTab === 'conflicts'}
      <ConflictsTab />
    {:else if activeTab === 'online' && onlineSection}
      {#await onlineSection}
        <p class="empty">{t('welcome.openingStart')}</p>
      {:then OnlineTab}
        <OnlineTab />
      {:catch}
        <div class="empty">
          <p>{t('history.onlineLoadFailed')}</p>
          <button type="button" class="take" onclick={() => onlineRetry++}>{t('history.onlineRetry')}</button>
        </div>
      {/await}
    {/if}
  </div>
</section>

<style>
  .history {
    position: absolute;
    inset: 0;
    container-type: inline-size;
    container-name: history;
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    padding: var(--room-top) var(--room-x-end) 0 var(--room-x);
  }
  .hhead {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    column-gap: 24px;
    row-gap: 8px;
  }
  .hhead > .kicker {
    flex: 1 0 100%;
    margin-bottom: 6px;
  }
  .trouble {
    flex: 1 0 100%;
    margin: 10px 0 0;
    font-size: 13px;
    color: var(--ink-3);
    max-width: 60ch;
  }
  .absent {
    margin: 0;
    font-size: 13px;
    font-style: italic;
    color: var(--ink-3);
  }
  .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  h1 {
    margin: 0;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .tools {
    display: flex;
    gap: 14px;
    align-items: center;
    flex-wrap: wrap;
  }
  .seg[hidden] {
    display: none;
  }
  .seg {
    display: inline-flex;
    margin: 0;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    min-width: 0;
  }
  .opt {
    position: relative;
    padding: 3px 12px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
    cursor: pointer;
  }
  .opt input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: inherit;
  }
  .opt.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .opt.off {
    cursor: not-allowed;
    color: color-mix(in oklch, var(--ink-3) 70%, transparent);
  }
  .opt:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .take {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 3px 12px 3px 9px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .take:hover,
  .take:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    background: var(--bg-raise);
  }
  .tabs {
    display: flex;
    gap: 22px;
    margin: 26px 0 0 4px;
    border-bottom: 1px solid var(--line-soft);
  }
  .tab {
    position: relative;
    padding: 0 0 10px;
    font-size: 13px;
    color: var(--ink-3);
    display: inline-flex;
    gap: 7px;
    align-items: center;
  }
  .tab:hover {
    color: var(--ink-2);
  }
  .tab[aria-selected='true'] {
    color: var(--ink);
  }
  .tab[aria-selected='true']::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 1px;
    background: var(--akari);
  }
  .tab:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .count {
    font-size: 12px;
    line-height: 18px;
    color: var(--ink-2);
    padding: 0 7px;
    border-radius: 999px;
    background: color-mix(in oklch, var(--kuchiba) 14%, color-mix(in oklch, var(--shu) 10%, transparent));
    font-variant-numeric: tabular-nums;
  }
  .panel {
    min-height: 0;
    position: relative;
  }
  .versions {
    display: grid;
    grid-template-columns: minmax(240px, 300px) minmax(0, 1fr);
    gap: 36px;
    height: 100%;
  }
  .list-col,
  .compare-col {
    min-height: 0;
    overflow-y: auto;
    padding: 22px 0 48px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .list-col {
    padding-left: 10px;
    padding-right: 6px;
  }
  .compare-col {
    padding-left: 12px;
    padding-right: 8px;
  }
  .vhead {
    display: flex;
    justify-content: flex-start;
    align-items: center;
    flex-wrap: wrap;
    gap: 12px 28px;
    margin-bottom: 22px;
  }
  .vtitle h2 {
    margin: 6px 0 0;
    font-weight: 400;
    font-size: 19px;
    line-height: 1.25;
    color: var(--ink);
    text-wrap: balance;
  }
  .vtitle h2.snap {
    font-family: var(--serif);
    font-size: 24px;
  }
  .asking {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 24px;
    margin: -8px 0 22px;
    padding: 12px 14px 12px 16px;
    border: 1px solid var(--line-soft);
    border-radius: 8px;
    background: var(--bg-raise);
  }
  .ask {
    margin: 0;
    max-width: 60ch;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .ask-acts {
    display: flex;
    gap: 6px;
    align-items: center;
    justify-content: flex-end;
    margin-left: auto;
  }
  .vacts {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .cmp-with {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-width: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .cmp-lbl {
    white-space: nowrap;
    flex: none;
  }
  .cmp-with :global(.cmp-select) {
    max-width: min(240px, 100%);
    min-width: 0;
  }
  .restore-btn,
  .confirm {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 13px 4px 10px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .restore-btn:hover,
  .restore-btn:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    background: var(--bg-raise);
  }
  .confirm {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
  }
  .confirm:hover,
  .confirm:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    border-color: var(--akari);
    color: var(--ink);
  }
  .quiet {
    padding: 4px 10px;
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      background-color 0.15s;
  }
  .quiet:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .changes {
    margin-bottom: 26px;
  }
  .changes h3 {
    margin: 0 0 8px;
    font-weight: 400;
  }
  .changes ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .chg {
    position: relative;
    width: 100%;
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 6px 10px;
    border-radius: var(--radius-btn);
    text-align: left;
    color: var(--ink-2);
  }
  .chg:hover,
  .chg.sel {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .chg.sel::before {
    content: '';
    position: absolute;
    left: -9px;
    top: 8px;
    bottom: 8px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .ct {
    font-family: var(--serif);
    font-size: 15px;
  }
  .cc {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .doc {
    margin: 18px 0 -4px;
  }
  .empty,
  .hint {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    color: var(--ink-3);
    max-width: 44ch;
  }
  .list-col > .empty {
    margin: 0 10px;
  }
  .empty.small {
    margin: 0 0 22px;
    font-size: 15px;
  }
  @media (max-width: 900px) {
    .versions {
      grid-template-columns: minmax(200px, 240px) minmax(0, 1fr);
      gap: 20px;
    }
  }
  @container history (max-width: 860px) {
    .hhead {
      column-gap: 20px;
      row-gap: 8px;
    }
    .tabs {
      margin: 20px 0 0;
    }
    .versions {
      grid-template-columns: minmax(200px, 236px) minmax(0, 1fr);
      gap: 20px;
    }
  }
  @container history (max-width: 680px) {
    .versions {
      grid-template-columns: minmax(185px, 208px) minmax(0, 1fr);
      gap: 14px;
    }
    .compare-col {
      padding-left: 10px;
      padding-right: 2px;
    }
  }
</style>
