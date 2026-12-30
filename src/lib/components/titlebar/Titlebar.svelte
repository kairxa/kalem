<script lang="ts">
  import { onMount } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { formatMenuItems, type FormatGroup } from '../../editor/formatItems';
  import { t, type MessageKey } from '../../i18n';
  import { editorSession, SAVE_HINT } from '../../stores/editorSession.svelte';
  import { binder } from '../../stores/binder.svelte';
  import { board } from '../../stores/board.svelte';
  import { chapterFlow } from '../../stores/chapterFlow.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { craftLenses } from '../../stores/craftLenses.svelte';
  import { cuttings } from '../../stores/cuttings.svelte';
  import { deskDock } from '../../stores/deskDock.svelte';
  import { editorialModals } from '../../stores/editorialModals.svelte';
  import { history } from '../../stores/history.svelte';
  import { deskRoom, hasWideMargin, wideHeader } from '../../stores/media.svelte';
  import { project } from '../../stores/project.svelte';
  import { readAloud } from '../../stores/readAloud.svelte';
  import { sceneFind } from '../../stores/sceneFind.svelte';
  import { sceneOps } from '../../stores/sceneOps.svelte';
  import { series } from '../../stores/series.svelte';
  import { confirmAndExportBackup } from '../../stores/projectBackup';
  import { clip, research } from '../../stores/research.svelte';
  import { revision } from '../../stores/revision.svelte';
  import { ui, type SettingsPage } from '../../stores/ui.svelte';
  import { capabilities } from '../../sync/capabilities.svelte';
  import { publishHooks } from '../../publish/hooks';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';
  import RevisionPill from '../revision/RevisionPill.svelte';
  import Icon from '../ui/Icon.svelte';
  import { update } from '../../update/update.svelte';
  import { appWindow } from './window';
  import { isMobileOs, os } from '../../platform';

  const FORMAT_MENU: readonly FormatGroup[] = ['format', 'insert', 'review'];

  let {
    onsettings,
    onhelp,
    onfocus,
    oncompile,
    onswitcher,
    closeSettings,
  }: {
    onsettings?: (page?: SettingsPage) => void;
    onhelp?: () => void;
    onfocus?: () => void;
    oncompile?: () => void;
    onswitcher?: () => void;
    closeSettings?: (target: HTMLElement) => Promise<void>;
  } = $props();

  const formatShown = $derived(
    !!project.info && ui.view === 'write' && !!editorSession.activeId && !ui.focus && !chapterFlow.open,
  );
  const compactBar = $derived(!!project.info && !ui.focus && !wideHeader.matches && !isMobileOs());
  const sceneAt = $derived(formatShown && (!hasWideMargin() || deskRoom.tight) && editorSession.activeId ? binder.find(editorSession.activeId) : null);
  const revInBar = $derived(sceneAt?.node.kind === 'doc');
  let formatOpen = $state(false);
  let formatBtn = $state<HTMLButtonElement>();
  let projectMenuOpen = $state(false);
  let projectBtn = $state<HTMLButtonElement>();
  let moreBtn = $state<HTMLButtonElement>();

  $effect(() => {
    if (!formatShown) formatOpen = false;
  });
  $effect(() => {
    if (!project.info || ui.focus || otherModal) projectMenuOpen = false;
  });
  $effect(() => {
    if (!compactBar || otherModal) ui.titlebarMoreOpen = false;
  });

  function onGear(e: MouseEvent) {
    if (settingsGearInert) return;
    if (ui.settingsOpen && closeSettings) {
      void closeSettings(e.currentTarget as HTMLElement);
      return;
    }
    onsettings?.(update.ready && !ui.settingsOpen ? 'about' : undefined);
  }

  function onHelp(e: MouseEvent) {
    if (otherModal) return;
    if (ui.settingsOpen && ui.settingsPage === 'help' && closeSettings) {
      void closeSettings(e.currentTarget as HTMLElement);
      return;
    }
    onhelp?.();
  }

  function writeToolItems(prefix: 'project' | 'titlebar-more'): MenuItem[] {
    const out: MenuItem[] = [];
    if (ui.view === 'write' && editorSession.activeId && !ui.comicFullMode && !chapterFlow.open) {
      out.push({
        id: 'scene-find',
        label: t('sceneFind.label'),
        testid: `${prefix}-scene-find`,
        run: () => sceneFind.openBar({ replace: false }),
      });
      if (craftLenses.activeDocIsProse) {
        out.push({
          id: 'reread-lenses',
          label: t('lenses.title'),
          testid: prefix === 'project' ? 'project-reread-lenses' : 'titlebar-more-reread',
          run: () => {
            ui.veilPopoverOpen = false;
            ui.sprintPopoverOpen = false;
            ui.lensPopoverOpen = true;
          },
        });
      }
      const activeHit = binder.find(editorSession.activeId);
      const isLiveProseScene = Boolean(
        activeHit &&
          !activeHit.inTrash &&
          activeHit.node.kind === 'doc' &&
          (!activeHit.node.doc_type || activeHit.node.doc_type === 'prose'),
      );
      if (isLiveProseScene) {
        out.push({
          id: 'split-scene',
          label: t('sceneOps.splitCommand'),
          testid: `${prefix}-split-scene`,
          run: () => sceneOps.openSplitModal(),
        });
        if (!isMobileOs()) {
          out.push({
            id: 'read-aloud',
            label: t('readAloud.action'),
            testid: `${prefix}-read-aloud`,
            run: () => void readAloud.startFromEditor(false),
          });
        }
      }
    }
    if (binder.tree) {
      out.push(
        {
          id: 'cuttings',
          label: t('cuttings.title'),
          testid: `${prefix}-cuttings`,
          run: () => {
            if (ui.view !== 'write') ui.view = 'write';
            cuttings.toggle();
          },
        },
        {
          id: 'chapter-flow',
          label: t('chapterFlow.action'),
          testid: `${prefix}-chapter-flow`,
          run: () => {
            if (ui.view !== 'write') ui.view = 'write';
            void chapterFlow.openForActiveScene();
          },
        },
      );
    }
    return out;
  }

  function openWebCopyFromTitlebar(): void {
    const hit = editorSession.activeId ? binder.find(editorSession.activeId) : null;
    const isLiveProse =
      !!hit && !hit.inTrash && hit.node.kind === 'doc' && hit.node.doc_type !== 'comic' && hit.node.doc_type !== 'vn';
    editorialModals.openWebCopy(
      isLiveProse && editorSession.activeId
        ? { kind: 'scene', id: editorSession.activeId }
        : { kind: 'folder', id: binder.tree!.manuscript.id },
    );
  }

  const projectMenuItems = (): MenuItem[] => [
    ...(onswitcher && !isMobileOs()
      ? [{ id: 'switcher', label: t('switcher.menu'), testid: 'project-switcher', run: () => onswitcher() }]
      : []),
    ...writeToolItems('project'),
    ...(!isMobileOs()
      ? [{ id: 'docx-review', label: t('docxReview.menu'), testid: 'project-docx-review', run: () => editorialModals.openDocxReview() }]
      : []),
    ...(binder.tree
      ? [{ id: 'web-copy', label: t('webCopy.menu'), testid: 'project-web-copy', run: openWebCopyFromTitlebar }]
      : []),
    { id: 'series', label: t('series.menu'), testid: 'project-series', run: () => series.openModal() },
    ...series.siblingBooks
      .filter((b) => b.status === 'available')
      .map((b) => ({
        id: `series-book-${b.project_id}`,
        label: b.book_number ? `${b.book_number}. ${b.title}` : b.title,
        testid: `project-series-book-${b.project_id}`,
        run: () => void project.open(b.path),
      })),
    {
      id: 'backup-save',
      label: t('backup.save'),
      testid: 'project-backup-save',
      disabled: project.busy,
      run: () => confirmAndExportBackup(() => project.exportBackup()),
    },
    { id: 'close', label: t('project.close'), testid: 'project-close', run: () => void project.close() },
  ];

  const moreMenuItems = (): MenuItem[] => {
    const items: MenuItem[] = [];
    if (formatShown) {
      items.push({
        id: 'format',
        label: t('format.title'),
        testid: 'titlebar-more-format',
        run: () => {
          ui.titlebarMoreOpen = false;
          formatOpen = true;
        },
      });
    }
    if (project.info && !ui.focus && !isMobileOs()) {
      if (publishHooks.isLinked) {
        items.push({
          id: 'publish',
          label: publishHooks.titlebarLabel ?? publishHooks.settingsLabel ?? 'Publish',
          testid: 'titlebar-more-publish',
          run: () => publishHooks.openSheet(),
        });
      }
      items.push({ id: 'compile', label: t('compile.open'), testid: 'titlebar-more-compile', run: () => oncompile?.() });
    }
    if (project.info && onswitcher && !isMobileOs()) {
      items.push({ id: 'switcher', label: t('switcher.menu'), testid: 'titlebar-more-switcher', run: () => onswitcher() });
    }
    if (project.info) {
      items.push(...writeToolItems('titlebar-more'));
      items.push({ id: 'focus', label: t('focus.label'), testid: 'titlebar-more-focus', run: () => onfocus?.() });
    }
    items.push({ id: 'help', label: t('help.open'), testid: 'titlebar-more-help', run: () => onhelp?.() });
    return items;
  };

  const otherModal = $derived(
    ui.switcherOpen ||
      ui.snapshotOpen ||
      !!collections.editing ||
      !!ui.templatePicker ||
      ui.compileOpen ||
      ui.publishOpen ||
      ui.quoteCardOpen ||
      !!ui.confirm ||
      ui.importOpen ||
      clip.open ||
      !!revision.compare ||
      !!ui.familyPanel ||
      ui.reportOpen ||
      !!ui.codexKindSheet ||
      editorialModals.anyOpen ||
      deskDock.hasDeskModal() ||
      ui.hasViewModal,
  );
  const modal = $derived(ui.settingsOpen || otherModal);
  const settingsGearInert = $derived(
    otherModal && !(ui.settingsOpen && ui.hasViewModal && !ui.hasLockedViewModal && !ui.confirm && !ui.reportOpen),
  );

  function keepSheetFocus(e: MouseEvent) {
    if (modal) e.preventDefault();
  }

  async function runTool(e: MouseEvent, action: () => void) {
    if (otherModal) return;
    const target = e.currentTarget as HTMLElement;
    if (ui.settingsOpen) await closeSettings?.(target);
    action();
  }

  const win = appWindow();
  const active = $derived(editorSession.active);
  let maximized = $state(false);

  function boardCrumbTitle(): string {
    const scope = board.current;
    if (scope?.kind === 'collection') {
      return collections.list.find((c) => c.id === scope.id)?.name ?? t(ui.view === 'outliner' ? 'view.outliner' : 'view.corkboard');
    }
    if (scope?.kind === 'folder') {
      const rootId = binder.tree?.manuscript.id;
      if (scope.id !== rootId) {
        const hit = binder.find(scope.id);
        if (hit && !hit.inTrash) return hit.node.title;
      }
    }
    return t(ui.view === 'outliner' ? 'view.outliner' : 'view.corkboard');
  }

  const VIEW_CRUMB: Record<string, MessageKey> = {
    names: 'names.title',
    plot: 'view.plot',
    plan: 'plan.title',
    timeline: 'timeline.title',
  };

  function resolveRoomCrumb(): string | null {
    const v = ui.view;
    if (v === 'codex') {
      const key =
        ui.codexTab === 'family'
          ? 'codex.tab.family'
          : ui.codexTab === 'pinboard'
            ? 'codex.tab.pinboard'
            : ui.codexTab === 'series'
              ? 'codex.tab.series'
              : 'codex.browseTitle';
      return t(key);
    }
    if (v === 'research') return research.currentItem?.title ?? null;
    if (v === 'corkboard' || v === 'outliner') return boardCrumbTitle();
    if (v === 'history') return history.tab === 'versions' && history.scope === 'scene' && active ? active.title : t('view.history');
    return VIEW_CRUMB[v] ? t(VIEW_CRUMB[v]) : (active?.title ?? null);
  }

  const roomCrumb = $derived(resolveRoomCrumb());

  const showSave = $derived(!!active && (ui.view === 'write' || active.save !== 'saved'));

  const SAVE_LABEL: Record<string, MessageKey> = {
    saved: 'save.saved',
    dirty: 'save.dirty',
    saving: 'save.saving',
    unsaved: 'save.unsaved',
  };

  const unsavedLabel = $derived(
    active?.save === 'unsaved' ? `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}` : undefined,
  );

  onMount(() => {
    if (!win) return;
    let gone = false;
    let unlisten: (() => void) | undefined;
    const sync = () =>
      win.isMaximized().then(
        (on) => (maximized = on),
        () => {},
      );
    void sync();
    win.onResized(sync).then(
      (off) => (gone ? off() : (unlisten = off)),
      () => {},
    );
    return () => {
      gone = true;
      unlisten?.();
    };
  });

  const maxLabel = $derived(t(maximized ? 'window.restore' : 'window.maximize'));
