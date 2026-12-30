<script lang="ts">
  import { closeHoverTooltips } from '@codemirror/view';
  import { onMount, untrack, type Component } from 'svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { editorView } from '../editor/codemirror';
  import { setMobileNotesExtension } from '../editor/setup';
  import { onViewUpdate } from '../editor/viewUpdates';
  import { t } from '../i18n';
  import { collections } from '../stores/collections.svelte';
  import { chapterFlow } from '../stores/chapterFlow.svelte';
  import { conflicts } from '../stores/conflicts.svelte';
  import { craftLenses } from '../stores/craftLenses.svelte';
  import { cuttings } from '../stores/cuttings.svelte';
  import { deskDock } from '../stores/deskDock.svelte';
  import { editorialModals } from '../stores/editorialModals.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { history } from '../stores/history.svelte';
  import { plot } from '../stores/plot.svelte';
  import { project } from '../stores/project.svelte';
  import { clip } from '../stores/research.svelte';
  import { revision } from '../stores/revision.svelte';
  import { search } from '../stores/search.svelte';
  import { sceneFind } from '../stores/sceneFind.svelte';
  import { settings } from '../stores/settings.svelte';
  import type { Room } from '../stores/spine';
  import { ui, type SettingsPage } from '../stores/ui.svelte';
  import { createBackController, isBackLayerOpen } from './back';
  import { mobile } from './hooks.svelte';
  import {
    inlineNotesExtension,
    mobileCodexHighlightExtension,
    setHotCodexRange,
    toggleInlineSlip,
  } from './inlineNotes';
  import MobileCodexCard from './MobileCodexCard.svelte';
  import MobileCommentComposer from './MobileCommentComposer.svelte';
  import MobileContentsSheet from './MobileContentsSheet.svelte';
  import MobileMarginSheet from './MobileMarginSheet.svelte';
  import MobileNotYet from './MobileNotYet.svelte';
  import MobileRoomSheet from './MobileRoomSheet.svelte';
  import MobileSpine from './MobileSpine.svelte';

  let {
    syncPill,
    onsettings,
    onfocus,
    onroom,
    oncloseSearch,
    onescapeSearch,
  }: {
    syncPill: Component | null;
    onsettings: (page?: SettingsPage) => void;
    onfocus: () => void;
    onroom: (room: Room) => void;
    oncloseSearch: () => void;
    onescapeSearch: () => void;
  } = $props();

  const inlineExt = inlineNotesExtension();
  const codexHighlightExt = mobileCodexHighlightExtension();
  let menuTick = $state(0);
  let backCtrl: ReturnType<typeof createBackController> | null = null;

  $effect(() => {
    const wantInline = mobile.isCompact && settings.notesInline && !ui.focus;
    const exts = mobile.isCompact
      ? wantInline
        ? [codexHighlightExt, inlineExt]
        : [codexHighlightExt]
      : [];
    setMobileNotesExtension(exts);
  });

  $effect(() => {
    void [
      menuTick,
      ui.editorMenu,
      ui.linkPopover,
      ui.thesaurusPopover,
      ui.grammarPopover,
      ui.codexCreate,
      ui.confirm,
      ui.codexKindSheet,
      ui.familyPanel,
      ui.reportOpen,
      ui.compileOpen,
      ui.importOpen,
      ui.templatePicker,
      ui.snapshotOpen,
      collections.editing,
      clip.open,
      revision.compare,
      ui.viewModalCount,
      ui.timelineSheet,
      ui.settingsOpen,
      ui.focus,
      ui.view,
      ui.codexReturn,
      history.tab,
      history.selectedId,
      history.confirming,
      conflicts.selectedId,
      plot.armed,
      mobile.commentComposer,
      mobile.reanchoringDraftId,
      mobile.codexCard,
      mobile.roomMenuOpen,
      mobile.marginOpen,
      mobile.contentsOpen,
      mobile.notYetView,
      mobile.hasSelection,
      mobile.formatMoreOpen,
      mobile.isCompact,
      search.open,
      sceneFind.open,
      ui.lensPopoverOpen,
      craftLenses.active,
      ui.comicDialogClose,
      ui.comicReadExit,
      ui.comicScriptBack,
      editorialModals.webCopyOpen,
      editorialModals.docxReviewOpen,
      editorialModals.bookStudioOpen,
      cuttings.open,
      chapterFlow.open,
      deskDock.hasDeskModal(),
      deskDock.hasInDeskBack(),
    ];
    backCtrl?.sync(isBackLayerOpen());
  });

  $effect(() => {
    const pid = project.info?.id ?? null;
    untrack(() => {
      mobile.syncProjectDrafts(pid);
      if (!pid) mobile.closeLayers();
    });
  });

  $effect(() => {
    void editorSession.activeId;
    mobile.hasSelection = false;
    mobile.formatMoreOpen = false;
    mobile.reanchoringDraftId = null;
    mobile.closeCommentComposer();
  });

  $effect(() => {
    if (ui.view !== 'write') {
      mobile.hasSelection = false;
      mobile.formatMoreOpen = false;
      mobile.reanchoringDraftId = null;
    }
  });

  $effect(() => {
    if (!ui.settingsOpen) {
      mobile.settingsFromContents = false;
    }
  });

  $effect(() => {
    const root = document.documentElement;
    root.dataset.mobileContents = mobile.contentsOpen ? 'open' : 'closed';
    root.dataset.mobileRoom = mobile.roomMenuOpen ? 'open' : 'closed';
    root.dataset.mobileMargin = mobile.marginOpen ? 'open' : 'closed';
    root.dataset.mobileMarginDocked = mobile.marginDocked ? 'true' : 'false';
    root.dataset.mobileComposer = mobile.commentComposer ? 'open' : 'closed';
    root.dataset.mobileCodex = mobile.codexCard ? 'open' : 'closed';
  });

  $effect(() => {
    if (ui.focus) {
      mobile.reanchoringDraftId = null;
      if (mobile.isCompact) {
        requestAnimationFrame(() => editorView()?.focus());
      }
    }
  });

  $effect(() => {
    const card = mobile.codexCard;
    const view = editorView();
    if (!view || !view.dom.isConnected) return;
    if (card) {
      view.dispatch({ effects: closeHoverTooltips });
    }
    if (card && card.from !== undefined && card.to !== undefined && card.to > card.from) {
      setHotCodexRange(view, { from: card.from, to: card.to });
    } else {
      setHotCodexRange(view, null);
    }
  });

  function mentionRange(view: NonNullable<ReturnType<typeof editorView>>, el: HTMLElement): { from: number; to: number } | null {
    try {
      const from = view.posAtDOM(el, 0);
      const to = view.posAtDOM(el, el.childNodes.length);
      if (to > from) return { from, to };
    } catch {
      return null;
    }
    return null;
  }

  function observeMenus(onChange: () => void): () => void {
    let menuOpen = !!document.querySelector('[role="menu"]');
    const mo = new MutationObserver(() => {
      const next = !!document.querySelector('[role="menu"]');
      if (next !== menuOpen) {
        menuOpen = next;
        onChange();
      }
    });
    mo.observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ['role'] });
    return () => mo.disconnect();
  }

  function handleNoteMarkClick(view: NonNullable<ReturnType<typeof editorView>>, noteId: string) {
    if (!settings.notesInline) {
      mobile.openMargin(noteId);
      return;
    }
    if (document.activeElement instanceof HTMLElement && document.activeElement.closest('.cm-inline-slip')) {
      document.activeElement.blur();
    }
    toggleInlineSlip(view, noteId);
    if (view.hasFocus) view.contentDOM.blur();
  }

  function attachEditorGestures(): () => void {
    let pendingCodex: {
      pointerId: number;
      x: number;
      y: number;
      t: number;
      entryId: string;
      moved: boolean;
    } | null = null;
    let lastCodexGesture: { entryId: string; ok: boolean; at: number } | null = null;

    const handleCodexClick = (e: MouseEvent, view: NonNullable<ReturnType<typeof editorView>>, codexMark: HTMLElement) => {
      const entryId = codexMark.dataset.entryId;
      if (!entryId) return;
      const recent = lastCodexGesture && performance.now() - lastCodexGesture.at < 500 ? lastCodexGesture : null;
      lastCodexGesture = null;
      if (recent && !recent.ok) return;
      e.preventDefault();
      if (view.hasFocus) view.contentDOM.blur();
      const rect = codexMark.getBoundingClientRect();
      const range = mentionRange(view, codexMark);
      mobile.openCodexCard(entryId, rect.left + rect.width / 2, rect.bottom, range?.from, range?.to);
    };

    const onPointerDown = (e: PointerEvent) => {
      if (!mobile.isCompact || ui.focus) return;
      const target = e.target as Element | null;
      if (!target?.closest('.cm-content')) return;
      const view = editorView();
      if (!view || !view.state.selection.main.empty) return;
      const codexMark = target.closest<HTMLElement>('.cm-codex-mention');
      if (codexMark?.dataset.entryId) {
        pendingCodex = {
          pointerId: e.pointerId,
          x: e.clientX,
          y: e.clientY,
          t: performance.now(),
          entryId: codexMark.dataset.entryId,
          moved: false,
        };
        return;
      }
      const noteMark = target.closest<HTMLElement>('.cm-critic-highlight, .cm-critic-point, .cm-footnote-ref');
      if (noteMark?.dataset.noteId) {
        e.preventDefault();
        if (view.hasFocus) view.contentDOM.blur();
      }
    };

    const onPointerMove = (e: PointerEvent) => {
      if (!pendingCodex || e.pointerId !== pendingCodex.pointerId) return;
      if (Math.hypot(e.clientX - pendingCodex.x, e.clientY - pendingCodex.y) > 8) {
        pendingCodex.moved = true;
      }
    };

    const onPointerCancel = () => {
      if (pendingCodex) {
        lastCodexGesture = { entryId: pendingCodex.entryId, ok: false, at: performance.now() };
      }
      pendingCodex = null;
    };

    const onPointerUp = (e: PointerEvent) => {
      if (!pendingCodex || e.pointerId !== pendingCodex.pointerId) return;
      const tap = pendingCodex;
      pendingCodex = null;
      const elapsed = performance.now() - tap.t;
      const dist = Math.hypot(e.clientX - tap.x, e.clientY - tap.y);
      lastCodexGesture = {
        entryId: tap.entryId,
        ok: !tap.moved && dist <= 8 && elapsed < 350,
        at: performance.now(),
      };
    };

    const onEditorClick = (e: MouseEvent) => {
      if (!mobile.isCompact || ui.focus) return;
      const target = e.target as Element | null;
      if (!target || !target.closest('.cm-content')) return;
      const view = editorView();
      if (!view || !view.state.selection.main.empty) return;

      const codexMark = target.closest<HTMLElement>('.cm-codex-mention');
      if (codexMark?.dataset.entryId) {
        handleCodexClick(e, view, codexMark);
        return;
      }

      const noteMark = target.closest<HTMLElement>('.cm-critic-highlight, .cm-critic-point, .cm-footnote-ref');
      if (noteMark?.dataset.noteId) handleNoteMarkClick(view, noteMark.dataset.noteId);
    };

    document.addEventListener('pointerdown', onPointerDown, { capture: true });
    document.addEventListener('pointermove', onPointerMove, { capture: true, passive: true });
    document.addEventListener('pointerup', onPointerUp, { capture: true });
    document.addEventListener('pointercancel', onPointerCancel, { capture: true });
    document.addEventListener('click', onEditorClick);

    return () => {
      document.removeEventListener('pointerdown', onPointerDown, { capture: true });
      document.removeEventListener('pointermove', onPointerMove, { capture: true });
      document.removeEventListener('pointerup', onPointerUp, { capture: true });
      document.removeEventListener('pointercancel', onPointerCancel, { capture: true });
      document.removeEventListener('click', onEditorClick);
    };
  }

  onMount(() => {
    backCtrl = createBackController();
    backCtrl.sync(isBackLayerOpen());

    const offMenu = observeMenus(() => {
      menuTick += 1;
    });

    const offView = onViewUpdate((u) => {
      if (u.docChanged) {
        mobile.remapCommentDrafts(editorSession.activeId, (pos, assoc) => u.changes.mapPos(pos, assoc));
      }
      const sel = u.state.selection.main;
      const nonEmpty = !sel.empty && !u.state.readOnly && ui.view === 'write';
      if (mobile.hasSelection !== nonEmpty) mobile.hasSelection = nonEmpty;
    });

    const offGestures = attachEditorGestures();

    return () => {
      offGestures();
      offView();
      offMenu();
      backCtrl?.destroy();
      backCtrl = null;
      setMobileNotesExtension([]);
      delete document.documentElement.dataset.mobileContents;
      delete document.documentElement.dataset.mobileRoom;
      delete document.documentElement.dataset.mobileMargin;
      delete document.documentElement.dataset.mobileMarginDocked;
      delete document.documentElement.dataset.mobileComposer;
      delete document.documentElement.dataset.mobileCodex;
    };
  });
</script>

{#if mobile.isCompact && !ui.focus}
  {#if !project.info}
    <header class="m-welcome-bar" data-testid="mobile-welcome-bar">
      <button
        type="button"
        class="m-wgear"
        aria-label={t('settings.title')}
        data-testid="settings-open"
        onclick={() => onsettings()}
      >
        <Icon name="settings" size={18} />
      </button>
    </header>
  {:else}
    <MobileNotYet />
    <MobileSpine {syncPill} {onfocus} {onroom} />
    <MobileRoomSheet {onroom} />
    <MobileContentsSheet {onsettings} {oncloseSearch} {onescapeSearch} />
    <MobileMarginSheet />
    <MobileCodexCard />
    <MobileCommentComposer {syncPill} />
  {/if}
{:else if mobile.active && !ui.focus && project.info}
  <MobileNotYet />
{/if}

<style>
  .m-welcome-bar {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: calc(52px + var(--safe-top, 0px));
    box-sizing: border-box;
    z-index: 20;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding: var(--safe-top, 0px) calc(12px + var(--safe-right, 0px)) 0 calc(12px + var(--safe-left, 0px));
    background: transparent;
    pointer-events: none;
  }
  .m-wgear {
    pointer-events: auto;
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
</style>
