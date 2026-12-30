<script lang="ts">
  import { tick } from 'svelte';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { isMobileOs, usesMacShortcuts } from '../../platform';
  import { publishHooks } from '../../publish/hooks';
  import { entryKey } from '../../codex/kinds';
  import { binder } from '../../stores/binder.svelte';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { isComicProject } from '../../stores/binderComic';
  import { project } from '../../stores/project.svelte';
  import { board } from '../../stores/board.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { craftLenses } from '../../stores/craftLenses.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { keepBeside } from '../../stores/keepBeside.svelte';
  import { research } from '../../stores/research.svelte';
  import { series } from '../../stores/series.svelte';
  import { ui, type SwitcherMode } from '../../stores/ui.svelte';
  import { mobile } from '../../mobile/hooks.svelte';
  import { openEntry } from '../codex/open';
  import { leaveSearchForNav } from '../../app/navigation';
  import {
    buildSwitcherCatalog,
    buildWriteExtraCommands,
    filterSwitcherItems,
    type SwitcherCommandId,
    type SwitcherItem,
  } from '../../app/quickSwitcher';

  let {
    open,
    mode,
    onclose,
    onruncommand,
    onexitfocus,
    giveKeysToView,
  }: {
    open: boolean;
    mode: SwitcherMode;
    onclose: (restoreFocus: boolean) => void;
    onruncommand: (id: SwitcherCommandId) => void | Promise<void>;
    onexitfocus: () => Promise<void>;
    giveKeysToView: () => void;
  } = $props();

  const uid = $props.id();
  const listId = `${uid}-list`;
  let inputEl = $state<HTMLInputElement | null>(null);
  let query = $state('');
  let activeIdx = $state(0);

  const modLabel = $derived(usesMacShortcuts() ? '⌘' : 'Ctrl+');

  function activeIsLiveProseScene(): boolean {
    if (ui.view !== 'write' || chapterFlow.open || !editorSession.activeId) return false;
    const h = binder.find(editorSession.activeId);
    return Boolean(h && !h.inTrash && h.node.kind === 'doc' && (!h.node.doc_type || h.node.doc_type === 'prose'));
  }

  function writeExtraParams() {
    return {
      inWriteDoc: ui.view === 'write' && !!editorSession.activeId && !ui.comicFullMode && !chapterFlow.open,
      inProseDoc: ui.view === 'write' && craftLenses.activeDocIsProse && !chapterFlow.open,
      inLiveProseScene: activeIsLiveProseScene(),
    };
  }

  const commands = $derived.by(() => {
    const list: { id: SwitcherCommandId; title: string; subtitle: string; shortcut?: string; aliases?: string[] }[] = [
      { id: 'view:write', title: t('view.write'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}1` },
      { id: 'view:corkboard', title: t('view.corkboard'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}2` },
      { id: 'view:outliner', title: t('view.outliner'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}3` },
      { id: 'view:plot', title: t('view.plot'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}5` },
      { id: 'view:plan', title: t('plan.title'), subtitle: t('switcher.kind.command') },
      { id: 'view:timeline', title: t('timeline.title'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}Shift+T` },
      { id: 'view:codex', title: t('codex.title'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}6` },
      { id: 'view:family', title: t('codex.tab.family'), subtitle: t('switcher.kind.command') },
      { id: 'view:pinboard', title: t('codex.tab.pinboard'), subtitle: t('switcher.kind.command') },
      ...(series.currentSeries
        ? [{ id: 'view:series' as SwitcherCommandId, title: t('codex.tab.series'), subtitle: t('switcher.kind.command') }]
        : []),
      { id: 'view:names', title: t('names.title'), subtitle: t('switcher.kind.command') },
      { id: 'view:history', title: t('view.history'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}4` },
      { id: 'view:research', title: t('research.title'), subtitle: t('switcher.kind.command') },
      ...(isComicProject(project.info)
        ? [
            { id: 'action:new-comic-chapter' as SwitcherCommandId, title: t('binder.newComicChapter'), subtitle: t('switcher.kind.command') },
            { id: 'action:new-scene' as SwitcherCommandId, title: t('binder.newProseScene'), subtitle: t('switcher.kind.command') },
          ]
        : [
            { id: 'action:new-scene' as SwitcherCommandId, title: t('binder.newScene'), subtitle: t('switcher.kind.command') },
            { id: 'action:new-comic-chapter' as SwitcherCommandId, title: t('binder.newComicChapter'), subtitle: t('switcher.kind.command') },
          ]),
      { id: 'action:new-chapter', title: t('binder.newFolder'), subtitle: t('switcher.kind.command') },
      { id: 'action:snapshot', title: t('snapshot.take'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}Shift+S` },
      { id: 'action:settings', title: t('settings.title'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel},` },
      { id: 'action:focus', title: t('focus.label'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}.` },
      { id: 'action:veil', title: t('drafting.veilCommand'), subtitle: t('switcher.kind.command') },
      { id: 'action:typewriter', title: t('drafting.typewriterCommand'), subtitle: t('switcher.kind.command') },
      { id: 'action:sprint', title: t('sprint.command'), subtitle: t('switcher.kind.command') },
      { id: 'action:contents', title: t('binder.contents'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}\\` },
      ...buildWriteExtraCommands({
        ...writeExtraParams(),
        hasActiveDoc: !!editorSession.activeId,
        isCompact: mobile.isCompact,
        isMobileOs: isMobileOs(),
        keepBesideActive: keepBeside.active,
        keepBesideCanSwap: keepBeside.canSwap,
        lensActive: !!craftLenses.active,
        modLabel,
        subtitle: t('switcher.kind.command'),
        labels: {
          find: t('sceneFind.label'),
          lensDialogue: t('lenses.cmdDialogue'),
          lensRepeats: t('lenses.cmdRepeats'),
          lensWords: t('lenses.cmdWords'),
          lensOff: t('lenses.cmdOff'),
          keepCurrent: t('keepBeside.cmdCurrent'),
          keepSwap: t('keepBeside.cmdSwap'),
          keepClose: t('keepBeside.cmdClose'),
          cuttings: t('cuttings.title'),
          splitScene: t('sceneOps.splitCommand'),
          chapterFlow: t('chapterFlow.action'),
          readAloud: t('readAloud.action'),
        },
      }),
      { id: 'action:search', title: t('search.title'), subtitle: t('switcher.kind.command'), shortcut: `${modLabel}Shift+F` },
      { id: 'action:series', title: t('series.menu'), subtitle: t('switcher.kind.command') },
      { id: 'action:help', title: t('help.open'), subtitle: t('switcher.kind.command'), shortcut: 'F1' },
    ];
    const activeNode = editorSession.activeId ? binder.find(editorSession.activeId) : null;
    if (ui.view === 'write' && activeNode && !activeNode.inTrash && activeNode.node.kind === 'doc' && activeNode.node.doc_type !== 'comic') {
      list.push({ id: 'action:quote-card', title: t('quoteCard.command'), subtitle: t('switcher.kind.command') });
    }
    if (!isMobileOs() && !mobile.active) {
      list.push({ id: 'action:compile', title: t('compile.open'), subtitle: t('switcher.kind.command') });
    }
    if (publishHooks.enabled && !isMobileOs()) {
      list.push({
        id: 'action:publish',
        title: publishHooks.titlebarLabel ?? publishHooks.settingsLabel ?? 'Publish',
        subtitle: t('switcher.kind.command'),
      });
    }
    return list;
  });

  const catalog = $derived.by(() =>
    buildSwitcherCatalog({
      tree: binder.tree,
      codexEntries: codex.entries,
      codexKindLabel: (entry) => codex.labelFor(entryKey(entry)),
      codexInk: (entry) => inkOf(entry),
      researchItems: research.items,
      commands,
      seriesBooks: series.currentSeries
        ? series.siblingBooks
            .filter((b) => b.status === 'available')
            .map((b) => ({
              project_id: b.project_id,
              path: b.path,
              title: b.title,
              book_number: b.book_number,
              seriesTitle: series.currentSeries!.title,
            }))
        : [],
    }),
  );

  const results = $derived(filterSwitcherItems(catalog, query, mode, ui.recentTargets));
  const activeOptionId = $derived(results.length > 0 ? `${uid}-opt-${Math.min(activeIdx, results.length - 1)}` : undefined);

  $effect(() => {
    if (!open) return;
    query = mode === 'commands' ? '>' : '';
    activeIdx = 0;
    void tick().then(() => {
      if (!inputEl) return;
      inputEl.focus();
      const end = inputEl.value.length;
      inputEl.setSelectionRange(end, end);
    });
  });

  $effect(() => {
    if (activeIdx >= results.length) activeIdx = Math.max(0, results.length - 1);
  });

  function scrollActiveIntoView() {
    void tick().then(() => {
      if (!activeOptionId) return;
      document.getElementById(activeOptionId)?.scrollIntoView({ block: 'nearest' });
    });
  }

  function kindLabel(item: SwitcherItem): string {
    if (item.kind === 'scene') return t('switcher.kind.scene');
    if (item.kind === 'folder') return t('switcher.kind.folder');
    if (item.kind === 'codex') return t('switcher.kind.codex');
    if (item.kind === 'research') return t('switcher.kind.research');
    return t('switcher.kind.command');
  }

  async function execute(item: SwitcherItem) {
    onclose(false);
    await tick();
    const keepFocus =
      item.kind === 'scene' ||
      item.commandId === 'action:focus' ||
      item.commandId === 'action:veil' ||
      item.commandId === 'action:typewriter' ||
      item.commandId === 'action:sprint' ||
      item.commandId === 'action:quote-card' ||
      item.commandId === 'action:chapter-flow' ||
      item.commandId === 'action:read-aloud';
    if (ui.focus && !keepFocus) await onexitfocus();

    if (item.kind === 'scene') {
      leaveSearchForNav(async () => {
        ui.codexReturn = false;
        ui.closeNarrowContents();
        ui.view = 'write';
        binder.expandTo(item.id);
        await binder.select(item.id, { holdInput: true });
        await tick();
        editorSession.focus();
      }, giveKeysToView);
      return;
    }
    if (item.kind === 'folder') {
      leaveSearchForNav(() => {
        ui.closeNarrowContents();
        board.open({ kind: 'folder', id: item.id });
      }, giveKeysToView);
      return;
    }
    if (item.kind === 'codex') {
      leaveSearchForNav(() => {
        ui.closeNarrowContents();
        void openEntry(item.id);
      }, giveKeysToView);
      return;
    }
    if (item.kind === 'research' && item.researchItem) {
      const target = item.researchItem;
      leaveSearchForNav(() => {
        ui.closeNarrowContents();
        void research.open(target);
      }, giveKeysToView);
      return;
    }
    if (item.seriesBookPath) {
      void project.open(item.seriesBookPath);
      return;
    }
    if (item.commandId) {
      await onruncommand(item.commandId);
    }
  }

  function onDialogKeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose(true);
      return;
    }
    if (e.key === 'Tab') {
      e.preventDefault();
      inputEl?.focus();
      return;
    }
    if (results.length === 0) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      activeIdx = (activeIdx + 1) % results.length;
      scrollActiveIntoView();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      activeIdx = (activeIdx - 1 + results.length) % results.length;
      scrollActiveIntoView();
    } else if (e.key === 'PageDown') {
      e.preventDefault();
      activeIdx = Math.min(results.length - 1, activeIdx + 8);
      scrollActiveIntoView();
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      activeIdx = Math.max(0, activeIdx - 8);
      scrollActiveIntoView();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const target = results[Math.min(activeIdx, results.length - 1)];
      if (target) void execute(target);
    }
  }
</script>

{#if open}
  <div
    class="backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onclose(true);
    }}
  >
    <div
      class="sheet"
      role="dialog"
      aria-modal="true"
      aria-label={t('switcher.title')}
      data-testid="quick-switcher"
      tabindex="-1"
      onkeydown={onDialogKeydown}
    >
      <div class="input-row">
        <input
          bind:this={inputEl}
          type="text"
          class="query"
          bind:value={query}
          role="combobox"
          aria-label={t('switcher.placeholder')}
          aria-expanded="true"
          aria-controls={listId}
          aria-activedescendant={activeOptionId}
          aria-autocomplete="list"
          placeholder={t('switcher.placeholder')}
          data-testid="quick-switcher-input"
          spellcheck="false"
          autocomplete="off"
        />
      </div>
      <ul class="results" id={listId} role="listbox" aria-label={t('switcher.title')} data-testid="quick-switcher-list">
        {#if results.length === 0}
          <li class="empty" role="presentation" data-testid="quick-switcher-empty">{t('switcher.empty')}</li>
        {:else}
          {#each results as item, i (item.uid)}
            {@const selected = i === activeIdx}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <li
              id="{uid}-opt-{i}"
              class="opt"
              class:is-active={selected}
              role="option"
              aria-selected={selected}
              data-testid="quick-switcher-item"
              data-kind={item.kind}
              onmouseenter={() => (activeIdx = i)}
              onmousedown={(e) => e.preventDefault()}
              onclick={() => void execute(item)}
            >
              <span class="main">
                {#if item.ink}
                  <span class="dot" style:background="var(--{item.ink})" aria-hidden="true"></span>
                {/if}
                <span class="title">{item.title}</span>
                {#if item.subtitle}
                  <span class="sub">{item.subtitle}</span>
                {/if}
              </span>
              <span class="meta">
                {#if item.shortcut}
                  <kbd class="kbd">{item.shortcut}</kbd>
                {:else}
                  <span class="kind">{kindLabel(item)}</span>
                {/if}
              </span>
            </li>
          {/each}
        {/if}
      </ul>
      <div class="foot" aria-hidden="true">
        <span>{t('switcher.hint')}</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding: min(14vh, 112px) 16px 24px;
    background: color-mix(in oklch, var(--bg) 52%, transparent);
  }
  .sheet {
    width: min(560px, 100%);
    max-height: min(460px, 72vh);
    display: flex;
    flex-direction: column;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    box-shadow: 0 18px 42px -18px var(--shadow);
    overflow: hidden;
  }
  .input-row {
    padding: 12px 14px;
    border-bottom: 1px solid var(--line-soft);
  }
  .query {
    width: 100%;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--ink);
    font-family: var(--sans);
    font-size: 14px;
    line-height: 1.4;
  }
  .query::placeholder {
    color: var(--ink-3);
  }
  .results {
    margin: 0;
    padding: 6px;
    list-style: none;
    overflow-y: auto;
    flex: 1 1 auto;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    color: var(--ink);
  }
  .opt.is-active {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
  }
  .main {
    min-width: 0;
    flex: 1 1 auto;
    display: flex;
    align-items: baseline;
    gap: 8px;
    overflow: hidden;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: var(--radius-pill);
    background: var(--akari);
    flex: 0 0 auto;
    align-self: center;
  }
  .title {
    font-size: 13px;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: var(--ui-small);
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
  }
  .kind {
    font-size: 11px;
    color: var(--ink-2);
  }
  .kbd {
    font-family: var(--sans);
    font-size: 11px;
    color: var(--ink-2);
    padding: 1px 5px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
  }
  .empty {
    padding: 20px 12px;
    text-align: center;
    font-size: 13px;
    color: var(--ink-3);
  }
  .foot {
    padding: 7px 14px;
    border-top: 1px solid var(--line-soft);
    font-size: 11px;
    color: var(--ink-3);
  }
</style>
