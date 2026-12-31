<script lang="ts">
  import { update } from './lib/update/update.svelte';
  import { mount, onMount, tick, unmount, untrack } from 'svelte';
  import { convertFileSrc } from '@tauri-apps/api/core';
  import { EditorView } from '@codemirror/view';
  import { contentsSection } from './lib/actions/contentsSection';
  import Binder from './lib/components/binder/Binder.svelte';
  import Spine from './lib/components/binder/Spine.svelte';
  import HoverCard from './lib/components/codex/HoverCard.svelte';
  import { openCodexCreate } from './lib/components/codex/create';
  import SnapshotSheet from './lib/components/history/SnapshotSheet.svelte';
  import SearchPanel from './lib/components/search/SearchPanel.svelte';
  import { capabilities } from './lib/sync/capabilities.svelte';
  import { publishHooks } from './lib/publish/hooks';
  import { mobile } from './lib/mobile/hooks.svelte';
  import Titlebar from './lib/components/titlebar/Titlebar.svelte';
  import ConfirmSheet from './lib/components/ui/ConfirmSheet.svelte';
  import IconSprite from './lib/components/ui/IconSprite.svelte';
  import Toasts from './lib/components/ui/Toasts.svelte';
  import DraftingHost from './lib/components/write/DraftingHost.svelte';
  import FuriganaPopoverHost from './lib/components/write/FuriganaPopoverHost.svelte';
  import SceneOpsModalsHost from './lib/components/write/SceneOpsModalsHost.svelte';
  import EditorialModalsHost from './lib/components/editorial/EditorialModalsHost.svelte';
  import SeriesModalHost from './lib/components/series/SeriesModalHost.svelte';
  import { editorView } from './lib/editor/codemirror';
  import { isImeKey } from './lib/editor/ime';
  import { imageDocId, setImageHost } from './lib/editor/extensions/images';
  import { applyEditorMode, editorExtensions, editorMode, refreshImageViews } from './lib/editor/setup';
  import { getLocale, t } from './lib/i18n';
  import { assets } from './lib/stores/assets.svelte';
  import { connectBackend } from './lib/stores/backend';
  import { binder } from './lib/stores/binder.svelte';
  import { editorialModals } from './lib/stores/editorialModals.svelte';
  import { editorSession } from './lib/stores/editorSession.svelte';
  import { board } from './lib/stores/board.svelte';
  import { codex } from './lib/stores/codex.svelte';
  import { collections } from './lib/stores/collections.svelte';
  import { cuttings } from './lib/stores/cuttings.svelte';
  import { deskDock } from './lib/stores/deskDock.svelte';
  import { project } from './lib/stores/project.svelte';
  import { besideRoom } from './lib/stores/media.svelte';
  import { packs } from './lib/stores/packs.svelte';
  import { conflicts } from './lib/stores/conflicts.svelte';
  import { history } from './lib/stores/history.svelte';
  import { clip } from './lib/stores/research.svelte';
  import { revision } from './lib/stores/revision.svelte';
  import { sceneOps } from './lib/stores/sceneOps.svelte';
  import { search } from './lib/stores/search.svelte';
  import { series } from './lib/stores/series.svelte';
  import { settings } from './lib/stores/settings.svelte';
  import { themes } from './lib/stores/themes.svelte';
  import { dismissNarrowContents, dispatchRoom, giveKeysToActiveView, handleEscapeKey, handleQuestionHelp, handleSceneFindShortcut, hasNonSettingsModal, leaveCodexEntry, leaveSearchForNav, openSceneFind, rememberActiveScene, resetLastScene, syncRoomSubs, syncSearchDrawerVisibility, toggleContentsShortcut } from './lib/app/navigation';
  import { matchGlobalShortcut, type GlobalShortcut } from './lib/app/shortcuts';
  import { createSwitcherController, dispatchSwitcherCommand, recordRecentActive, recordRecentResearch } from './lib/app/switcherActions';
  import type { SwitcherCommandId } from './lib/app/quickSwitcher';
  import type { Room } from './lib/stores/spine';
  import { ui, type SettingsPage, type TabView } from './lib/stores/ui.svelte';
  import Corkboard from './views/Corkboard.svelte';
  import Outliner from './views/Outliner.svelte';
  import Welcome from './views/Welcome.svelte';
  import Write from './views/Write.svelte';

  function lazy<T>(importer: () => Promise<T>, onError?: (err: unknown) => void): () => Promise<T> {
    let cached: Promise<T> | null = null;
    return () =>
      (cached ??= importer().catch((e) => {
        cached = null;
        onError?.(e);
        throw e;
      }));
  }

  function activeOpener(): HTMLElement | null {
    const el = document.activeElement;
    return el instanceof HTMLElement && el !== document.body ? el : null;
  }

  function restoreOpener(opener: HTMLElement | null) {
    if (opener?.isConnected) opener.focus();
    else giveKeysToView();
  }

  function failSheet(reset: () => void, opener: HTMLElement | null, err: unknown) {
    reset();
    ui.report(err);
    restoreOpener(opener);
  }

  let compileShown = $state(false);
  let compileOpener = $state.raw<HTMLElement | null>(null);
  let publishShown = $state(false);
  let publishOpener = $state.raw<HTMLElement | null>(null);
  let reportShown = $state(false);
  let settingsShown = $state(false);
  let smartShown = $state(false);
  let smartOpener = $state.raw<HTMLElement | null>(null);
  let templateShown = $state(false);
  let templateOpener = $state.raw<HTMLElement | null>(null);
  let importShown = $state(false);
  let importOpener = $state.raw<HTMLElement | null>(null);
  let clipShown = $state(false);
  let clipOpener = $state.raw<HTMLElement | null>(null);
  let revisionCompareShown = $state(false);
  let switcherShown = $state(false);
  const switcherCtrl = createSwitcherController(restoreOpener);

  const DEBUG = import.meta.env.DEV || import.meta.env.TAURI_ENV_DEBUG === 'true';
  const loadPerf = lazy(() => import('./lib/components/ui/PerfOverlay.svelte'));
  const loadResearch = lazy(() => import('./views/Research.svelte'));
  const loadPlot = lazy(() => import('./views/Plot.svelte'));
  const loadHistory = lazy(() => import('./views/History.svelte'));
  const loadPlan = lazy(() => import('./views/Plan.svelte'));
  const loadTimeline = lazy(() => import('./views/Timeline.svelte'));
  const loadFamily = lazy(() => import('./lib/components/family/FamilyPanel.svelte'));
  const loadKindSheet = lazy(() => import('./lib/components/codex/CodexKindSheet.svelte'));
  const loadNames = lazy(() => import('./views/Names.svelte'));
  const loadCodex = lazy(() => import('./views/Codex.svelte'));
  const loadCompile = lazy(
    () => import('./lib/components/compile/CompileSheet.svelte'),
    (e) => failSheet(() => { compileShown = false; ui.compileOpen = false; compileOpener = null; editorialModals.clearQueuedBookStudio(); }, compileOpener, e),
  );
  const loadPublish = lazy(
    () => import('./lib/publish/components/PublishSheet.svelte'),
    (e) => failSheet(() => { publishShown = false; ui.publishOpen = false; publishOpener = null; }, publishOpener, e),
  );
  const loadReport = lazy(
    () => import('./lib/components/report/ReportSheet.svelte'),
    (e) => failSheet(() => { reportShown = false; ui.reportOpen = false; }, null, e),
  );
  const loadSettings = lazy(
    () => import('./lib/components/settings/SettingsSheet.svelte'),
    (e) => {
      settingsShown = false;
      ui.report(e);
      void closeSettings();
    },
  );
  const loadSmartEditor = lazy(
    () => import('./lib/components/collections/SmartEditor.svelte'),
    (e) => failSheet(() => { smartShown = false; collections.editing = null; smartOpener = null; }, smartOpener, e),
  );
  const loadTemplatePicker = lazy(
    () => import('./lib/components/templates/TemplatePicker.svelte'),
    (e) => failSheet(() => { templateShown = false; ui.templatePicker = null; templateOpener = null; }, templateOpener, e),
  );
  const loadImport = lazy(
    () => import('./lib/components/import/ImportSheet.svelte'),
    (e) => failSheet(() => { importShown = false; ui.importOpen = false; importOpener = null; }, importOpener, e),
  );
  const loadClip = lazy(
    () => import('./lib/components/research/ClipSheet.svelte'),
    (e) => failSheet(() => { clipShown = false; clip.close(); clipOpener = null; }, clipOpener, e),
  );
  const loadRevisionCompare = lazy(
    () => import('./lib/components/revision/RevisionCompareSheet.svelte'),
    (e) => failSheet(() => { revisionCompareShown = false; revision.closeCompare(); }, null, e),
  );
  const loadThesaurus = lazy(() => import('./lib/components/writing/ThesaurusPopover.svelte'));
  const loadGrammar = lazy(() => import('./lib/components/writing/GrammarPopover.svelte'));
  const loadQuickSwitcher = lazy(
    () => import('./lib/components/ui/QuickSwitcher.svelte'),
    (e) => failSheet(() => { switcherShown = false; ui.closeSwitcher(); switcherCtrl.clearOpener(); }, switcherCtrl.getOpener(), e),
  );

  $effect.pre(() => {
    if (ui.compileOpen) compileShown = true;
    if (ui.publishOpen) {
      if (!publishShown) publishOpener = activeOpener();
      publishShown = true;
    } else publishOpener = null;
    if (ui.reportOpen) reportShown = true;
    if (ui.settingsOpen) settingsShown = true;
    if (collections.editing) {
      if (!smartShown) smartOpener = activeOpener();
      smartShown = true;
    } else smartOpener = null;
    if (ui.templatePicker) {
      if (!templateShown) templateOpener = activeOpener();
      templateShown = true;
    } else templateOpener = null;
    if (ui.importOpen) {
      if (!importShown) importOpener = activeOpener();
      importShown = true;
    } else importOpener = null;
    if (clip.open) {
      if (!clipShown) clipOpener = activeOpener();
      clipShown = true;
    } else clipOpener = null;
    if (revision.compare) revisionCompareShown = true;
    if (ui.switcherOpen) switcherShown = true;
  });

  $effect(() => {
    recordRecentActive(editorSession.activeId);
  });
  $effect(() => {
    if (ui.view === 'research') recordRecentResearch();
  });
  const FOCUS_MS = 450;

  editorSession.configure((id) => [
    editorExtensions({ lang: project.info?.lang ?? 'en', keys: [{ key: 'Mod-Shift-e', run: openCodexCreate }] }),
    imageDocId.of(id),
  ]);
  setImageHost({
    pathOf: (id) => untrack(() => (id ? (binder.find(id)?.node.path ?? codex.find(id)?.path ?? null) : null)),
    asset: (path) => untrack(() => assets.get(path)),
    src: (path) => convertFileSrc(path, 'kalem-asset'),
    version: () => untrack(() => assets.version),
  });
  codex.setHover((entryId, target, close) => {
    const card = mount(HoverCard, { target, props: { entryId, onclose: close } });
    return () => void unmount(card);
  });

  editorMode.isComic = (id) =>
    untrack(() => Boolean(id && binder.find(id)?.node.doc_type === 'comic'));

  const narrowContents = $derived(!mobile.isCompact && !besideRoom.matches);
  const contentsOpen = $derived(!!project.info && (narrowContents ? ui.narrowContentsOpen : settings.contentsOpen));
  const focus = $derived(ui.focus && !!project.info);
  const activeDocType = $derived(
    editorSession.activeId ? (binder.find(editorSession.activeId)?.node.doc_type ?? null) : null,
  );
  let settling = $state(false);
  let settleTimer: ReturnType<typeof setTimeout> | undefined;
  let settingsOpener: HTMLElement | null = null;

  $effect(() => {
    editorMode.theme = settings.effectiveTheme;
    editorMode.focus = focus;
    editorMode.locale = getLocale();
    void editorSession.activeId;
    void activeDocType;
    const view = editorView();
    if (view) applyEditorMode(view);
  });

  $effect(() => {
    void assets.version;
    void binder.tree;
    void codex.entries;
    untrack(refreshImageViews);
  });

  function onWindowDrag(e: DragEvent) {
    if (!e.dataTransfer || ![...e.dataTransfer.types].includes('Files')) return;
    if ((e.target as Element | null)?.closest?.('[data-research-drop], [data-codex-drop], [data-storyboard-drop], [data-compile-drop]')) return;
    const inEditor = (e.target as Element | null)?.closest?.('.cm-editor');
    if (e.type === 'drop' || !inEditor) e.preventDefault();
    if (!inEditor && e.type === 'dragover') e.dataTransfer.dropEffect = 'none';
  }

  $effect(() => {
    if (!project.info && ui.focus) ui.setFocus(false);
  });

  const publishProjectId = $derived(project.info?.id ?? null);
  $effect(() => {
    void publishProjectId;
    publishHooks.refresh();
  });

  const nonSettingsModal = () => hasNonSettingsModal();
  const modal = () => ui.settingsOpen || nonSettingsModal();

  $effect(() => {
    void project.session;
    resetLastScene();
    ui.narrowContentsOpen = false;
    editorialModals.closeAll();
  });
  $effect(() => {
    if (!narrowContents && ui.narrowContentsOpen) ui.narrowContentsOpen = false;
  });
  $effect(() => syncSearchDrawerVisibility(contentsOpen));
  $effect(() => {
    if (binder.tree) sceneOps.onTreeChanged(binder.tree);
  });
  $effect(() => {
    rememberActiveScene(project.info?.id ?? null);
    syncRoomSubs();
  });
  $effect(() => {
    if (ui.view !== 'write') untrack(() => deskDock.closeChapterFlowIfOpen());
  });

  async function showView(view: TabView) {
    if (!project.info || modal() || ui.focus) return;
    await leaveSearchForNav(async () => {
      if (narrowContents) ui.closeNarrowContents();
      if (mobile.notYetView) mobile.closeNotYet();
      if (view !== 'write') deskDock.closeChapterFlowIfOpen();
      if (ui.view !== view) editorSession.cancelHeldInput();
      if (view === 'plot') {
        ui.plotSub = 'plot';
        ui.view = 'plot';
        ui.plotShowSeq++;
        return;
      }
      if (view === 'history') {
        ui.view = 'history';
        return;
      }
      if (view !== 'write') return board.show(view);
      if (await leaveCodexEntry()) {
        await tick();
        editorSession.focus();
        return;
      }
      if (ui.view === 'write') return;
      ui.view = 'write';
      await tick();
      editorSession.focus();
    }, giveKeysToView);
  }

  function openRoom(room: Room) {
    if (!project.info || modal() || ui.focus) return;
    void leaveSearchForNav(() => {
      if (narrowContents) ui.closeNarrowContents();
      if (mobile.notYetView) mobile.closeNotYet();
      return dispatchRoom(room, { showView, openTimeline });
    }, giveKeysToView);
  }

  async function setFocus(on: boolean) {
    if (on === ui.focus || (on && !project.info) || modal()) return;
    if (on && narrowContents) ui.closeNarrowContents();
    if (on && mobile.notYetView) mobile.closeNotYet();
    if (on && ui.view !== 'write') ui.view = 'write';
    ui.setFocus(on);
    settling = true;
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => (settling = false), FOCUS_MS);
    await tick();
    editorSession.focus();
    const view = editorView();
    if (view && editorSession.activeId) {
      requestAnimationFrame(() => view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main.head, { y: 'center' }) }));
    }
  }

  function confirmReturn() {
    if (editorSession.activeId) return editorSession.focus();
    const trash = document.querySelector<HTMLElement>('[data-testid="binder-trash"]');
    (trash?.querySelector<HTMLElement>('[data-testid="binder-trash-menu"]') ?? trash)?.focus();
  }

  let roomRetry = $state(0);

  function retryRoom(): void {
    roomRetry += 1;
  }

  function openSnapshot() {
    if (!project.info || modal()) return;
    ui.snapshotOpen = true;
  }

  function openTimeline() {
    if (!project.info || modal() || ui.focus) return;
    void leaveSearchForNav(() => {
      if (narrowContents) ui.closeNarrowContents();
      if (mobile.notYetView) mobile.closeNotYet();
      if (ui.view !== 'timeline') editorSession.cancelHeldInput();
      ui.openTimeline();
    }, giveKeysToView);
  }

  function openSearch() {
    if (!project.info || modal() || ui.focus) return;
    if (mobile.isCompact) {
      const wasHidden = !mobile.contentsOpen || !search.open;
      mobile.openContents();
      search.show(wasHidden);
      return;
    }
    const wasHidden = !contentsOpen || !search.open;
    if (narrowContents) ui.narrowContentsOpen = true;
    else if (!settings.contentsOpen) settings.set('contentsOpen', true);
    search.show(wasHidden);
  }

  async function closeFamily() {
    const opener = ui.familyPanel?.opener;
    ui.familyPanel = null;
    await tick();
    if (opener?.isConnected) opener.focus();
    else giveKeysToView();
  }

  function openCompile() {
    if (mobile.active || !project.info || modal() || ui.focus) return editorialModals.clearQueuedBookStudio();
    compileOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    ui.compileOpen = true;
  }

  function openSettings(page?: SettingsPage) {
    if (nonSettingsModal()) return;
    if (ui.settingsOpen) return closeSettings();
    settingsOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (page) ui.settingsPage = page;
    ui.settingsOpen = true;
  }

  async function closeSettings(target?: HTMLElement) {
    ui.settingsOpen = false;
    await tick();
    if (target?.isConnected) target.focus();
    else if (settingsOpener?.isConnected) settingsOpener.focus();
    else if (ui.syncPill?.isConnected) ui.syncPill.focus();
    else document.querySelector<HTMLElement>('[data-testid="settings-open"]')?.focus();
    settingsOpener = null;
  }

  function showSettingsPage(page: SettingsPage) {
    if (nonSettingsModal()) return;
    if (!ui.settingsOpen) {
      const active = document.activeElement;
      settingsOpener = active instanceof HTMLElement && active !== document.body ? active : null;
    }
    ui.settingsPage = page;
    ui.settingsOpen = true;
  }

  function runShortcut(s: GlobalShortcut): void {
    if (s.kind === 'view') void showView(s.view);
    else if (s.kind === 'codex') openRoom('codex');
    else if (s.kind === 'help') showSettingsPage('help');
    else if (s.kind === 'snapshot') openSnapshot();
    else if (s.kind === 'search') openSearch();
    else if (s.kind === 'timeline') openTimeline();
    else if (s.kind === 'focus') void setFocus(!ui.focus);
    else if (s.kind === 'settings') openSettings();
    else if (s.kind === 'save') void editorSession.flushAll();
    else if (s.kind === 'perf') ui.perfOverlay = !ui.perfOverlay;
  }

  function runSwitcherCommand(id: SwitcherCommandId) {
    dispatchSwitcherCommand(id, { showView, openRoom, openTimeline, openSnapshot, openCompile, openSettings, setFocus, openSearch, openSceneFind, showSettingsPage, narrowContents: () => narrowContents, onlineHistoryAvailable: () => capabilities.sync && capabilities.onlineHistoryBound });
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isImeKey(e)) return;
    const s = matchGlobalShortcut(e, DEBUG);
    if (!s) return;
    if (s.kind === 'switcher') {
      e.preventDefault();
      if (!e.repeat) switcherCtrl.open(s.mode);
      return;
    }
    if (s.kind === 'help' && s.via === 'question') return handleQuestionHelp(e, nonSettingsModal(), () => showSettingsPage('help'));
    if (nonSettingsModal() && s.modalBlocked) return e.preventDefault();
    if (ui.settingsOpen && s.settingsBlocked) return e.preventDefault();
    if (s.kind === 'sceneFind' || s.kind === 'sceneFindNav') return handleSceneFindShortcut(e, s);
    if (s.kind === 'contents') return toggleContentsShortcut(e, { hasProject: !!project.info, narrowContents, contentsOpen, giveKeysToView });
    if (s.kind === 'escape') return handleEscapeKey(e, { narrowContents, closeSettings, closeSwitcher: () => switcherCtrl.close(true), exitFocus: () => setFocus(false), giveKeysToView });
    e.preventDefault();
    runShortcut(s);
  }

  const giveKeysToView = giveKeysToActiveView;

  function closeSearch() {
    const inside = document.querySelector('[data-testid="search-panel"]')?.contains(document.activeElement);
    search.hide();
    if (inside) giveKeysToView();
  }

  function focusConflictLanding(opened: boolean) {
    const target = opened ? document.querySelector<HTMLElement>('[data-testid="conflict-heading"]') : null;
    (
      target ??
      document.querySelector<HTMLElement>('[data-testid="conflict-list"] [tabindex="0"]') ??
      document.querySelector<HTMLElement>('[data-testid="history-tab-conflicts"]')
    )?.focus();
  }

  async function openConflictFromToast(id: string, instance?: string) {
    const session = project.session;
    const stillHere = () =>
      !!project.info &&
      project.session === session &&
      (instance === undefined || project.openContext?.instance === instance) &&
      !modal();
    if (!stillHere()) return;
    if (ui.focus) await setFocus(false);
    if (!stillHere()) return;
    history.tab = 'conflicts';
    if (instance !== undefined) conflicts.setFilter('all');
    await showView('history');
    if (instance !== undefined) await loadHistory();
    await conflicts.load();
    if (!stillHere()) return;
    const exists = conflicts.list.some((row) => row.id === id);
    const opened = exists && (await conflicts.open(id));
    if (instance === undefined || !stillHere()) return;
    if (!exists && conflicts.presentation) {
      conflicts.close();
      conflicts.notice = conflicts.presentation.gone;
    }
    await tick();
    if (!stillHere()) return;
    focusConflictLanding(opened);
  }

  onMount(() => {
    ui.modalOpen = modal;
    ui.requestFocus = setFocus;
    ui.focusView = () => {
      giveKeysToView();
      if (document.activeElement === document.body) {
        document.querySelector<HTMLElement>('[data-testid="welcome-open"], [data-testid="settings-open"]')?.focus();
      }
    };
    ui.openConflict = openConflictFromToast;
    ui.openSettings = showSettingsPage;
    ui.closeSwitcherWithFocus = () => switcherCtrl.close(true);
    void project.loadRecent();
    void series.refreshList();
    void themes.load();
    void packs.start();
    void update
      .start()
      .catch((e) => console.warn('[kalem] update start', e))
      .then(() => project.startup(settings.reopenLast && !update.reopenTried));
    let disconnect: (() => void) | undefined;
    let gone = false;
    connectBackend().then(
      (off) => (gone ? off() : (disconnect = off)),
      (e) => console.warn('[kalem] backend wiring failed', e),
    );
    return () => {
      gone = true;
      ui.closeSwitcherWithFocus = null;
      clearTimeout(settleTimer);
      disconnect?.();
    };
  });
