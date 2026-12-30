<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import { hasAppModal } from '../app/navigation';
  import { editorView } from '../editor/codemirror';
  import { bubbleGroups, formatItems } from '../editor/formatItems';
  import { onViewUpdate } from '../editor/viewUpdates';
  import { chapterFlow } from '../stores/chapterFlow.svelte';
  import { codex } from '../stores/codex.svelte';
  import { cuttings } from '../stores/cuttings.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { project } from '../stores/project.svelte';
  import { activeRoom, type Room } from '../stores/spine';
  import { stats } from '../stores/stats.svelte';
  import { timeline } from '../stores/timeline.svelte';
  import { ui } from '../stores/ui.svelte';
  import {
    canEditorRedo,
    canEditorUndo,
    isEditorProseFocused,
    runEditorRedo,
    runEditorUndo,
  } from './editorHistory';
  import { mobile } from './hooks.svelte';
  import MobileFormatBar from './MobileFormatBar.svelte';
  import MobileLandscapeRail from './MobileLandscapeRail.svelte';
  import MobilePortraitBar from './MobilePortraitBar.svelte';
  import MobileReanchorBar from './MobileReanchorBar.svelte';
  import { observeDuoRail } from './spineFormat';

  let {
    syncPill = null,
    onfocus,
    onroom,
  }: {
    syncPill?: Component | null;
    onfocus: () => void;
    onroom: (room: Room) => void;
  } = $props();

  const progressPct = $derived(Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)));
  const turned = $derived(
    mobile.hasSelection &&
      ui.view === 'write' &&
      !mobile.contentsOpen &&
      !mobile.marginOpen &&
      !mobile.roomMenuOpen &&
      !mobile.commentComposer &&
      !mobile.codexCard &&
      !cuttings.active &&
      !chapterFlow.open,
  );
  const isLand = $derived(mobile.form === 'phone-land');
  const isTablet = $derived(mobile.form === 'tablet');
  const codexDesk = $derived(ui.view === 'write' && codex.isEntry(editorSession.activeId));
  const room = $derived(activeRoom({ view: ui.view, codexDesk }));
  const marginDisabled = $derived(ui.view === 'write' && !editorSession.activeId);
  const timelineDetailOnly = $derived(
    mobile.form === 'phone' && ui.view === 'timeline' && ui.timelineSheet && !timeline.sheet && ui.viewModalCount === 1,
  );
  const otherAppModal = $derived(ui.settingsOpen || hasAppModal());
  const viewModalInert = $derived(ui.hasViewModal && !(timelineDetailOnly && !isLand));
  const spineInert = $derived(
    otherAppModal ||
      viewModalInert ||
      !!mobile.commentComposer ||
      !!mobile.codexCard ||
      mobile.roomMenuOpen ||
      mobile.contentsOpen ||
      mobile.isModalMargin ||
      cuttings.active,
  );
  const sheetOpen = $derived(mobile.contentsOpen || mobile.isModalMargin || mobile.roomMenuOpen);
  const reanchoringDraft = $derived(mobile.getDraftById(mobile.reanchoringDraftId));
  let duoRail = $state(false);
  let duoRailTop = $state(174);
  const duoKbBar = $derived(duoRail && mobile.form === 'phone' && mobile.kbOpen);
  const duoKbTight = $derived(duoKbBar && mobile.viewportHeight > 0 && mobile.viewportHeight - mobile.kbPx - (duoRailTop + 6) < 156);
  let formatTick = $state(0);
  let historyTick = $state(0);
  let editorFocused = $state(false);

  const historyRev = $derived(editorSession.docRev + historyTick);
  const canUndo = $derived(ui.view === 'write' && canEditorUndo(historyRev));
  const canRedo = $derived(ui.view === 'write' && canEditorRedo(historyRev));
  const typingProse = $derived(ui.view === 'write' && mobile.kbOpen && editorFocused && !turned);

  function syncEditorFocus(): void {
    editorFocused = ui.view === 'write' && isEditorProseFocused();
  }

  $effect(() => {
    void [ui.view, editorSession.activeId, mobile.kbOpen];
    syncEditorFocus();
  });

  $effect(() => {
    if (!turned && mobile.formatMoreOpen) {
      mobile.formatMoreOpen = false;
    }
  });

  onMount(() => {
    let alive = true;
    let focusQueued = false;
    let historyQueued = false;
    let compositionTimer: ReturnType<typeof setTimeout> | null = null;
    let boundEditContext: EventTarget | null = null;
    let wasComposing = false;
    const scheduleEditorFocus = () => {
      if (focusQueued) return;
      focusQueued = true;
      queueMicrotask(() => {
        focusQueued = false;
        if (alive) syncEditorFocus();
      });
    };
    const scheduleHistoryRefresh = () => {
      if (!historyQueued) {
        historyQueued = true;
        queueMicrotask(() => {
          historyQueued = false;
          if (alive) historyTick += 1;
        });
      }
      if (compositionTimer) clearTimeout(compositionTimer);
      compositionTimer = setTimeout(() => {
        compositionTimer = null;
        if (alive) historyTick += 1;
      }, 60);
    };
    const syncEditContext = () => {
      const view = editorView() as
        | (ReturnType<typeof editorView> & {
            observer?: { editContext?: { editContext?: EventTarget | null } | null };
          })
        | null;
      const ec =
        (view?.contentDOM as (HTMLElement & { editContext?: EventTarget | null }) | undefined)?.editContext ??
        view?.observer?.editContext?.editContext ??
        null;
      if (ec === boundEditContext) return;
      if (boundEditContext) {
        boundEditContext.removeEventListener('compositionstart', scheduleHistoryRefresh);
        boundEditContext.removeEventListener('compositionend', scheduleHistoryRefresh);
      }
      boundEditContext = ec;
      if (boundEditContext) {
        boundEditContext.addEventListener('compositionstart', scheduleHistoryRefresh);
        boundEditContext.addEventListener('compositionend', scheduleHistoryRefresh);
      }
    };
    const offDuo = observeDuoRail((on, top) => {
      duoRail = on;
      duoRailTop = top;
    });
    const offView = onViewUpdate((u) => {
      syncEditContext();
      if (turned && (u.docChanged || u.selectionSet)) formatTick += 1;
      const composing = u.view.composing;
      if (u.docChanged || u.selectionSet || composing !== wasComposing) {
        wasComposing = composing;
        historyTick += 1;
      }
      scheduleEditorFocus();
    });
    document.addEventListener('focusin', scheduleEditorFocus, true);
    document.addEventListener('focusout', scheduleEditorFocus, true);
    document.addEventListener('compositionstart', scheduleHistoryRefresh, false);
    document.addEventListener('compositionend', scheduleHistoryRefresh, false);
    syncEditContext();
    syncEditorFocus();
    return () => {
      alive = false;
      if (compositionTimer) clearTimeout(compositionTimer);
      if (boundEditContext) {
        boundEditContext.removeEventListener('compositionstart', scheduleHistoryRefresh);
        boundEditContext.removeEventListener('compositionend', scheduleHistoryRefresh);
        boundEditContext = null;
      }
      offDuo();
      offView();
      document.removeEventListener('focusin', scheduleEditorFocus, true);
      document.removeEventListener('focusout', scheduleEditorFocus, true);
      document.removeEventListener('compositionstart', scheduleHistoryRefresh, false);
      document.removeEventListener('compositionend', scheduleHistoryRefresh, false);
    };
  });

  function handleUndo(): void {
    runEditorUndo(() => {
      historyTick += 1;
      formatTick += 1;
    });
  }

  function handleRedo(): void {
    runEditorRedo(() => {
      historyTick += 1;
      formatTick += 1;
    });
  }

  const allItems = $derived(turned ? bubbleGroups().flat().filter((item) => item.group !== 'extension') : []);
  const thesaurusItem = $derived(turned ? formatItems().find((item) => item.id === 'thesaurus') : undefined);
  const extraOverflowItems = $derived.by(() => {
    void formatTick;
    if (!turned) return [];
    const view = editorView();
    if (!view) return [];
    const wanted = ['furigana', 'move-to-cuttings', 'copy-to-cuttings', 'quote-card'];
    return wanted
      .map((id) => formatItems().find((i) => i.id === id))
      .filter((item): item is NonNullable<typeof item> => Boolean(item && (!item.enabled || item.enabled(view.state) === true)));
  });
  const landItems = $derived([
    ...allItems,
    ...(thesaurusItem ? [thesaurusItem] : []),
    ...extraOverflowItems,
  ]);

  function toggleMargin(): void {
    if (marginDisabled) return;
    if (ui.view === 'timeline') {
      if (ui.hasViewModal && !timelineDetailOnly) return;
      ui.timelineSheet = !ui.timelineSheet;
      return;
    }
    if (ui.hasViewModal) return;
    if (mobile.marginOpen) mobile.closeMargin();
    else mobile.openMargin();
  }
