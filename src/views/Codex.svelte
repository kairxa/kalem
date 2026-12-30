<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { focusSelect } from '../lib/actions/focusSelect';
  import { longPress } from '../lib/actions/longPress';
  import { isBuiltin, type KindKey } from '../lib/codex/kinds';
  import {
    buildEntryMenuItems,
    buildNewEntryMenuItems,
    distinctAliases,
    entrySubtitle,
    firstMetaFact,
    kindPatch,
    matchesQuery,
    newEntryTitle,
  } from '../lib/codex/browse';
  import { importPortraitFile } from '../lib/codex/portrait';
  import { isImageFile } from '../lib/editor/insertImage';
  import { t } from '../lib/i18n';
  import { isImeKey } from '../lib/editor/ime';
  import type { CodexEntry } from '../lib/ipc';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { assets } from '../lib/stores/assets.svelte';
  import { consumePendingCodexFocus } from '../lib/app/navigation';
  import { trashCodexWithUndo } from '../lib/app/trashUndo';
  import { codex, inkOf } from '../lib/stores/codex.svelte';
  import { formatNumber } from '../lib/stores/stats.svelte';
  import { keepBeside } from '../lib/stores/keepBeside.svelte';
  import { ui } from '../lib/stores/ui.svelte';
  import RowMenu, { type MenuItem } from '../lib/components/binder/RowMenu.svelte';
  import CodexPortrait from '../lib/components/codex/CodexPortrait.svelte';
  import CodexRoomHead from '../lib/components/codex/CodexRoomHead.svelte';
  import { openEntry } from '../lib/components/codex/open';
  import { hasPendingSwitchFocus } from '../lib/components/ui/RoomSwitch.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';

  onMount(() => {
    if (!consumePendingCodexFocus()) return;
    void tick().then(() => {
      if (!hasPendingSwitchFocus()) newButton?.focus();
    });
  });

  const uid = $props.id();
  const roomTitle = $derived(
    ui.codexTab === 'family'
      ? t('codex.tab.family')
      : ui.codexTab === 'pinboard'
        ? t('codex.tab.pinboard')
        : ui.codexTab === 'series'
          ? t('codex.tab.series')
          : t('codex.browseTitle'),
  );
  const entryCount = $derived(
    ui.codexTab === 'cast' && codex.entries.length ? t('codex.entryCount', { n: formatNumber(codex.entries.length) }) : undefined,
  );

  let query = $state('');
  let kindFilter = $state<KindKey | 'all'>('all');
  let userLayout = $state<'grid' | 'list' | null>(null);
  let newMenu = $state(false);
  let newButton = $state<HTMLButtonElement>();
  let dropTarget = $state<string | null>(null);
  let menuFor = $state<string | null>(null);
  let renamingId = $state<string | null>(null);
  let renameDraft = $state('');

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

  async function create(kind: KindKey) {
    const id = await codex.create(kind, newEntryTitle(kind, (k) => codex.labelFor(k)), [], null);
    if (!id) return;
    void openEntry(id);
  }

  function newItems(): MenuItem[] {
    return buildNewEntryMenuItems({
      keys: codex.allKeys(),
      labelFor: (kind) => codex.labelFor(kind),
      onCreate: (kind) => void create(kind),
      onCustom: () => (ui.codexKindSheet = { mode: 'new', opener: newButton ?? null, then: (key) => void create(key) }),
      onTemplate: () => (ui.templatePicker = { for: 'entry' }),
    });
  }

  let subRetry = $state(0);

  function startRename(e: CodexEntry) {
    renamingId = e.id;
    renameDraft = e.title;
  }

  async function commitRename(id: string) {
    if (renamingId !== id) return;
    const next = renameDraft.trim();
    renamingId = null;
    if (next) await codex.rename(id, next);
  }

  function onRenameKey(e: KeyboardEvent, id: string) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commitRename(id);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      renamingId = null;
    }
    e.stopPropagation();
  }

  function entryMenuItems(e: CodexEntry): MenuItem[] {
    return buildEntryMenuItems(e, {
      keys: codex.allKeys(),
      labelFor: (kind) => codex.labelFor(kind),
      tintFor: (kind) => (isBuiltin(kind) ? codex.iconFor(kind) : codex.inkFor(kind)),
      onOpen: (id) => void openEntry(id),
      onKeepBeside: mobile.isCompact ? undefined : (id) => keepBeside.pinCodex(id, { fromRoom: true }),
      onRename: startRename,
      onChangeKind: (id, kind) => void codex.set(id, kindPatch(kind)),
      onSaveTemplate: (id, title) => void codex.saveTemplate(id, title),
      onTrash: (id) => void trashCodexWithUndo(id),
    });
  }

  function onEntryContextMenu(e: MouseEvent, id: string) {
    if ((e.target as Element).closest('input, [role="menu"]')) return;
    e.preventDefault();
    menuFor = id;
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
  data-testid="codex-view"
  aria-labelledby="{uid}-title"
>
  <div class="board-shell">
    <CodexRoomHead
      active={ui.codexTab}
      title={roomTitle}
      titleId="{uid}-title"
      count={entryCount}
      compact={ui.codexTab !== 'cast'}
    >
      {#snippet actions()}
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
              align="left"
              items={newItems()}
              onclose={() => {
                newMenu = false;
                newButton?.focus();
              }}
            />
          {/if}
        </span>
      {/snippet}
    </CodexRoomHead>

    <div class="board-panel">
      {#if ui.codexTab === 'cast'}
        <div class="scroller">
          <div class="inner" class:is-list-view={layout === 'list'}>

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
                    {#snippet cardInner()}
                      <CodexPortrait {entry} size="card" compact={!hasPortrait} decorative />
                      <div class="rule" aria-hidden="true"></div>
                      <div class="card-body">
                        {#if renamingId === entry.id}
                          <input
                            class="cast-rename"
                            data-testid="cast-rename-input"
                            aria-label={t('codex.renameLabel')}
                            bind:value={renameDraft}
                            use:focusSelect
                            onclick={(e) => e.stopPropagation()}
                            onkeydown={(e) => onRenameKey(e, entry.id)}
                            onblur={() => void commitRename(entry.id)}
                          />
                        {:else}
                          <h2 class="card-title">{entry.title}</h2>
                        {/if}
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
                    {/snippet}
                    <div class="card-wrap" class:is-menu-open={menuFor === entry.id}>
                      {#if renamingId === entry.id}
                        <div
                          class="card c-{inkOf(entry)}"
                          class:compact-card={!hasPortrait}
                          data-testid="cast-card"
                          data-entry-id={entry.id}
                        >
                          {@render cardInner()}
                        </div>
                      {:else}
                        <button
                          type="button"
                          class="card c-{inkOf(entry)}"
                          class:compact-card={!hasPortrait}
                          class:drop-on={dropTarget === entry.id}
                          data-testid="cast-card"
                          data-entry-id={entry.id}
                          data-codex-drop
                          oncontextmenu={(e) => onEntryContextMenu(e, entry.id)}
                          use:longPress={{ enabled: true, onPress: () => (menuFor = entry.id) }}
                          onclick={() => void openEntry(entry.id)}
                          ondragover={(e) => onDragOver(e, entry.id)}
                          ondragleave={() => onDragLeave(entry.id)}
                          ondrop={(e) => void onDrop(e, entry.id)}
                        >
                          {@render cardInner()}
                        </button>
                      {/if}
                      <span class="card-menu-anchor">
                        <button
                          type="button"
                          class="entry-more card-more"
                          class:shown={menuFor === entry.id}
                          data-no-longpress
                          data-testid="cast-row-menu"
                          aria-label={t('codex.actions', { title: entry.title })}
                          aria-haspopup="menu"
                          aria-expanded={menuFor === entry.id}
                          onclick={(e) => {
                            e.stopPropagation();
                            menuFor = menuFor === entry.id ? null : entry.id;
                          }}
                        >
                          <Icon name="more" size={14} />
                        </button>
                        {#if menuFor === entry.id}
                          <RowMenu
                            label={t('codex.actions', { title: entry.title })}
                            testid="cast-entry-menu"
                            items={entryMenuItems(entry)}
                            onclose={() => (menuFor = null)}
                          />
                        {/if}
                      </span>
                    </div>
                  {/each}
                </div>
              {:else}
                <ul class="list" data-testid="cast-list">
                  {#each group.entries as entry (entry.id)}
                    {@const sub = entrySubtitle(entry)}
                    {@const aka = distinctAliases(entry)}
                    {@const fact = firstMetaFact(entry)}
                    {#snippet listRowInner()}
                      <CodexPortrait {entry} size="sm" decorative />
                      <span class="row-body">
                        <span class="row-top">
                          {#if renamingId === entry.id}
                            <input
                              class="cast-rename"
                              data-testid="cast-rename-input"
                              aria-label={t('codex.renameLabel')}
                              bind:value={renameDraft}
                              use:focusSelect
                              onclick={(e) => e.stopPropagation()}
                              onkeydown={(e) => onRenameKey(e, entry.id)}
                              onblur={() => void commitRename(entry.id)}
                            />
                          {:else}
                            <span class="row-title">{entry.title}</span>
                          {/if}
                          {#if aka && renamingId !== entry.id}
                            <span class="row-aka">{aka}</span>
                          {/if}
                          {#if (fact || entry.family.length) && renamingId !== entry.id}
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
                    {/snippet}
                    <li class="list-item" class:is-menu-open={menuFor === entry.id}>
                      {#if renamingId === entry.id}
                        <div
                          class="list-row c-{inkOf(entry)}"
                          data-testid="cast-list-row"
                          data-entry-id={entry.id}
                        >
                          {@render listRowInner()}
                        </div>
                      {:else}
                        <button
                          type="button"
                          class="list-row c-{inkOf(entry)}"
                          class:drop-on={dropTarget === entry.id}
                          data-testid="cast-list-row"
                          data-entry-id={entry.id}
                          data-codex-drop
                          oncontextmenu={(e) => onEntryContextMenu(e, entry.id)}
                          use:longPress={{ enabled: true, onPress: () => (menuFor = entry.id) }}
                          onclick={() => void openEntry(entry.id)}
                          ondragover={(e) => onDragOver(e, entry.id)}
                          ondragleave={() => onDragLeave(entry.id)}
                          ondrop={(e) => void onDrop(e, entry.id)}
                        >
                          {@render listRowInner()}
                        </button>
                      {/if}
                      <button
                        type="button"
                        class="entry-more row-more"
                        class:shown={menuFor === entry.id}
                        data-no-longpress
                        data-testid="cast-row-menu"
                        aria-label={t('codex.actions', { title: entry.title })}
                        aria-haspopup="menu"
                        aria-expanded={menuFor === entry.id}
                        onclick={(e) => {
                          e.stopPropagation();
                          menuFor = menuFor === entry.id ? null : entry.id;
                        }}
                      >
                        <Icon name="more" size={14} />
                      </button>
                      {#if menuFor === entry.id}
                        <RowMenu
                          label={t('codex.actions', { title: entry.title })}
                          testid="cast-entry-menu"
                          items={entryMenuItems(entry)}
                          onclose={() => (menuFor = null)}
                        />
                      {/if}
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
        {#key subRetry}
          {#await import('../lib/components/codex/FamilyTreeView.svelte') then m}
            <m.default />
          {:catch}
            <div class="sub-fail" role="alert" data-testid="room-load-error">
              <p>{t('room.loadFailed')}</p>
              <button type="button" class="btn-action" data-testid="room-load-retry" onclick={() => (subRetry += 1)}>{t('room.retry')}</button>
            </div>
          {/await}
        {/key}
      {:else if ui.codexTab === 'pinboard'}
        {#key subRetry}
          {#await import('../lib/components/codex/PinBoardView.svelte') then m}
            <m.default />
          {:catch}
            <div class="sub-fail" role="alert" data-testid="room-load-error">
              <p>{t('room.loadFailed')}</p>
              <button type="button" class="btn-action" data-testid="room-load-retry" onclick={() => (subRetry += 1)}>{t('room.retry')}</button>
            </div>
          {/await}
        {/key}
      {:else if ui.codexTab === 'series'}
        {#key subRetry}
          {#await import('../lib/components/series/SeriesCodexView.svelte') then m}
            <m.default />
          {:catch}
            <div class="sub-fail" role="alert" data-testid="room-load-error">
              <p>{t('room.loadFailed')}</p>
              <button type="button" class="btn-action" data-testid="room-load-retry" onclick={() => (subRetry += 1)}>{t('room.retry')}</button>
            </div>
          {/await}
        {/key}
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
  .sub-fail {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 48px 24px;
    color: var(--ink-2);
    font-size: 14px;
  }
  .sub-fail p {
    margin: 0;
  }
  .scroller {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .inner {
    padding: 0 var(--room-x-end) 84px var(--room-x);
  }
  .inner.is-list-view .bands {
    max-width: 884px;
  }
  .board-shell {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .board-panel {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    position: relative;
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
    border-radius: var(--radius-btn);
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
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px 18px;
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
    border-radius: var(--radius-pill);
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
  .search-box:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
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
    border-radius: var(--radius-lg);
    background: var(--bg-rail);
  }
  .seg-btn {
    width: 28px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-btn);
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
    justify-content: flex-start;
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
  .card-wrap {
    position: relative;
    display: flex;
    min-width: 0;
  }
  .card-wrap.is-menu-open,
  .list-item.is-menu-open {
    z-index: 6;
  }
  .card {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    text-align: left;
    padding: 0;
    overflow: hidden;
    border-radius: var(--radius-card);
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
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
  }
  .list li:not(:last-child) {
    border-bottom: 1px solid color-mix(in oklch, var(--line-soft) 65%, transparent);
  }
  .list li:has(.list-row:hover) {
    border-bottom-color: transparent;
  }
  .list-row {
    flex: 1;
    width: calc(100% + 22px);
    margin-inline: -11px;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 9px 10px;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    text-align: left;
    overflow: hidden;
    transition: background-color 0.15s, border-color 0.15s;
  }
  .card-menu-anchor {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 2;
  }
  .entry-more {
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.15s, background-color 0.15s, color 0.15s;
  }
  .card-more {
    width: 26px;
    height: 26px;
    background: color-mix(in oklch, var(--bg-raise) 82%, transparent);
    border: 1px solid color-mix(in oklch, var(--line-soft) 70%, transparent);
  }
  .row-more {
    position: absolute;
    right: -4px;
    top: 50%;
    transform: translateY(-50%);
    width: 28px;
    height: 28px;
  }
  .card-wrap:hover .entry-more,
  .card-wrap:focus-within .entry-more,
  .list-item:hover .entry-more,
  .list-item:focus-within .entry-more,
  .entry-more.shown {
    opacity: 1;
  }
  .entry-more:hover,
  .entry-more.shown {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .cast-rename {
    width: 100%;
    min-width: 0;
    padding: 2px 6px;
    border: 1px solid color-mix(in oklch, var(--akari) 60%, var(--line));
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    font-family: var(--serif);
    font-size: 15px;
    outline: none;
  }
  .cast-rename:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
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
    padding: 32px 0;
    text-align: left;
    color: var(--ink-3);
  }
  .empty-state p {
    margin: 0 0 16px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
  }
  .empty-actions {
    display: flex;
    justify-content: flex-start;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .empty-state .primary-btn {
    height: 30px;
    padding: 0 12px;
    border-color: color-mix(in oklch, var(--akari) 58%, transparent);
    color: var(--akari);
    font-weight: 500;
  }
  .empty-state .primary-btn:hover,
  .empty-state .primary-btn:focus-visible {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    border-color: color-mix(in oklch, var(--akari) 72%, transparent);
    color: var(--ink);
  }
  .quiet-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 13px;
    transition: background-color 0.15s var(--ease), border-color 0.15s var(--ease), color 0.15s var(--ease);
  }
  .quiet-link:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  @media (max-width: 900px) {
    .band {
      gap: 12px;
      padding: 18px 0 22px;
    }
  }
  @media (max-width: 640px) {
    .inner,
    .board-head {
      padding-inline: 16px;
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
    .list-row,
    .quiet-link {
      animation: none;
      transition: none;
    }
  }
</style>
