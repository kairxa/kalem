<script lang="ts">
  import { tick } from 'svelte';
  import { isBuiltin, type KindKey } from '../lib/codex/kinds';
  import { importPortraitFile } from '../lib/codex/portrait';
  import { isImageFile } from '../lib/editor/insertImage';
  import { t, type MessageKey } from '../lib/i18n';
  import type { CodexEntry } from '../lib/ipc';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { assets } from '../lib/stores/assets.svelte';
  import { codex, inkOf } from '../lib/stores/codex.svelte';
  import { formatNumber } from '../lib/stores/stats.svelte';
  import { ui, type CodexTab } from '../lib/stores/ui.svelte';
  import RowMenu, { type MenuItem } from '../lib/components/binder/RowMenu.svelte';
  import CodexPortrait from '../lib/components/codex/CodexPortrait.svelte';
  import { openEntry } from '../lib/components/codex/open';
  import Icon from '../lib/components/ui/Icon.svelte';

  const uid = $props.id();
  const CODEX_TABS: { id: CodexTab; label: MessageKey }[] = [
    { id: 'cast', label: 'codex.tab.cast' },
    { id: 'family', label: 'codex.tab.family' },
    { id: 'pinboard', label: 'codex.tab.pinboard' },
  ];
  let tabEls = $state<Record<string, HTMLButtonElement | undefined>>({});

  function onTabKeydown(e: KeyboardEvent, idx: number) {
    let next = -1;
    if (e.key === 'ArrowRight') next = (idx + 1) % CODEX_TABS.length;
    else if (e.key === 'ArrowLeft') next = (idx - 1 + CODEX_TABS.length) % CODEX_TABS.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = CODEX_TABS.length - 1;
    if (next >= 0) {
      e.preventDefault();
      const target = CODEX_TABS[next];
      ui.codexTab = target.id;
      void tick().then(() => tabEls[target.id]?.focus());
    }
  }
  const NEW: Record<string, MessageKey> = {
    character: 'codex.newCharacter',
    place: 'codex.newPlace',
    item: 'codex.newItem',
    lore: 'codex.newLore',
  };

  let query = $state('');
  let kindFilter = $state<KindKey | 'all'>('all');
  let userLayout = $state<'grid' | 'list' | null>(null);
  let newMenu = $state(false);
  let newButton = $state<HTMLButtonElement>();
  let dropTarget = $state<string | null>(null);

  const layout = $derived(userLayout ?? (mobile.isPhone ? 'list' : 'grid'));

  const availableKinds = $derived(
    codex
      .allKeys()
      .map((kind) => ({ kind, count: codex.ofKind(kind).length }))
      .filter((g) => g.count > 0 || (!isBuiltin(g.kind) && codex.def(g.kind)?.listed)),
  );

  const activeFilter = $derived<KindKey | 'all'>(
    kindFilter === 'all' || availableKinds.some((g) => g.kind === kindFilter) ? kindFilter : 'all',
  );

  function matchesQuery(e: CodexEntry, q: string): boolean {
    if (!q) return true;
    if (e.title.toLowerCase().includes(q)) return true;
    if (e.summary && e.summary.toLowerCase().includes(q)) return true;
    if (e.aliases.some((a) => a.text.toLowerCase().includes(q))) return true;
    for (const v of Object.values(e.meta)) {
      if (typeof v === 'string' && v.toLowerCase().includes(q)) return true;
    }
    return false;
  }

  const normalizedQuery = $derived(query.trim().toLowerCase());

  const groups = $derived.by(() => {
    const keys = activeFilter === 'all' ? availableKinds.map((g) => g.kind) : [activeFilter];
    return keys
      .map((kind) => ({
        kind,
        entries: codex.ofKind(kind).filter((e) => matchesQuery(e, normalizedQuery)),
      }))
      .filter((g) => g.entries.length > 0 || (!normalizedQuery && activeFilter !== 'all'));
  });

  const totalMatches = $derived(groups.reduce((sum, g) => sum + g.entries.length, 0));

  function entrySubtitle(e: CodexEntry): string {
    if (e.summary) return e.summary;
    const role = typeof e.meta.role === 'string' && e.meta.role.trim() ? e.meta.role.trim() : '';
    const occ = typeof e.meta.occupation === 'string' && e.meta.occupation.trim() ? e.meta.occupation.trim() : '';
    if (role || occ) return [role, occ].filter(Boolean).join(' · ');
    const alias = e.aliases.find((a) => !a.disabled)?.text;
    return alias ?? '';
  }

  function firstMetaFact(e: CodexEntry): string {
    for (const k of ['role', 'occupation', 'region', 'owner', 'category', 'era']) {
      const v = e.meta[k];
      if (typeof v === 'string' && v.trim()) return v.trim();
    }
    return '';
  }

  async function create(kind: KindKey) {
    const title = isBuiltin(kind) ? t(NEW[kind]) : t('codexKind.newOf', { kind: codex.labelFor(kind) });
    const id = await codex.create(kind, title, [], null);
    if (!id) return;
    void openEntry(id);
  }

  function newItems(): MenuItem[] {
    return [
      ...codex.allKeys().map((kind) => ({
        id: kind,
        label: codex.labelFor(kind),
        testid: 'cast-new-kind',
        data: { kind },
        run: () => void create(kind),
      })),
      {
        id: 'custom',
        label: t('codexKind.custom'),
        testid: 'cast-new-custom',
        separator: true,
        run: () => (ui.codexKindSheet = { mode: 'new', opener: newButton ?? null, then: (key) => void create(key) }),
      },
      {
        id: 'template',
        label: t('codex.newFromTemplate'),
        testid: 'cast-new-template',
        run: () => (ui.templatePicker = { for: 'entry' }),
      },
    ];
  }

  function onDragOver(e: DragEvent, entryId: string) {
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    dropTarget = entryId;
  }

  function onDragLeave(entryId: string) {
    if (dropTarget === entryId) dropTarget = null;
  }

  function distinctAliases(e: CodexEntry): string {
    const words = new Set(e.title.toLowerCase().split(/\s+/));
    return e.aliases
      .filter((a) => !a.disabled && !a.text.toLowerCase().split(/\s+/).some((w) => words.has(w)))
      .slice(0, 2)
      .map((a) => a.text)
      .join(' · ');
  }

  async function onDrop(e: DragEvent, entryId: string) {
    dropTarget = null;
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    e.preventDefault();
    e.stopPropagation();
    const files = [...(e.dataTransfer.files ?? [])];
    const image = files.find(isImageFile);
    if (!image) {
      ui.toast(t('image.unsupported', { reason: t('image.reason.format') }), 'error', { key: 'image-invalid' });
      return;
    }
    await importPortraitFile(entryId, image);
  }
