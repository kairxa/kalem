<script lang="ts">
  import { tick } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { isMobileOs, usesMacShortcuts } from '../../platform';
  import { publishHooks } from '../../publish/hooks';
  import { entryKey } from '../../codex/kinds';
  import { binder } from '../../stores/binder.svelte';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { compile } from '../../stores/compile.svelte';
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
    onlineHistoryAvailable = false,
    onclose,
    onruncommand,
    onexitfocus,
    giveKeysToView,
  }: {
    open: boolean;
    mode: SwitcherMode;
    onlineHistoryAvailable?: boolean;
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

  function activeCanMergeNext(): boolean {
    if (!activeIsLiveProseScene() || !editorSession.activeId) return false;
    const hit = binder.find(editorSession.activeId);
    const siblings = hit?.parent?.children ?? [];
    const idx = siblings.findIndex((c) => c.id === editorSession.activeId);
    const next = idx >= 0 ? siblings[idx + 1] : undefined;
    return Boolean(next && next.kind === 'doc' && (!next.doc_type || next.doc_type === 'prose'));
  }

  function writeExtraParams() {
    return {
      inWriteDoc: ui.view === 'write' && !!editorSession.activeId && !ui.comicFullMode && !chapterFlow.open,
      inProseDoc: ui.view === 'write' && craftLenses.activeDocIsProse && !chapterFlow.open,
      inLiveProseScene: activeIsLiveProseScene(),
      hasMountedEditor: Boolean(editorView()),
      canMergeNext: activeCanMergeNext(),
    };
  }

  type CmdEntry = { id: SwitcherCommandId; title: string; subtitle: string; shortcut?: string; aliases?: string[] };

  const KEEP_FOCUS_COMMANDS = new Set<SwitcherCommandId>([
    'action:focus',
    'action:veil',
    'action:typewriter',
    'action:sprint',
    'action:quote-card',
    'action:scene-find',
    'action:lens-dialogue',
    'action:lens-repeats',
    'action:lens-words',
    'action:lens-off',
    'action:furigana',
    'action:chapter-flow',
    'action:read-aloud',
  ]);

  function canMakeQuoteCard(): boolean {
    if (ui.view !== 'write' || chapterFlow.open || ui.comicFullMode || !editorSession.activeId) return false;
    const h = binder.find(editorSession.activeId);
    return Boolean(h && !h.inTrash && h.node.kind === 'doc' && h.node.doc_type !== 'comic');
  }

  function appendEditorialCommands(list: CmdEntry[], sub: string): void {
    if (canMakeQuoteCard()) {
      list.push({ id: 'action:quote-card', title: t('quoteCard.command'), subtitle: sub });
    }
    if (binder.tree) {
      list.push({ id: 'action:web-copy', title: t('webCopy.menu'), subtitle: sub, aliases: ['web', 'ao3', 'wattpad', 'royal road', 'html', 'markdown', 'salin web'] });
    }
    if (project.info && !project.busy) {
      list.push({ id: 'action:backup-save', title: t('backup.save'), subtitle: sub, aliases: ['backup', 'zip', 'cadangan'] });
    }
  }

  function appendDesktopCommands(list: CmdEntry[], sub: string): void {
    const stableProject = Boolean(project.info && !project.busy);
    if (!isMobileOs() && !mobile.active) {
      if (stableProject) {
        list.push({ id: 'action:docx-review', title: t('docxReview.menu'), subtitle: sub, aliases: ['word', 'docx', 'editor', 'review', 'tinjau word'] });
      }
      list.push({ id: 'action:compile', title: t('compile.open'), subtitle: sub, aliases: ['export', 'ekspor', 'pdf', 'epub', 'docx'] });
      if (stableProject && !compile.running && !compile.coverBusy) {
        list.push({ id: 'action:book-studio', title: t('bookStudio.title'), subtitle: sub, aliases: ['studio', 'pdf', 'print', 'interior', 'typeset', 'tata letak'] });
      }
    }
    if (publishHooks.enabled && !isMobileOs()) {
      list.push({ id: 'action:publish', title: publishHooks.titlebarLabel ?? publishHooks.settingsLabel ?? 'Publish', subtitle: sub });
    }
  }

  const commands = $derived.by(() => {
    const sub = t('switcher.kind.command');
    const newItems: CmdEntry[] = isComicProject(project.info)
      ? [
          { id: 'action:new-comic-chapter', title: t('binder.newComicChapter'), subtitle: sub },
          { id: 'action:new-scene', title: t('binder.newProseScene'), subtitle: sub },
        ]
      : [
          { id: 'action:new-scene', title: t('binder.newScene'), subtitle: sub },
          { id: 'action:new-comic-chapter', title: t('binder.newComicChapter'), subtitle: sub },
        ];
    const list: CmdEntry[] = [
      { id: 'view:write', title: t('view.write'), subtitle: sub, shortcut: `${modLabel}1` },
      { id: 'view:corkboard', title: t('view.corkboard'), subtitle: sub, shortcut: `${modLabel}2` },
      { id: 'view:outliner', title: t('view.outliner'), subtitle: sub, shortcut: `${modLabel}3` },
      { id: 'view:plot', title: t('view.plot'), subtitle: sub, shortcut: `${modLabel}5` },
      { id: 'view:plan', title: t('plan.title'), subtitle: sub },
      { id: 'view:timeline', title: t('timeline.title'), subtitle: sub, shortcut: `${modLabel}Shift+T` },
      { id: 'view:codex', title: t('codex.title'), subtitle: sub, shortcut: `${modLabel}6` },
      { id: 'view:family', title: t('codex.tab.family'), subtitle: sub },
      { id: 'view:pinboard', title: t('codex.tab.pinboard'), subtitle: sub },
      ...(series.currentSeries || series.needsDeviceSetup
        ? [{ id: 'view:series' as SwitcherCommandId, title: t('codex.tab.series'), subtitle: sub, aliases: ['series codex', 'kodex seri'] }]
        : []),
      ...(series.currentSeries
        ? [{ id: 'view:series-timeline' as SwitcherCommandId, title: t('series.timelineTab'), subtitle: sub, aliases: ['series timeline', 'linimasa seri'] }]
        : []),
      { id: 'view:names', title: t('names.title'), subtitle: sub },
      { id: 'view:history', title: t('view.history'), subtitle: sub, shortcut: `${modLabel}4` },
      ...(onlineHistoryAvailable
        ? [{ id: 'view:history-online' as SwitcherCommandId, title: t('history.tabOnline'), subtitle: sub, aliases: ['online history', 'cloud', 'sync', 'riwayat online'] }]
        : []),
      { id: 'view:research', title: t('research.title'), subtitle: sub },
      ...newItems,
      { id: 'action:new-chapter', title: t('binder.newFolder'), subtitle: sub },
      { id: 'action:snapshot', title: t('snapshot.take'), subtitle: sub, shortcut: `${modLabel}Shift+S` },
      { id: 'action:settings', title: t('settings.title'), subtitle: sub, shortcut: `${modLabel},` },
      { id: 'action:focus', title: t('focus.label'), subtitle: sub, shortcut: `${modLabel}.` },
      { id: 'action:veil', title: t('drafting.veilCommand'), subtitle: sub },
      { id: 'action:typewriter', title: t('drafting.typewriterCommand'), subtitle: sub },
      { id: 'action:sprint', title: t('sprint.command'), subtitle: sub },
      { id: 'action:contents', title: t('binder.contents'), subtitle: sub, shortcut: `${modLabel}\\` },
      ...buildWriteExtraCommands({
        ...writeExtraParams(),
        hasActiveDoc: !!editorSession.activeId,
        isCompact: mobile.isCompact,
        isMobileOs: isMobileOs(),
        keepBesideActive: keepBeside.active,
        keepBesideCanSwap: keepBeside.canSwap,
        lensActive: !!craftLenses.active,
        modLabel,
        subtitle: sub,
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
          mergeNext: t('sceneOps.mergeWithNext'),
          furigana: t('furigana.menuAction'),
          chapterFlow: t('chapterFlow.action'),
          readAloud: t('readAloud.action'),
        },
      }),
      { id: 'action:search', title: t('search.title'), subtitle: sub, shortcut: `${modLabel}Shift+F` },
      { id: 'action:series', title: t('series.menu'), subtitle: sub, aliases: ['books', 'seri', 'universe'] },
      { id: 'action:help', title: t('help.open'), subtitle: sub, shortcut: 'F1' },
    ];
    appendEditorialCommands(list, sub);
    appendDesktopCommands(list, sub);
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
  const clampedIdx = $derived(results.length > 0 ? Math.min(activeIdx, results.length - 1) : 0);
  const activeOptionId = $derived(results.length > 0 ? `${uid}-opt-${clampedIdx}` : undefined);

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
    if (item.kind === 'series-book') return t('series.short');
    return t('switcher.kind.command');
  }

  async function execute(item: SwitcherItem) {
    onclose(false);
    await tick();
    const keepFocus = item.kind === 'scene' || Boolean(item.commandId && KEEP_FOCUS_COMMANDS.has(item.commandId));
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
      if (project.busy) return;
      const live = series.siblingBooks.find((b) => b.project_id === item.id && b.status === 'available');
      if (live) void project.open(live.path);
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
            {@const selected = i === clampedIdx}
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