</script>

<header class="titlebar" class:menu-open={projectMenuOpen || ui.titlebarMoreOpen || formatOpen} data-tauri-drag-region="deep" data-testid="titlebar" data-chrome="bar">
  <div class="lead" class:has-rev={revInBar} data-tauri-drag-region="deep" inert={ui.focus}>
    <div class="titles" data-tauri-drag-region="deep">
      <div class="mark">Kalem<b>.</b></div>
      {#if update.alpha && isMobileOs()}
        <span class="alpha preview-pill" data-testid="titlebar-alpha">{t('alpha.pill')}</span>
      {:else if update.alpha}
        <button
          class="alpha"
          data-testid="titlebar-alpha"
          title={t('report.pillLabel')}
          aria-label={t('report.pillLabel')}
          aria-haspopup="dialog"
          inert={modal}
          onclick={(e) => ui.openReport(e.currentTarget)}>{t('alpha.pill')}</button
        >
      {/if}
      {#if capabilities.previewCopy}
        <span class="alpha preview-pill" data-tauri-drag-region="deep" data-testid="titlebar-preview">{capabilities.previewCopy.pill}</span>
      {/if}
      {#if project.info}
        <div class="crumb" data-tauri-drag-region="deep" data-testid="crumb">
          <span class="menu-wrap book-wrap">
            <button
              type="button"
              class="book-menu-btn"
              bind:this={projectBtn}
              data-testid="project-menu-open"
              inert={otherModal}
              tabindex={ui.settingsOpen ? -1 : undefined}
              title={project.info.title}
              aria-label="{project.info.title} — {t('project.menu')}"
              aria-haspopup="menu"
              aria-expanded={projectMenuOpen}
              onmousedown={keepSheetFocus}
              onclick={(e) =>
                void runTool(e, () => {
                  const next = !projectMenuOpen;
                  if (next) ui.closeNarrowContents();
                  projectMenuOpen = next;
                })
              }
            >
              <strong>{project.info.title}</strong><Icon name="chev" size={10} class="book-chev" />
            </button>
            {#if projectMenuOpen}
              <RowMenu
                align="left"
                label={t('project.menu')}
                testid="project-menu"
                items={projectMenuItems()}
                onclose={() => {
                  projectMenuOpen = false;
                  projectBtn?.focus();
                }}
              />
            {/if}
          </span>
          {#if roomCrumb}
            <span class="sep"></span>
            <span class="scene" data-testid="crumb-scene" title={roomCrumb}>{roomCrumb}</span>
          {/if}
          {#if showSave && active}
            {#if active.save === 'unsaved' && !active.orphan}
              <button
                type="button"
                class="save save-retry"
                data-state="unsaved"
                data-testid="save-state"
                data-error={active.error ?? undefined}
                inert={otherModal}
                tabindex={ui.settingsOpen ? -1 : undefined}
                title={unsavedLabel}
                aria-label={unsavedLabel}
                onmousedown={keepSheetFocus}
                onclick={(e) => void runTool(e, () => void editorSession.flushAll())}
              >
                <i></i><span>{t(SAVE_LABEL.unsaved)}</span>
              </button>
            {:else}
              <span
                class="save"
                data-state={active.save}
                data-testid="save-state"
                data-error={active.error ?? undefined}
                title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
              >
                <i></i><span>{t(SAVE_LABEL[active.save])}</span>
              </span>
            {/if}
          {/if}
          {#if capabilities.pill}
            {@const Pill = capabilities.pill}
            <Pill {modal} />
          {/if}
        </div>
      {/if}
    </div>
    <div class="tools" class:has-rev={revInBar}>
      {#if sceneAt && sceneAt.node.kind === 'doc'}
        <span class="rev"><RevisionPill testid="titlebar-revision" scene={!sceneAt.inTrash} inert={otherModal}
          beforeOpen={ui.settingsOpen ? closeSettings : undefined} compact /></span>
      {/if}
      {#if compactBar}
        <span class="menu-wrap">
          <button
            type="button"
            class="tb-icon"
            bind:this={moreBtn}
            data-testid="titlebar-more"
            inert={otherModal}
            tabindex={ui.settingsOpen ? -1 : undefined}
            title={t('titlebar.more')}
            aria-label={t('titlebar.more')}
            aria-haspopup="menu"
            aria-expanded={ui.titlebarMoreOpen}
            onmousedown={keepSheetFocus}
            onclick={(e) =>
              void runTool(e, () => {
                const next = !ui.titlebarMoreOpen;
                if (next) ui.closeNarrowContents();
                ui.titlebarMoreOpen = next;
              })
            }
          >
            <Icon name="more" size={15} />
          </button>
          {#if ui.titlebarMoreOpen}
            <RowMenu
              label={t('titlebar.more')}
              testid="titlebar-more-menu"
              items={moreMenuItems()}
              onclose={() => {
                ui.titlebarMoreOpen = false;
                moreBtn?.focus();
              }}
            />
          {/if}
          {#if formatOpen && formatShown}
            <RowMenu
              label={t('format.title')}
              testid="format-menu"
              items={formatMenuItems(editorView, { before: (view) => view.focus(), groups: FORMAT_MENU })}
              onclose={() => {
                formatOpen = false;
                moreBtn?.focus();
              }}
            />
          {/if}
        </span>
      {:else}
        {#if formatShown}
          <span class="menu-wrap">
            <button
              class="tb-icon"
              bind:this={formatBtn}
              data-testid="format-menu-open"
              inert={otherModal}
              tabindex={ui.settingsOpen ? -1 : undefined}
              title={t('format.menuOpen')}
              aria-label={t('format.menuOpen')}
              aria-haspopup="menu"
              aria-expanded={formatOpen}
              onmousedown={keepSheetFocus}
              onclick={(e) => void runTool(e, () => (formatOpen = !formatOpen))}
            >
              <Icon name="format" size={15} />
            </button>
            {#if formatOpen}
              <RowMenu
                label={t('format.title')}
                testid="format-menu"
                items={formatMenuItems(editorView, { before: (view) => view.focus(), groups: FORMAT_MENU })}
                onclose={() => {
                  formatOpen = false;
                  formatBtn?.focus();
                }}
              />
            {/if}
          </span>
        {/if}
        {#if project.info && !ui.focus && !isMobileOs()}
          {#if publishHooks.titlebarButton}
            {@const PublishBtn = publishHooks.titlebarButton}
            <PublishBtn inert={otherModal} tabindex={ui.settingsOpen ? -1 : undefined} />
          {/if}
          <button
            class="tb-btn compile"
            data-testid="compile-open"
            inert={otherModal}
            tabindex={ui.settingsOpen ? -1 : undefined}
            title={t('compile.open')}
            aria-label={t('compile.open')}
            aria-haspopup="dialog"
            aria-expanded={ui.compileOpen}
            onmousedown={keepSheetFocus}
            onclick={(e) => void runTool(e, () => oncompile?.())}
          >
            <Icon name="compile" size={14} /><span class="txt">{t('compile.open')}</span>
          </button>
        {/if}
        {#if project.info}
          <button
            class="tb-icon"
            data-testid="focus-toggle"
            inert={otherModal}
            tabindex={ui.settingsOpen ? -1 : undefined}
            title={t('focus.toggle')}
            aria-label={t('focus.toggle')}
            aria-pressed={ui.focus}
            onmousedown={keepSheetFocus}
            onclick={(e) => void runTool(e, () => onfocus?.())}
          >
            <Icon name="focus" size={15} />
          </button>
        {/if}
        <button
          class="tb-icon"
          data-testid="help-open"
          inert={otherModal}
          tabindex={ui.settingsOpen ? -1 : undefined}
          title={t('help.openKey')}
          aria-label={t('help.open')}
          aria-keyshortcuts="F1"
          aria-haspopup="dialog"
          aria-expanded={ui.settingsOpen && ui.settingsPage === 'help'}
          onmousedown={keepSheetFocus}
          onclick={onHelp}
        >
          <Icon name="help" size={15} />
        </button>
      {/if}
      <button
        class="tb-icon"
        data-testid="settings-open"
        data-update={update.ready ? 'ready' : undefined}
        inert={settingsGearInert}
        tabindex={ui.settingsOpen ? -1 : undefined}
        title={t(update.ready ? 'settings.openUpdateReady' : 'settings.open')}
        aria-label={t(update.ready ? 'settings.openUpdateReady' : 'settings.open')}
        aria-haspopup="dialog"
        onmousedown={keepSheetFocus}
        onclick={onGear}
      >
        <Icon name="settings" size={15} />
      </button>
    </div>
  </div>
  {#if win && os !== 'mac' && !isMobileOs()}
    <div class="wc">
      <button title={t('window.minimize')} aria-label={t('window.minimize')} data-testid="window-min" tabindex={modal ? -1 : undefined} onmousedown={keepSheetFocus} onclick={() => win.minimize()}>
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" /></svg>
      </button>
      <button title={maxLabel} aria-label={maxLabel} data-testid="window-max" data-maximized={maximized} tabindex={modal ? -1 : undefined} onmousedown={keepSheetFocus} onclick={() => win.toggleMaximize()}>
        {#if maximized}
          <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" /></svg>
        {:else}
          <svg viewBox="0 0 10 10" aria-hidden="true"><rect x=".5" y=".5" width="9" height="9" /></svg>
        {/if}
      </button>
      <button class="x" title={t('window.close')} aria-label={t('window.close')} data-testid="window-close" tabindex={modal ? -1 : undefined} onmousedown={keepSheetFocus} onclick={() => win.close()}>
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M.5.5l9 9M9.5.5l-9 9" /></svg>
      </button>
    </div>
  {/if}
</header>

<style>
  :global(html[data-platform='mac']) .titlebar {
    --mac-traffic-room: 72px;
  }
  :global(html[data-platform='mac']) .lead {
    padding-left: var(--mac-traffic-room);
  }

  .titlebar {
    display: flex;
    align-items: center;
    min-width: 0;
    height: var(--titlebar-h);
    background: var(--bg-rail);
    border-bottom: 1px solid var(--line-soft);
    user-select: none;
    position: relative;
    z-index: 5;
    transition:
      background-color 0.45s var(--ease),
      border-color 0.45s var(--ease);
  }
  .titlebar.menu-open,
  .titlebar:has([aria-expanded='true']) {
    z-index: 38;
  }
  .lead {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    transition: opacity 0.45s var(--ease);
  }
  .titles {
    flex: 1;
    display: flex;
    align-items: baseline;
    min-width: 0;
  }
  .mark {
    width: auto;
    padding: 0 14px 0 16px;
    flex: none;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    color: var(--ink-2);
    letter-spacing: 0.01em;
  }
  .mark b {
    font-weight: 400;
    color: var(--akari);
  }
  .alpha {
    flex: none;
    align-self: center;
    margin: 0 12px 0 -4px;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    font-size: 10px;
    line-height: 15px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .titles:has(.preview-pill) .alpha {
    align-self: baseline;
  }
  .preview-pill {
    color: var(--ink-2);
  }
  button.alpha:hover {
    color: var(--ink-2);
    border-color: var(--ink-3);
  }
  [data-testid='settings-open'][data-update='ready'] {
    position: relative;
  }
  [data-testid='settings-open'][data-update='ready']::after {
    content: '';
    position: absolute;
    top: 5px;
    right: 5px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--akari);
  }
  .crumb {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    font-size: 13px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .crumb:has(:global([data-testid='sync-state'])) {
    align-items: baseline;
  }
  .crumb:has(:global([data-testid='sync-state'])) .save {
    align-items: baseline;
  }
  .book-wrap {
    align-self: baseline;
    align-items: baseline;
    min-width: 0;
    flex: 0 2 auto;
  }
  .book-menu-btn {
    display: inline-flex;
    align-items: baseline;
    gap: 4px;
    max-width: 100%;
    min-width: 0;
    padding: 3px 6px;
    border-radius: var(--radius-btn);
    color: var(--ink-2);
    transition:
      background-color 0.16s var(--ease),
      color 0.16s var(--ease);
  }
  .book-menu-btn:hover,
  .book-menu-btn[aria-expanded='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .book-menu-btn strong {
    font-weight: 500;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .book-menu-btn :global(.book-chev) {
    align-self: center;
    flex: none;
    color: var(--ink-3);
    transform: rotate(90deg);
  }
  .crumb .scene {
    align-self: baseline;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .crumb:has(:global([data-testid='sync-state'])) .scene {
    min-width: 40px;
  }
  .sep {
    align-self: center;
    flex: none;
    width: 1px;
    height: 12px;
    background: var(--line);
  }
  .save {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-left: 6px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .save i {
    align-self: center;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--line);
  }
  .save[data-state='dirty'] i,
  .save[data-state='saving'] i {
    background: var(--ink-3);
  }
  .save[data-state='unsaved'] {
    color: var(--shu);
  }
  .save[data-state='unsaved'] i {
    background: var(--shu);
  }
  .save-retry {
    padding: 2px 6px;
    margin-left: 2px;
    border-radius: var(--radius-sm);
    cursor: pointer;
    transition: background-color 0.14s var(--ease);
  }
  .save-retry:hover {
    background: color-mix(in oklch, var(--shu) 12%, transparent);
  }
  .save-retry:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .rev {
    display: flex;
    margin-right: 6px;
  }
  .tools {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 6px;
  }
  .tb-btn {
    white-space: nowrap;
    font-size: 12px;
    color: var(--ink-3);
    padding: 3px 10px;
    margin-right: 4px;
    border-radius: var(--radius-btn);
  }
  .compile {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding-left: 8px;
  }
  .compile[aria-expanded='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .tb-icon {
    width: 30px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-btn);
    color: var(--ink-3);
  }
  .menu-wrap {
    position: relative;
    display: flex;
  }
  .tb-btn:hover,
  .tb-icon:hover,
  .tb-icon[aria-expanded='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .wc {
    flex: none;
    display: flex;
    height: 100%;
    transition: opacity 0.3s var(--ease);
  }
  .wc::before {
    content: '';
    align-self: center;
    width: 1px;
    height: 14px;
    margin-right: 2px;
    background: var(--line-soft);
    transition: opacity 0.3s var(--ease);
  }
  :global([data-focus='true']) .wc::before {
    opacity: 0;
  }
  .wc button {
    width: 46px;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .wc button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .wc button.x:hover {
    background: var(--close-hover);
    color: #fff;
  }
  .wc svg {
    width: 10px;
    height: 10px;
    stroke: currentColor;
    stroke-width: 1;
    fill: none;
  }

  :global([data-focus='true']) .titlebar {
    background: transparent;
    border-color: transparent;
    pointer-events: none;
  }
  :global([data-focus='true']) .lead {
    opacity: 0;
    pointer-events: none;
  }
  :global([data-focus='true']) .wc {
    opacity: 0.35;
    pointer-events: auto;
  }
  :global([data-focus='true']) .wc:hover,
  :global([data-focus='true']) .wc:focus-within {
    opacity: 1;
  }
  @media (max-width: 1100px) {
    .compile {
      width: 30px;
      height: 26px;
      padding: 0;
      margin-right: 0;
      display: grid;
      place-items: center;
      border-radius: var(--radius-btn);
    }
    .compile .txt {
      display: none;
    }
  }
  @media (max-width: 980px) {
    .titles:has(.preview-pill) button.alpha {
      display: none;
    }
  }
  @media (max-width: 880px) {
    button.alpha {
      display: none;
    }
  }
  @media (max-width: 840px) {
    .preview-pill {
      display: none;
    }
  }
  @media (max-width: 780px) {
    .crumb .sep,
    .crumb .scene {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .titlebar,
    .lead,
    .wc {
      transition: none;
    }
  }
</style>
