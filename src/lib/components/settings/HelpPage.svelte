<script lang="ts">
  import { tick } from 'svelte';
  import { helpTextFor, searchHelp, TOPIC_NAMES, type HelpEntry } from '../../help';
  import entriesJson from '../../help/entries.json';
  import { mergeSyncEntries, type PublishHelp, type SyncHelp } from '../../help/sync';
  import { highlight, waitForGone, waitForTarget } from '../../help/highlight';
  import { isNotYetPlace, SHOW_PLACE_NAMES, SHOW_PLACES, showTargetFor, type CompactKind, type ShowPlace } from '../../help/show';
  import { getLocale, t } from '../../i18n';
  import type { BinderNode } from '../../ipc/types/BinderNode';
  import { mobile } from '../../mobile/hooks.svelte';
  import { shortcutsFor } from '../../platform';
  import { binder } from '../../stores/binder.svelte';
  import { board } from '../../stores/board.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { history } from '../../stores/history.svelte';
  import { wideHeader } from '../../stores/media.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { update } from '../../update/update.svelte';
  import { revealSection } from '../binder/reveal';
  import Icon from '../ui/Icon.svelte';

  let { onclose, syncHelp, publishHelp = null }: { onclose: () => void; syncHelp: SyncHelp | null; publishHelp?: PublishHelp | null } = $props();

  const uid = $props.id();
  let searchInput = $state<HTMLInputElement | null>(null);
  const baseEntries = entriesJson as HelpEntry[];
  const lang = $derived(getLocale());
  const topics = $derived([
    ...TOPIC_NAMES[lang],
    ...(syncHelp ? [syncHelp.topic[lang]] : []),
    ...(publishHelp ? [publishHelp.topic[lang]] : []),
  ]);
  const entries = $derived.by(() => {
    const withSync = syncHelp ? mergeSyncEntries(baseEntries, syncHelp.entries) : baseEntries;
    if (!publishHelp) return withSync;
    const publishTopic = TOPIC_NAMES[lang].length + (syncHelp ? 1 : 0) + 1;
    return mergeSyncEntries(
      withSync,
      publishHelp.entries.map((e) => ({ ...e, topic: publishTopic })),
    );
  });
  const topBar = $derived(!mobile.isCompact);
  const found = $derived(searchHelp(entries, ui.helpQuery, lang, topics, undefined, topBar));
  const groups = $derived.by(() => {
    const byTopic = new Map<number, HelpEntry[]>();
    for (const e of found) {
      const list = byTopic.get(e.topic) ?? [];
      list.push(e);
      byTopic.set(e.topic, list);
    }
    return [...byTopic].sort(([a], [b]) => a - b);
  });

  async function openGuide() {
    if (await project.openGuide(getLocale())) {
      void update.markNoteSeen();
      onclose();
      setTimeout(() => editorSession.focus());
    }
  }

  function onSearchKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && ui.helpQuery) {
      e.preventDefault();
      e.stopPropagation();
      ui.helpQuery = '';
    }
  }

  function firstDoc(node: BinderNode): string | null {
    if (node.kind === 'doc') return node.id;
    for (const child of node.children) {
      const id = firstDoc(child);
      if (id) return id;
    }
    return null;
  }

  async function ensureScene(): Promise<void> {
    if (!binder.tree) return;
    const at = editorSession.activeId ? binder.find(editorSession.activeId) : null;
    if (at && at.node.kind === 'doc' && !at.inTrash) return;
    const id = firstDoc(binder.tree.manuscript);
    if (id) await binder.select(id);
  }

  const manuscriptEmpty = $derived.by(() => {
    const tree = binder.tree;
    return !!tree && firstDoc(tree.manuscript) === null;
  });

  const compactKind = $derived<CompactKind>(
    !mobile.active ? null : mobile.isPhone ? 'phone' : mobile.isTabletPortrait ? 'tablet' : 'tablet-land',
  );

  const REVEAL_SECTION: Partial<Record<ShowPlace, 'manuscript' | 'trash' | 'codex' | 'research'>> = {
    contents: 'manuscript',
    'contents-new': 'manuscript',
    trash: 'trash',
    codex: 'codex',
    research: 'research',
  };

  const DIRECT_VIEW: Partial<Record<ShowPlace, typeof ui.view>> = {
    names: 'names',
    plot: 'plot',
    plan: 'plan',
  };

  const HISTORY_TAB: Partial<Record<ShowPlace, typeof history.tab>> = {
    history: 'versions',
    conflicts: 'conflicts',
  };

  function closeCompactLayers() {
    if (mobile.isCompact) mobile.closeLayers();
  }

  async function openWriteScene() {
    closeCompactLayers();
    if (ui.view !== 'write') ui.view = 'write';
    await ensureScene();
  }

  function openCorkboard() {
    closeCompactLayers();
    const tree = binder.tree;
    if (tree) board.open({ kind: 'folder', id: tree.manuscript.id });
    board.show('corkboard');
  }

  const PLACE_ACTIONS: Partial<Record<ShowPlace, () => void | Promise<void>>> = {
    'save-state': openWriteScene,
    format: openWriteScene,
    'status-chip': openWriteScene,
    corkboard: openCorkboard,
    snapshot: () => {
      ui.snapshotOpen = true;
    },
    timeline: () => {
      closeCompactLayers();
      ui.openTimeline();
    },
    compile: () => {
      if (!mobile.active) ui.compileOpen = true;
    },
    'publish-sheet': () => {
      if (!mobile.active) ui.publishOpen = true;
    },
    focus: () => (mobile.isCompact ? openWriteScene() : closeCompactLayers()),
    'sync-state': closeCompactLayers,
  };

  async function navigate(place: ShowPlace): Promise<void> {
    if (isNotYetPlace(place, compactKind)) {
      mobile.openNotYet(place);
      return;
    }
    if (mobile.active) mobile.closeNotYet();
    const section = REVEAL_SECTION[place];
    if (section) {
      await revealSection(section);
      return;
    }
    const directView = DIRECT_VIEW[place];
    if (directView) {
      closeCompactLayers();
      if (directView === 'plot') ui.plotSub = 'plot';
      else if (directView === 'plan') ui.plotSub = 'plan';
      else if (directView === 'names') ui.codexSub = 'names';
      ui.view = directView;
      return;
    }
    const historyTab = HISTORY_TAB[place];
    if (historyTab) {
      closeCompactLayers();
      history.tab = historyTab;
      ui.view = 'history';
      return;
    }
    await PLACE_ACTIONS[place]?.();
  }

  function focusSettingsTab(page: string | undefined) {
    if (page) document.querySelector<HTMLElement>(`[data-testid="settings-tab-${page}"]`)?.focus();
  }

  function highlightPlaceTarget(el: HTMLElement, target: ReturnType<typeof showTargetFor>) {
    if (target.focus && target.focusSelector) {
      highlight(el, { focus: false });
      const control = document.querySelector<HTMLElement>(target.focusSelector);
      if (control && !control.matches(':disabled')) control.focus({ preventScroll: true });
      else focusSettingsTab(target.settingsPage);
      return;
    }
    if (target.settingsPage && target.focus && el.matches(':disabled')) {
      highlight(el, { focus: false });
      focusSettingsTab(target.settingsPage);
      return;
    }
    highlight(el, { focus: target.focus });
  }

  async function announcePlace(place: ShowPlace): Promise<void> {
    ui.showMessage = '';
    await tick();
    const name =
      place === 'sync-settings' || place === 'sync-state'
        ? syncHelp?.topic[lang]
        : place === 'publish-sheet' || place === 'settings-publish'
          ? publishHelp?.topic[lang]
          : SHOW_PLACE_NAMES[place][lang];
    if (name) ui.showMessage = t('help.showing', { place: name });
  }

  async function showPlace(place: ShowPlace): Promise<void> {
    const target = showTargetFor(place, compactKind);
    if (target.needsProject && !project.info) return;
    if (target.needsScene && manuscriptEmpty) return;
    if (place === 'sync-state' && !ui.syncPill) return;
    if (ui.focus) ui.setFocus(false);
    if (target.settingsPage) {
      ui.settingsPage = target.settingsPage;
    } else {
      mobile.settingsFromContents = false;
      if (ui.settingsOpen) ui.settingsOpen = false;
      await navigate(place);
      await waitForGone('[data-testid="settings-sheet"]');
      if (place === 'plot' && !isNotYetPlace(place, compactKind)) ui.plotShowSeq++;
    }
    await tick();
    const overflowed = !compactKind && !wideHeader.matches && (place === 'format' || place === 'focus');
    if (overflowed) {
      ui.titlebarMoreOpen = true;
      await tick();
    }
    const selector = overflowed ? `[data-testid="titlebar-more-${place}"]` : target.selector;
    const el = await waitForTarget(selector);
    if (!el) {
      focusSettingsTab(target.settingsPage);
      return;
    }
    highlightPlaceTarget(el, target);
    await announcePlace(place);
  }
  function openReport() {
    ui.settingsOpen = false;
    ui.openReport(null, () => {
      ui.openSettings?.('help');
      let tries = 0;
      const focusReturn = () => {
        if (!ui.settingsOpen || ui.settingsPage !== 'help') return;
        const btn = document.querySelector<HTMLElement>('[data-testid="help-report"]');
        if (btn?.isConnected) return btn.focus();
        if (++tries < 20) requestAnimationFrame(focusReturn);
      };
      requestAnimationFrame(focusReturn);
    });
  }