</script>

<section
  class="codex-room glow"
  class:is-board-tab={ui.codexTab !== 'cast'}
  data-testid="codex-view"
  aria-labelledby="{uid}-title"
>
  <div class="board-shell">
    <header class="board-head">
      <div class="board-head-left">
        <h1 id="{uid}-title" class="board-title">{t('codex.title')}</h1>
        <div class="codex-tabs compact" role="tablist" aria-label={t('codex.tabsLabel')}>
          {#each CODEX_TABS as tab, idx (tab.id)}
            <button
              type="button"
              role="tab"
              id="{uid}-tab-{tab.id}"
              class="codex-tab"
              bind:this={tabEls[tab.id]}
              data-testid="codex-tab-{tab.id}"
              aria-selected={ui.codexTab === tab.id}
              aria-controls="{uid}-panel-{tab.id}"
              tabindex={ui.codexTab === tab.id ? 0 : -1}
              onclick={() => (ui.codexTab = tab.id)}
              onkeydown={(e) => onTabKeydown(e, idx)}
            >
              {t(tab.label)}
            </button>
          {/each}
        </div>
      </div>
      <div class="head-actions">
        {#if !mobile.isPhone}
          <button class="quiet-link" data-testid="cast-names-open" onclick={() => (ui.view = 'names')}>
            <Icon name="dice" size={14} />{t('codex.namesOpen')}
          </button>
        {/if}
        <span class="new-wrap">
          <button
            bind:this={newButton}
            class="primary-btn"
            data-testid="cast-new"
            aria-label={t('codex.new')}
            aria-haspopup="menu"
            aria-expanded={newMenu}
            onclick={() => (newMenu = !newMenu)}
          >
            <Icon name="plus" size={13} /><span class="new-label">{t('codex.new')}</span>
          </button>
          {#if newMenu}
            <RowMenu
              label={t('codex.new')}
              testid="cast-new-menu"
              items={newItems()}
              onclose={() => {
                newMenu = false;
                newButton?.focus();
              }}
            />
          {/if}
        </span>
      </div>
    </header>

    <div
      class="board-panel"
      role="tabpanel"
      id="{uid}-panel-{ui.codexTab}"
      aria-labelledby="{uid}-tab-{ui.codexTab}"
    >
      {#if ui.codexTab === 'cast'}
        <div class="scroller">
          <div class="inner" class:is-list-view={layout === 'list'}>
            <div class="cast-head">
              <div class="title-left">
                <h2 class="cast-heading">{t('codex.browseTitle')}</h2>
                {#if codex.entries.length}
                  <span class="count" data-testid="cast-count">{t('codex.entryCount', { n: formatNumber(codex.entries.length) })}</span>
                {/if}
              </div>
            </div>

      <div class="toolbar">
        <div class="pills" role="group" aria-label={t('codex.kind')}>
          <button
            class="pill"
            data-testid="cast-filter-all"
            aria-pressed={activeFilter === 'all'}
            onclick={() => (kindFilter = 'all')}
          >
            {t('codex.allKinds')}
            <span class="pill-n">{formatNumber(codex.entries.length)}</span>
          </button>
          {#each availableKinds as g (g.kind)}
            <button
              class="pill c-{codex.inkFor(g.kind)}"
              data-testid="cast-filter"
              data-kind={g.kind}
              aria-pressed={activeFilter === g.kind}
              onclick={() => (kindFilter = activeFilter === g.kind ? 'all' : g.kind)}
            >
              <i class="dot" aria-hidden="true"></i>
              {codex.groupFor(g.kind)}
              <span class="pill-n">{formatNumber(g.count)}</span>
            </button>
          {/each}
        </div>

        <div class="right-tools">
          <label class="search-box">
            <Icon name="search" size={13} />
            <input
              type="search"
              bind:value={query}
              data-testid="cast-search"
              placeholder={t('codex.searchPlaceholder')}
              aria-label={t('codex.searchPlaceholder')}
            />
          </label>
          <div class="seg" role="group" aria-label={t('codex.title')}>
            <button
              class="seg-btn"
              data-testid="cast-layout-grid"
              aria-pressed={layout === 'grid'}
              title={t('codex.viewGrid')}
              aria-label={t('codex.viewGrid')}
              onclick={() => (userLayout = 'grid')}
            >
              <Icon name="grid" size={14} />
            </button>
            <button
              class="seg-btn"
              data-testid="cast-layout-list"
              aria-pressed={layout === 'list'}
              title={t('codex.viewList')}
              aria-label={t('codex.viewList')}
              onclick={() => (userLayout = 'list')}
            >
              <Icon name="list" size={14} />
            </button>
          </div>
        </div>
      </div>

      {#if codex.entries.length === 0}
        <div class="empty-state" data-testid="cast-empty">
          <p>{t('codex.empty')}</p>
          <div class="empty-actions">
            <button class="primary-btn" onclick={() => void create('character')}>
              <Icon name="plus" size={13} />{t('codex.newCharacter')}
            </button>
            {#if !mobile.isPhone}
              <button class="quiet-link" onclick={() => (ui.view = 'names')}>
                <Icon name="dice" size={14} />{t('codex.namesOpen')}
              </button>
            {/if}
          </div>
        </div>
      {:else if totalMatches === 0}
        <div class="empty-state" data-testid="cast-no-matches">
          <p>{t('codex.noMatches', { query: query.trim() })}</p>
        </div>
      {:else}
        <div class="bands">
          {#each groups as group (group.kind)}
            {@const hasPortrait = group.entries.some((e) => !!(e.portrait && assets.has(e.portrait)))}
            <section class="band c-{codex.inkFor(group.kind)}" class:is-list={layout === 'list'} data-testid="cast-band" data-kind={group.kind}>
              <div class="band-head">
                <div class="band-k"><i aria-hidden="true"></i>{codex.groupFor(group.kind)}</div>
                <span class="band-n">{formatNumber(group.entries.length)}</span>
              </div>

              {#if layout === 'grid'}
                <div class="grid" data-testid="cast-grid">
                  {#each group.entries as entry (entry.id)}
                    {@const sub = entrySubtitle(entry)}
                    {@const fact = firstMetaFact(entry)}
                    <button
                      class="card c-{inkOf(entry)}"
                      class:compact-card={!hasPortrait}
                      class:drop-on={dropTarget === entry.id}
                      data-testid="cast-card"
                      data-entry-id={entry.id}
                      data-codex-drop
                      onclick={() => void openEntry(entry.id)}
                      ondragover={(e) => onDragOver(e, entry.id)}
                      ondragleave={() => onDragLeave(entry.id)}
                      ondrop={(e) => void onDrop(e, entry.id)}
                    >
                      <CodexPortrait {entry} size="card" compact={!hasPortrait} decorative />
                      <div class="rule" aria-hidden="true"></div>
                      <div class="card-body">
                        <h2 class="card-title">{entry.title}</h2>
                        {#if sub}
                          <p class="card-sub">{sub}</p>
                        {/if}
                        {#if fact || entry.family.length}
                          <div class="card-meta">
                            {#if fact}<span class="meta-fact">{fact}</span>{/if}
                            {#if entry.family.length}<span class="meta-fam">{t('codex.relationsCount', { n: formatNumber(entry.family.length) })}</span>{/if}
                          </div>
                        {/if}
                      </div>
                    </button>
                  {/each}
                </div>
              {:else}
                <ul class="list" data-testid="cast-list">
                  {#each group.entries as entry (entry.id)}
                    {@const sub = entrySubtitle(entry)}
                    {@const aka = distinctAliases(entry)}
                    {@const fact = firstMetaFact(entry)}
                    <li>
                      <button
                        class="list-row c-{inkOf(entry)}"
                        class:drop-on={dropTarget === entry.id}
                        data-testid="cast-list-row"
                        data-entry-id={entry.id}
                        data-codex-drop
                        onclick={() => void openEntry(entry.id)}
                        ondragover={(e) => onDragOver(e, entry.id)}
                        ondragleave={() => onDragLeave(entry.id)}
                        ondrop={(e) => void onDrop(e, entry.id)}
                      >
                        <CodexPortrait {entry} size="sm" decorative />
                        <span class="row-body">
                          <span class="row-top">
                            <span class="row-title">{entry.title}</span>
                            {#if aka}
                              <span class="row-aka">{aka}</span>
                            {/if}
                            {#if fact || entry.family.length}
                              <span class="row-leader" aria-hidden="true"></span>
                              <span class="row-right">
                                {#if fact}<span class="row-fact">{fact}</span>{/if}
                                {#if entry.family.length}
                                  <span class="row-count">{t('codex.relationsCount', { n: formatNumber(entry.family.length) })}</span>
                                {/if}
                              </span>
                            {/if}
                          </span>
                          {#if sub}
                            <span class="row-sub">{sub}</span>
                          {/if}
                        </span>
                      </button>
                    </li>
                  {/each}
                </ul>
              {/if}
            </section>
          {/each}
        </div>
      {/if}
    </div>
  </div>
      {:else if ui.codexTab === 'family'}
        {#await import('../lib/components/codex/FamilyTreeView.svelte') then m}
          <m.default />
        {/await}
      {:else if ui.codexTab === 'pinboard'}
        {#await import('../lib/components/codex/PinBoardView.svelte') then m}
          <m.default />
        {/await}
      {/if}
    </div>
  </div>
</section>

<style>
  .codex-room {
    position: absolute;
    inset: 0;
    --glow-at: ellipse 680px 720px at 42% 36%;
    --glow-tint: var(--glow);
    animation: view-in 0.35s var(--ease);
  }
  .scroller {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .inner {
    max-width: 1200px;
    margin: 0 auto;
    padding: 28px clamp(24px, 4.5vw, 52px) 84px;
  }
  .inner.is-list-view .bands {
    max-width: 884px;
  }
  .cast-head {
    margin-bottom: 10px;
  }
  .cast-heading {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 32px;
    line-height: 1.15;
    letter-spacing: -0.012em;
    margin: 0;
    color: var(--ink);
  }
  .codex-tabs {
    display: flex;
    align-items: stretch;
    gap: 20px;
  }
  .codex-tabs.compact {
    margin-top: 0;
    border-bottom: 0;
    gap: 18px;
    align-items: stretch;
    align-self: stretch;
  }
  .codex-tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    padding: 0 2px;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 13.5px;
    font-weight: 500;
    line-height: 1;
    cursor: pointer;
    transition: color 0.15s var(--ease);
  }
  .codex-tab:hover {
    color: var(--ink);
  }
  .codex-tab[aria-selected='true'] {
    color: var(--ink);
  }
  .codex-tab[aria-selected='true']::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    background: var(--akari);
    border-radius: 2px;
  }
  .codex-tab:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
    border-radius: 4px;
  }
  .board-shell {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .board-head {
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    gap: 12px 20px;
    height: 48px;
    padding: 0 24px;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
    flex-shrink: 0;
  }
  .board-head-left {
    display: flex;
    align-items: stretch;
    gap: 24px;
    min-width: 0;
    flex-wrap: nowrap;
  }
  .board-title {
    display: inline-flex;
    align-items: center;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 19px;
    line-height: 1;
    letter-spacing: -0.01em;
    margin: 0;
    color: var(--ink);
  }
  .board-panel {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
  }
  .head-actions {
    display: flex;
    align-items: center;
    align-self: center;
    gap: 10px;
    margin-left: auto;
  }
  .new-wrap {
    position: relative;
  }
  .new-wrap :global(.menu) {
    right: 0;
  }
  .primary-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 13px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 13px;
    background: transparent;
    color: var(--ink-2);
    transition: background-color 0.2s, border-color 0.2s, color 0.2s;
  }
  .primary-btn:hover {
    background: var(--bg-raise);
    border-color: var(--ink-3);
    color: var(--ink);
  }
  .quiet-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .quiet-link:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px 16px;
    margin-top: 10px;
    flex-wrap: wrap;
  }
  .title-left {
    display: flex;
    align-items: baseline;
    gap: 14px;
    flex-wrap: wrap;
  }
  h1 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 38px;
    line-height: 1.12;
    letter-spacing: -0.012em;
    margin: 0;
    color: var(--ink);
    font-variation-settings: 'opsz' 60;
  }
  .count {
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding: 12px 0 18px;
    border-bottom: 1px solid var(--line-soft);
  }
  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 11px;
    border: 1px solid var(--line-soft);
    border-radius: 999px;
    font-size: 12.5px;
    color: var(--ink-3);
    transition: background-color 0.15s, border-color 0.15s, color 0.15s;
  }
  .pill:hover {
    color: var(--ink-2);
    border-color: var(--line);
  }
  .pill[aria-pressed='true'] {
    color: var(--ink);
    background: var(--bg-raise);
    border-color: color-mix(in oklch, var(--c, var(--akari)) 55%, var(--line));
  }
  .pill .dot {
    width: 7px;
    height: 7px;
    border-radius: 2px;
    background: var(--c);
  }
  .pill-n {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .right-tools {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
  }
  .search-box {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 4px 10px;
    border: 1px solid var(--line-soft);
    border-radius: 999px;
    background: var(--bg-rail);
    color: var(--ink-3);
    min-width: 210px;
  }
  .search-box:focus-within {
    border-color: color-mix(in oklch, var(--akari) 55%, var(--line));
    color: var(--ink-2);
  }
  .search-box input {
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    outline: none;
    width: 100%;
    min-width: 0;
  }
  .search-box input::placeholder {
    color: var(--ink-3);
  }
  .seg {
    display: inline-flex;
    padding: 2px;
    border: 1px solid var(--line-soft);
    border-radius: 8px;
    background: var(--bg-rail);
  }
  .seg-btn {
    width: 28px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    color: var(--ink-3);
  }
  .seg-btn:hover {
    color: var(--ink-2);
  }
  .seg-btn[aria-pressed='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  :global(:root[data-theme='light']) .seg-btn[aria-pressed='true'] {
    background: var(--bg);
    box-shadow:
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 0 0 1px var(--line-soft);
  }
  .bands {
    display: flex;
    flex-direction: column;
  }
  .band {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px 0 24px;
    border-bottom: 1px solid var(--line-soft);
    min-width: 0;
  }
  .band:last-child {
    border-bottom: 0;
  }
  .band-head {
    display: flex;
    flex-direction: row;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
  }
  .band-k {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-2);
  }
  .band-k i {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--c);
  }
  .band-n {
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(196px, 1fr));
    gap: 16px 14px;
  }
  .card {
    display: flex;
    flex-direction: column;
    text-align: left;
    padding: 0;
    overflow: hidden;
    border-radius: 4px;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    box-shadow: 0 8px 18px -16px var(--shadow);
    transition: transform 0.22s var(--ease), background-color 0.2s, border-color 0.2s;
  }
  .card:hover {
    transform: translateY(-2px);
    background: var(--bg-hover);
    border-color: var(--line);
  }
  .card.drop-on,
  .list-row.drop-on {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px color-mix(in oklch, var(--akari) 28%, transparent);
  }
  .card:focus-visible,
  .list-row:focus-visible,
  .pill:focus-visible,
  .seg-btn:focus-visible,
  .primary-btn:focus-visible,
  .quiet-link:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .rule {
    height: 2px;
    margin: 0;
    background: var(--c);
    opacity: 0.85;
  }
  .card-body {
    padding: 10px 12px 12px;
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .card-title {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 16px;
    line-height: 1.24;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .card-sub {
    margin: 5px 0 0;
    font-size: 12.5px;
    line-height: 1.42;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .card.compact-card .card-sub {
    font-size: 13.5px;
  }
  .card-meta {
    margin-top: auto;
    padding-top: 9px;
    display: flex;
    justify-content: space-between;
    gap: 6px;
    font-size: 11px;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .meta-fact {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta-fam {
    flex: none;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .list li {
    min-width: 0;
  }
  .list li:not(:last-child) {
    border-bottom: 1px solid color-mix(in oklch, var(--line-soft) 65%, transparent);
  }
  .list li:has(.list-row:hover) {
    border-bottom-color: transparent;
  }
  .list-row {
    width: calc(100% + 22px);
    margin-inline: -11px;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    border-radius: 6px;
    border: 1px solid transparent;
    text-align: left;
    overflow: hidden;
    transition: background-color 0.15s, border-color 0.15s;
  }
  .list-row:hover {
    background: var(--bg-raise);
    border-color: var(--line-soft);
  }
  .row-body {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .row-top {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .row-title {
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex-shrink: 1;
  }
  .row-aka {
    font-size: 12px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    flex-shrink: 2;
  }
  .row-leader {
    flex: 1 1 16px;
    min-width: 16px;
    border-bottom: 1px dotted color-mix(in oklch, var(--line) 85%, transparent);
    transform: translateY(-3px);
  }
  .row-sub {
    font-size: 13px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .row-right {
    display: flex;
    align-items: baseline;
    gap: 10px;
    flex: none;
  }
  .row-fact,
  .row-count {
    font-size: 11px;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--ink-3);
    flex: none;
  }
  .empty-state {
    padding: 48px 0;
    text-align: center;
    color: var(--ink-3);
    font-size: 14px;
  }
  .empty-state p {
    margin: 0 0 16px;
  }
  .empty-actions {
    display: flex;
    justify-content: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  @media (max-width: 900px) {
    .inner {
      padding: var(--room-top) 20px 80px;
    }
    .band {
      gap: 12px;
      padding: 18px 0 22px;
    }
  }
  @media (max-width: 640px) {
    .inner {
      padding: 20px 16px 84px;
    }
    h1 {
      font-size: 28px;
    }
    .pills {
      flex-wrap: nowrap;
      overflow-x: auto;
      scrollbar-width: none;
      max-width: 100%;
      padding-right: 18px;
      mask-image: linear-gradient(90deg, var(--ink) calc(100% - 18px), transparent);
      -webkit-mask-image: linear-gradient(90deg, var(--ink) calc(100% - 18px), transparent);
    }
    .pills::-webkit-scrollbar {
      display: none;
    }
    .pill {
      flex: none;
    }
    .row-leader {
      min-width: 8px;
    }
    .row-right {
      max-width: 50%;
    }
    .row-fact {
      max-width: 100%;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .right-tools {
      width: 100%;
      margin-left: 0;
    }
    .search-box {
      flex: 1;
      min-width: 0;
    }
    .grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 12px;
    }
    .list-row {
      width: calc(100% + 14px);
      margin-inline: -7px;
      min-height: 56px;
      padding: 8px 6px;
    }
    .row-sub {
      color: var(--ink-2);
      white-space: normal;
      display: -webkit-box;
      -webkit-line-clamp: 2;
      line-clamp: 2;
      -webkit-box-orient: vertical;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .codex-room,
    .card,
    .list-row {
      animation: none;
      transition: none;
    }
  }
</style>