</script>

{#if project.info}
  {#if reanchoringDraft && ui.view === 'write' && !mobile.commentComposer && !mobile.contentsOpen && !mobile.marginOpen && !mobile.roomMenuOpen && !mobile.codexCard}
    <MobileReanchorBar
      kind={reanchoringDraft.kind}
      {isLand}
      {isTablet}
      {spineInert}
      oncancel={() => (mobile.reanchoringDraftId = null)}
    />
  {/if}
  {#if isLand}
    <MobileLandscapeRail
      {syncPill}
      {room}
      {spineInert}
      {sheetOpen}
      {turned}
      {landItems}
      {formatTick}
      {progressPct}
      {marginDisabled}
      {typingProse}
      {canUndo}
      {canRedo}
      onundo={handleUndo}
      onredo={handleRedo}
      {onfocus}
      {onroom}
      ontoggleMargin={toggleMargin}
      ontick={() => (formatTick += 1)}
    />
  {:else if turned}
    <MobileFormatBar
      {allItems}
      {thesaurusItem}
      {extraOverflowItems}
      {formatTick}
      {spineInert}
      {canUndo}
      {canRedo}
      onundo={handleUndo}
      onredo={handleRedo}
      ontick={() => (formatTick += 1)}
    />
  {:else}
    <MobilePortraitBar
      {syncPill}
      {room}
      {isTablet}
      {spineInert}
      {sheetOpen}
      {timelineDetailOnly}
      {duoKbBar}
      {duoKbTight}
      {progressPct}
      {marginDisabled}
      {typingProse}
      {editorFocused}
      {canUndo}
      {canRedo}
      onundo={handleUndo}
      onredo={handleRedo}
      {onfocus}
      {onroom}
      ontoggleMargin={toggleMargin}
    />
  {/if}
{/if}