</script>

<section class="group" aria-labelledby="{uid}-guide" data-testid="help-page">
  <h3 class="label-caps top-head" id="{uid}-guide">{t('help.guideHeading')}</h3>
  <p class="lead">{t('help.guideLead')}</p>
  <div class="lead-actions">
    <button type="button" class="quiet" data-testid="help-guide-open" disabled={project.busy} onclick={openGuide}>
      {t('help.guideOpen')}
    </button>
    <button type="button" class="quiet" data-testid="help-report" aria-haspopup="dialog" onclick={openReport}>
      {t('report.open')}
    </button>
  </div>
  <div class="search">
    <label class="visually-hidden" for="{uid}-search">{t('help.searchLabel')}</label>
    <input
      id="{uid}-search"
      type="search"
      data-testid="help-search"
      placeholder={t('help.searchPlaceholder')}
      bind:this={searchInput}
      bind:value={ui.helpQuery}
      onkeydown={onSearchKey}
    />
    {#if ui.helpQuery.length > 0}
      <button
        type="button"
        class="search-clear"
        aria-label={t('help.searchClear')}
        data-testid="help-search-clear"
        onclick={() => {
          ui.helpQuery = '';
          searchInput?.focus();
        }}
      >
        <Icon name="close" size={12} />
      </button>
    {/if}
  </div>
  <p class="count" class:visually-hidden={!ui.helpQuery.trim()} role="status" data-testid="help-count">
    {found.length === 1 ? t('help.foundOne') : t('help.found', { n: found.length })}
  </p>
  {#if groups.length}
    {#each groups as [topic, items] (topic)}
      <h3 class="label-caps" id="{uid}-topic-{topic}" data-topic={topic}>{topics[topic - 1]}</h3>
      {#each items as entry (entry.slug)}
        {@const text = helpTextFor(entry, lang, undefined, topBar)}
        {@const target = entry.show ? SHOW_PLACES[entry.show] : null}
        <details class="entry" data-testid="help-entry" data-slug={entry.slug}>
          <summary><span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>{text.q}</summary>
          <p class="answer">{shortcutsFor(text.a)}</p>
          <p class="where">{t('help.where')} {shortcutsFor(text.where)}</p>
          {#if target && entry.show}
            {#if target.needsProject && !project.info}
              <p class="show-row">
                <button type="button" class="show" data-testid="help-show" data-place={entry.show} disabled>{t('help.showMe')}</button>
                <span class="show-hint">{t('help.showFirst')}</span>
              </p>
            {:else if target.needsScene && manuscriptEmpty}
              <p class="show-row">
                <button type="button" class="show" data-testid="help-show" data-place={entry.show} disabled>{t('help.showMe')}</button>
                <span class="show-hint">{t('help.showSceneFirst')}</span>
              </p>
            {:else if entry.show === 'sync-state' && !ui.syncPill}
              <p class="show-row">
                <button type="button" class="show" data-testid="help-show" data-place={entry.show} disabled>{t('help.showMe')}</button>
                <span class="show-hint" data-testid="help-show-pill-first">{syncHelp?.pillFirst[lang]}</span>
              </p>
            {:else}
              <p class="show-row">
                <button type="button" class="show" data-testid="help-show" data-place={entry.show} onclick={() => void showPlace(entry.show!)}>{t('help.showMe')}</button>
              </p>
            {/if}
          {/if}
          {#if text.keys}
            <p class="keys"><span class="visually-hidden">{t('help.shortcut')} </span><kbd>{shortcutsFor(text.keys)}</kbd></p>
          {/if}
        </details>
      {/each}
    {/each}
  {:else}
    <p class="empty" role="status" data-testid="help-empty">{t('help.empty')}</p>
  {/if}
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .lead {
    margin: 0 0 10px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .lead-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 10px;
  }
  .quiet {
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .quiet:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet:disabled {
    opacity: 0.5;
  }
  .group h3.top-head {
    margin: 0 0 10px;
    font-weight: 400;
  }
  .count {
    margin: 6px 0 4px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .search {
    position: relative;
    margin: 14px 0 4px;
  }
  .search input {
    width: 100%;
    padding: 5px 30px 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
  }
  .search input::-webkit-search-cancel-button {
    -webkit-appearance: none;
    appearance: none;
  }
  .search-clear {
    position: absolute;
    right: 3px;
    top: 50%;
    transform: translateY(-50%);
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .search-clear:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .search input::placeholder {
    color: var(--ink-3);
  }
  .group h3 {
    margin: 18px 0 4px;
    font-weight: 400;
  }
  .entry {
    margin: 0 -6px;
    padding: 0 6px 8px;
  }
  .entry + .entry {
    border-top: 1px solid var(--line-soft);
  }
  .entry + .entry summary {
    padding-top: 9px;
  }
  .entry summary {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 0;
    font-size: 14px;
    color: var(--ink);
    cursor: pointer;
    list-style: none;
  }
  .entry summary::-webkit-details-marker {
    display: none;
  }
  .entry .chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    flex: none;
    color: var(--ink-3);
    transition: transform 0.2s;
  }
  .entry[open] > summary .chev {
    transform: rotate(90deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .entry .chev {
      transition: none;
    }
  }
  .entry p {
    margin: 0 0 8px 18px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .entry .where {
    color: var(--ink-3);
  }
  .entry .show {
    padding: 0;
    font-size: 13px;
    color: var(--ink-3);
  }
  .entry .show:hover:not(:disabled) {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .entry .show:disabled {
    opacity: 0.5;
  }
  .entry .show-hint {
    margin-left: 8px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .entry .keys {
    margin-bottom: 4px;
  }
  .empty {
    margin: 18px 0 8px;
    font-size: 13px;
    color: var(--ink-3);
  }
</style>