</script>

<svelte:window
  {onkeydown}
  ondragover={onWindowDrag}
  ondrop={onWindowDrag}
  oncontextmenu={(e) => {
    const target = e.target;
    if (target instanceof HTMLTextAreaElement || (target instanceof HTMLElement && target.isContentEditable)) return;
    if (target instanceof HTMLInputElement && /^(text|search|password|email|tel|url|number)$/.test(target.type)) return;
    e.preventDefault();
  }}
/>

<IconSprite />
<div
  class="app"
  class:has-project={!!project.info}
  class:contents-open={contentsOpen && !narrowContents}
  class:narrow-contents={narrowContents}
  class:narrow-contents-open={narrowContents && contentsOpen}
  class:settling
  data-view={ui.view}
  data-focus={focus ? 'true' : 'false'}
  data-testid="app"
>
  {#if !mobile.isCompact}
    <Titlebar {closeSettings} onsettings={openSettings} onhelp={() => showSettingsPage('help')} onfocus={() => void setFocus(!ui.focus)} oncompile={openCompile} onswitcher={() => switcherCtrl.open('all')} />
  {/if}
  {#if capabilities.banner}
    <capabilities.banner inert={modal()} hidden={focus} />
  {/if}
  <div class="main">
    {#if project.info && !mobile.isCompact}
      <Spine
        inert={modal()}
        {contentsOpen}
        ontoggleContents={() => {
          if (!narrowContents) return settings.toggleContents();
          if (ui.narrowContentsOpen && search.open) return search.hide();
          if (!ui.narrowContentsOpen && search.open) search.hide();
          ui.narrowContentsOpen = !ui.narrowContentsOpen;
        }}
        onsearch={openSearch}
        onroom={(r) => {
          if (narrowContents) ui.closeNarrowContents();
          void openRoom(r);
        }}
      />
      {#if narrowContents && contentsOpen && !focus}
        <div class="drawer-scrim" role="presentation" data-testid="narrow-contents-scrim" onclick={() => dismissNarrowContents(giveKeysToView)}></div>
      {/if}
      <nav class="drawer" class:overlay={narrowContents} id="contents" aria-label={t('binder.contents')} data-testid="contents" data-chrome="contents" inert={!contentsOpen || focus || modal()}>
        <div class="drawer-in" class:away={search.open} inert={search.open} data-sortable-scroll use:contentsSection>
          <Binder
            onopen={() => {
              if (narrowContents && ui.narrowContentsOpen) {
                ui.closeNarrowContents();
                void tick().then(() => editorSession.focus());
                return;
              }
              editorSession.focus();
            }}
          />
        </div>
        <div class="drawer-in drawer-search" class:away={!search.open} inert={!search.open}>
          <SearchPanel
            onclose={closeSearch}
            onescape={() => {
              if (narrowContents && ui.narrowContentsOpen) {
                search.hide();
                void tick().then(() => document.querySelector<HTMLElement>('#contents [data-testid="binder-node"]')?.focus());
                return;
              }
              giveKeysToView();
            }}
          />
        </div>
      </nav>
    {/if}
    <main class="desk" data-page inert={ui.switcherOpen || ui.settingsOpen || ui.quoteCardOpen || editorialModals.anyOpen || deskDock.hasDeskModal() || (narrowContents && contentsOpen && !focus) || !!mobile.commentComposer || (!!mobile.notYetView && !focus) || (mobile.isCompact && (mobile.isModalMargin || mobile.contentsOpen || mobile.roomMenuOpen || !!mobile.codexCard || cuttings.active))}>
      <Write visible={ui.view === 'write'} onExitFocus={() => void setFocus(false)} />
      {#if ui.view === 'corkboard' && project.info}
        <Corkboard />
      {/if}
      {#if ui.view === 'outliner' && project.info}
        <Outliner />
      {/if}
      {#key roomRetry}
        {#if ui.view === 'history' && project.info}
          {#await loadHistory() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
        {#if ui.view === 'codex' && project.info}
          {#await loadCodex() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
        {#if ui.view === 'names' && project.info}
          {#await loadNames() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
        {#if ui.view === 'plot' && project.info}
          {#await loadPlot() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
        {#if ui.view === 'timeline' && project.info}
          {#await loadTimeline() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
        {#if ui.view === 'plan' && project.info}
          {#await loadPlan() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
        {#if ui.view === 'research' && project.info}
          {#await loadResearch() then mod}
            <mod.default />
          {:catch}
            {@render roomError()}
          {/await}
        {/if}
      {/key}
      {#snippet roomError()}
        <div class="room-fail" role="alert" data-testid="room-load-error">
          <p>{t('room.loadFailed')}</p>
          <button type="button" class="btn-action" data-testid="room-load-retry" onclick={retryRoom}>{t('room.retry')}</button>
        </div>
      {/snippet}
      {#if ui.view === 'welcome' && (!project.starting || project.startShown)}
        <Welcome />
      {/if}
    </main>
  </div>
  <Toasts />
  {#if mobile.Shell}
    {@const MobileShell = mobile.Shell}
    <MobileShell
      syncPill={capabilities.pill}
      onsettings={(page) => openSettings(page)}
      onfocus={() => void setFocus(!ui.focus)}
      onroom={(r) => openRoom(r)}
      oncloseSearch={closeSearch}
      onescapeSearch={giveKeysToView}
    />
  {/if}
  <p class="visually-hidden" role="status" data-testid="show-announce">{ui.showMessage}</p>
  {#if DEBUG && ui.perfOverlay}
    {#await loadPerf() then mod}
      <mod.default />
    {/await}
  {/if}
</div>
{#if settingsShown}
  {#await loadSettings() then mod}
    <mod.default open={ui.settingsOpen} onclose={() => void closeSettings()} />
  {:catch}{/await}
{/if}
<SnapshotSheet />
{#if reportShown}
  {#await loadReport() then mod}
    <mod.default />
  {:catch}{/await}
{/if}
{#if switcherShown && project.info}
  {#await loadQuickSwitcher() then mod}
    <mod.default
      open={ui.switcherOpen}
      mode={ui.switcherMode}
      onlineHistoryAvailable={capabilities.sync && capabilities.onlineHistoryBound}
      onclose={switcherCtrl.close}
      onruncommand={runSwitcherCommand}
      onexitfocus={() => setFocus(false)}
      {giveKeysToView}
    />
  {:catch}{/await}
{/if}
{#if compileShown}
  {#await loadCompile() then mod}
    <mod.default open={ui.compileOpen} opener={compileOpener} onclose={() => { ui.compileOpen = false; compileOpener = null; }} />
  {:catch}{/await}
{/if}
<EditorialModalsHost onrestore={restoreOpener} />
<SceneOpsModalsHost />
<FuriganaPopoverHost />
<SeriesModalHost />
{#if publishShown}
  {#await loadPublish() then mod}
    <mod.default open={ui.publishOpen} opener={publishOpener} onclose={() => { ui.publishOpen = false; publishOpener = null; }} />
  {:catch}{/await}
{/if}
<DraftingHost inert={modal()} onrestore={restoreOpener} />
{#if smartShown}
  {#await loadSmartEditor() then mod}
    <mod.default opener={smartOpener} />
  {:catch}{/await}
{/if}
{#if templateShown}
  {#await loadTemplatePicker() then mod}
    <mod.default opener={templateOpener} />
  {:catch}{/await}
{/if}
{#if importShown}
  {#await loadImport() then mod}
    <mod.default open={ui.importOpen} opener={importOpener} onclose={() => (ui.importOpen = false)} />
  {:catch}{/await}
{/if}
{#if clipShown}
  {#await loadClip() then mod}
    <mod.default opener={clipOpener} />
  {:catch}{/await}
{/if}
{#if revisionCompareShown}
  {#await loadRevisionCompare() then mod}
    <mod.default />
  {:catch}{/await}
{/if}
{#if ui.familyPanel && project.info}
  {#await loadFamily() then mod}
    <mod.default request={ui.familyPanel} onclose={closeFamily} />
  {/await}
{/if}
{#if ui.codexKindSheet && project.info}
  {#await loadKindSheet() then mod}
    <mod.default request={ui.codexKindSheet} />
  {/await}
{/if}
{#if ui.confirm}
  <ConfirmSheet request={ui.confirm} onclose={() => (ui.confirm = null)} onreturn={confirmReturn} />
{/if}
{#if ui.thesaurusPopover}
  {#await loadThesaurus() then mod}
    <mod.default />
  {/await}
{/if}
{#if ui.grammarPopover}
  {#await loadGrammar() then mod}
    <mod.default />
  {/await}
{/if}

<style>
  .app {
    display: grid;
    grid-template-rows: var(--titlebar-h) 1fr;
    height: 100vh;
    width: 100vw;
    transition: grid-template-rows 0.45s var(--ease);
  }
  .app:has(> :global([data-testid='sync-banner'])) {
    grid-template-rows: var(--titlebar-h) auto 1fr;
  }
  .main {
    --drawer-w: 0px;
    display: grid;
    grid-template-columns: 0 0 1fr;
    min-height: 0;
    transition: grid-template-columns 0.45s var(--ease);
  }
  .has-project .main {
    grid-template-columns: var(--spine-w) var(--drawer-w) 1fr;
    padding-right: var(--aside-w, 0px);
    transition:
      grid-template-columns 0.45s var(--ease),
      padding-right 0.24s var(--ease);
  }
  .contents-open .main {
    --drawer-w: var(--sheet-w);
  }
  .drawer {
    overflow: clip;
    background: var(--bg-drawer);
    border-right: 1px solid var(--line-soft);
    min-height: 0;
    position: relative;
    z-index: 2;
    box-shadow: 12px 0 32px -24px var(--shadow);
  }
  .app:not(.contents-open):not(.narrow-contents-open) .drawer {
    border-right-color: transparent;
  }
  .drawer-scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 var(--spine-w);
    z-index: 19;
    background: color-mix(in srgb, var(--bg) 45%, transparent);
  }
  .drawer.overlay {
    position: fixed;
    top: var(--titlebar-h);
    bottom: 0;
    left: var(--spine-w);
    width: min(var(--sheet-w), calc(100vw - var(--spine-w)));
    z-index: 20;
    transform: translateX(-100%);
    visibility: hidden;
    transition:
      transform 0.22s var(--ease),
      visibility 0s 0.22s;
  }
  .narrow-contents-open .drawer.overlay {
    transform: translateX(0);
    visibility: visible;
    transition:
      transform 0.22s var(--ease),
      visibility 0s;
  }
  .drawer.overlay .drawer-in {
    width: 100%;
  }
  .drawer-in {
    width: var(--sheet-w);
    height: 100%;
    overflow-y: auto;
    padding: 12px 10px 24px 12px;
    scrollbar-width: none;
  }
  .drawer-in::-webkit-scrollbar {
    display: none;
  }
  .drawer-in {
    transition:
      opacity 0.2s var(--ease),
      visibility 0s;
  }
  .drawer-search {
    position: absolute;
    inset: 0;
    padding-top: 10px;
  }
  .drawer-in.away {
    opacity: 0;
    visibility: hidden;
    transition:
      opacity 0.2s var(--ease),
      visibility 0s 0.2s;
  }
  .desk {
    grid-column: 3;
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .room-fail {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    padding: 24px;
    color: var(--ink-2);
    font-size: 14px;
  }
  .room-fail p {
    margin: 0;
  }

  .app[data-focus='true'] {
    grid-template-rows: 0 1fr;
  }
  .app[data-focus='true'] .main {
    grid-template-columns: 0 0 1fr;
  }
  .app[data-focus='true'] .drawer {
    visibility: hidden;
    transition: visibility 0s 0.45s;
  }

  @media (max-width: 520px) {
    :global(html:not([data-platform='android']):not([data-platform='ios'])) :global(.write .sheet) {
      width: min(100% - 6px, var(--text-w));
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .app,
    .main,
    .drawer.overlay,
    .narrow-contents-open .drawer.overlay,
    .drawer-in,
    .drawer-in.away {
      transition: none;
    }
    .app[data-focus='true'] .drawer {
      transition: none;
    }
  }
</style>
