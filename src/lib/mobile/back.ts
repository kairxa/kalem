import { isTauri } from '@tauri-apps/api/core';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { os } from '../platform';
import { editorView } from '../editor/codemirror';
import { collections } from '../stores/collections.svelte';
import { chapterFlow } from '../stores/chapterFlow.svelte';
import { conflicts } from '../stores/conflicts.svelte';
import { craftLenses } from '../stores/craftLenses.svelte';
import { cuttings } from '../stores/cuttings.svelte';
import { deskDock } from '../stores/deskDock.svelte';
import { editorialModals } from '../stores/editorialModals.svelte';
import { history } from '../stores/history.svelte';
import { importer } from '../stores/import.svelte';
import { plot } from '../stores/plot.svelte';
import { project } from '../stores/project.svelte';
import { clip } from '../stores/research.svelte';
import { revision } from '../stores/revision.svelte';
import { search } from '../stores/search.svelte';
import { sceneFind } from '../stores/sceneFind.svelte';
import { ui } from '../stores/ui.svelte';
import { mobile } from './hooks.svelte';

declare global {
  interface Window {
    __kalemAndroidBack?: {
      press: () => boolean;
      isRegistered: () => boolean;
    };
  }
}

const BACK_TO_WRITE_VIEWS: ReadonlySet<string> = new Set([
  'codex',
  'corkboard',
  'outliner',
  'plot',
  'names',
  'history',
  'plan',
  'research',
  'timeline',
]);

function hasOpenRowMenu(): boolean {
  return !!document.querySelector('[role="menu"], [role="listbox"], .date > .pop[role="dialog"]');
}

function hasOpenInlineEditor(): boolean {
  return !!document.querySelector(
    '[data-testid="field-form"], [data-testid="outliner-editor"], [data-testid="outliner-mobile-scene-form"], [data-testid="plot-phone-scene-form"], [data-testid="plot-phone-new-plotline"], [data-testid="plot-card-rename"]',
  );
}

function hasOpenUiPopover(): boolean {
  return !!(
    ui.editorMenu ||
    ui.linkPopover ||
    ui.thesaurusPopover ||
    ui.grammarPopover ||
    ui.codexCreate ||
    ui.veilPopoverOpen ||
    ui.sprintPopoverOpen ||
    ui.lensPopoverOpen
  );
}

function hasOpenUiSheet(): boolean {
  return !!(
    ui.switcherOpen ||
    ui.confirm ||
    ui.codexKindSheet ||
    ui.familyPanel ||
    ui.reportOpen ||
    ui.compileOpen ||
    ui.quoteCardOpen ||
    ui.importOpen ||
    ui.templatePicker ||
    ui.snapshotOpen ||
    ui.comicDialogClose ||
    collections.editing ||
    clip.open ||
    revision.compare ||
    editorialModals.anyOpen ||
    deskDock.hasDeskModal()
  );
}

function hasOpenMobileLayer(): boolean {
  return !!(
    mobile.formatMoreOpen ||
    mobile.commentComposer ||
    mobile.codexCard ||
    mobile.roomMenuOpen ||
    mobile.marginOpen ||
    mobile.contentsOpen ||
    cuttings.active ||
    mobile.reanchoringDraftId ||
    mobile.notYetView
  );
}

function hasActiveBackView(): boolean {
  if (BACK_TO_WRITE_VIEWS.has(ui.view) || (ui.view === 'write' && ui.codexReturn)) return true;
  if (ui.view === 'write' && chapterFlow.open) return true;
  if (ui.view === 'write' && ui.comicReadExit) return true;
  if (ui.view === 'write' && ui.comicScriptBack) return true;
  if (mobile.isCompact && mobile.hasSelection && ui.view === 'write') return true;
  if (ui.view === 'write' && craftLenses.activeOnProse) return true;
  return ui.focus;
}

export function isBackLayerOpen(): boolean {
  if (hasOpenMobileLayer() || hasOpenRowMenu() || hasOpenInlineEditor()) return true;
  if (hasOpenUiPopover() || hasOpenUiSheet()) return true;
  if (ui.hasViewModal || ui.timelineSheet || ui.settingsOpen) return true;
  if (deskDock.hasInDeskBack()) return true;
  if (sceneFind.open) return true;
  return hasActiveBackView();
}

function dispatchEscape(el: HTMLElement): void {
  el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
}

function escapeTo(selector: string): boolean {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) return false;
  dispatchEscape(el);
  return true;
}

function dismissPopupMenu(): boolean {
  if (mobile.formatMoreOpen) {
    mobile.formatMoreOpen = false;
    return true;
  }
  const openMenu = document.querySelector<HTMLElement>('[role="menu"]');
  if (openMenu) {
    dispatchEscape(openMenu);
    return true;
  }
  const openListbox = document.querySelector<HTMLElement>('[role="listbox"]');
  if (openListbox) {
    const trigger = document.querySelector<HTMLElement>('[aria-haspopup="listbox"][aria-expanded="true"]') ?? openListbox;
    dispatchEscape(trigger);
    return true;
  }
  return false;
}

function dismissUiPopover(): boolean {
  if (ui.editorMenu) {
    ui.editorMenu = null;
    return true;
  }
  if (ui.linkPopover) {
    ui.linkPopover = null;
    return true;
  }
  if (ui.thesaurusPopover) {
    ui.thesaurusPopover = null;
    return true;
  }
  if (ui.grammarPopover) {
    ui.grammarPopover = null;
    return true;
  }
  if (ui.codexCreate) {
    ui.codexCreate = null;
    return true;
  }
  if (ui.confirm) {
    ui.confirm = null;
    return true;
  }
  if (ui.codexKindSheet) {
    ui.codexKindSheet = null;
    return true;
  }
  if (ui.veilPopoverOpen) {
    ui.veilPopoverOpen = false;
    return true;
  }
  if (ui.sprintPopoverOpen) {
    ui.sprintPopoverOpen = false;
    return true;
  }
  if (ui.lensPopoverOpen) {
    ui.lensPopoverOpen = false;
    return true;
  }
  return false;
}

function dismissEditorialSheet(): boolean {
  if (deskDock.hasDeskModal()) {
    deskDock.dismissDeskModal();
    return true;
  }
  if (editorialModals.bookStudioOpen) {
    if (!escapeTo('[data-testid="book-studio-modal"]')) editorialModals.closeBookStudio();
    return true;
  }
  if (editorialModals.docxReviewOpen) {
    if (!escapeTo('[data-testid="docx-review-sheet"]')) editorialModals.closeDocxReview();
    return true;
  }
  if (editorialModals.webCopyOpen) {
    if (!escapeTo('[data-testid="web-copy-modal"]')) editorialModals.closeWebCopy();
    return true;
  }
  return false;
}

function dismissUiSheet(): boolean {
  if (dismissEditorialSheet()) return true;
  if (ui.familyPanel) {
    if (!escapeTo('[data-testid="family-panel"]')) ui.familyPanel = null;
    return true;
  }
  if (ui.reportOpen) {
    ui.reportOpen = false;
    return true;
  }
  if (ui.compileOpen) {
    ui.compileOpen = false;
    return true;
  }
  if (ui.quoteCardOpen) {
    if (!escapeTo('[data-testid="quote-card-modal"]')) ui.closeQuoteCard();
    return true;
  }
  if (ui.importOpen) {
    if (!importer.running && !escapeTo('[data-testid="import-sheet"]')) ui.importOpen = false;
    return true;
  }
  if (ui.templatePicker) {
    ui.templatePicker = null;
    return true;
  }
  if (ui.snapshotOpen) {
    ui.snapshotOpen = false;
    return true;
  }
  if (ui.comicDialogClose) {
    ui.comicDialogClose();
    return true;
  }
  if (collections.editing) {
    collections.editing = null;
    return true;
  }
  if (clip.open) {
    clip.close();
    return true;
  }
  if (revision.compare) {
    if (!escapeTo('[data-testid="revision-compare-sheet"]')) revision.closeCompare();
    return true;
  }
  return false;
}

function dismissViewModal(): boolean {
  if (!ui.hasViewModal) return false;
  const modals = [...document.querySelectorAll<HTMLElement>('[aria-modal="true"]')].filter((el) => {
    if (el.dataset.testid === 'settings-sheet' || el.closest('[inert], [hidden]')) return false;
    const s = getComputedStyle(el);
    const r = el.getBoundingClientRect();
    return s.display !== 'none' && s.visibility !== 'hidden' && r.width > 0 && r.height > 0;
  });
  const top = modals.at(-1);
  if (top) {
    if (top.dataset.modalLocked === 'true') return true;
    dispatchEscape(top);
    return true;
  }
  if (ui.hasLockedViewModal) return true;
  if (ui.timelineSheet) {
    ui.timelineSheet = false;
    return true;
  }
  return true;
}

function dismissMobileLayer(): boolean {
  if (ui.settingsOpen) {
    ui.settingsOpen = false;
    const reopen = mobile.settingsFromContents && mobile.isCompact && project.info;
    mobile.settingsFromContents = false;
    if (reopen) mobile.openContents();
    return true;
  }
  if (mobile.commentComposer) {
    mobile.closeCommentComposer();
    return true;
  }
  if (mobile.codexCard) {
    mobile.closeCodexCard();
    return true;
  }
  if (mobile.roomMenuOpen) {
    mobile.closeRoomMenu();
    return true;
  }
  if (mobile.marginOpen) {
    mobile.closeMargin();
    return true;
  }
  if (ui.timelineSheet) {
    ui.timelineSheet = false;
    return true;
  }
  if (mobile.contentsOpen) {
    if (search.open) search.hide();
    else mobile.closeContents();
    return true;
  }
  if (cuttings.active) {
    cuttings.close();
    return true;
  }
  if (mobile.reanchoringDraftId) {
    mobile.reanchoringDraftId = null;
    return true;
  }
  if (mobile.notYetView) {
    mobile.closeNotYet();
    ui.view = 'write';
    return true;
  }
  return false;
}

function dismissHistoryBack(): boolean {
  if (ui.view !== 'history') return false;
  if (history.tab === 'versions' && history.confirming) {
    history.confirming = false;
    return true;
  }
  if (mobile.isPhone && history.tab === 'versions' && history.selectedId) {
    history.clearSelection();
    return true;
  }
  if (history.tab === 'conflicts' && conflicts.busy) return true;
  if (mobile.isPhone && history.tab === 'conflicts' && conflicts.selectedId) {
    conflicts.close();
    return true;
  }
  if (history.tab === 'online') {
    return history.onlineBack?.() ?? false;
  }
  return false;
}

function dismissInlineDom(): boolean {
  if (escapeTo('.date > .pop[role="dialog"]') || escapeTo('[data-testid="field-form"]')) return true;
  const outlinerEditor = document.querySelector<HTMLElement>('[data-testid="outliner-editor"]');
  if (outlinerEditor) {
    outlinerEditor.dispatchEvent(new CustomEvent('kalem-commit'));
    return true;
  }
  const inlineForm = document.querySelector<HTMLElement>(
    '[data-testid="outliner-mobile-scene-form"], [data-testid="plot-phone-scene-form"], [data-testid="plot-phone-new-plotline"], [data-testid="plot-card-rename"]',
  );
  if (inlineForm) {
    inlineForm.dispatchEvent(new CustomEvent('kalem-back'));
    return true;
  }
  return false;
}

function dismissSceneFind(): boolean {
  if (!sceneFind.open) return false;
  sceneFind.close(true);
  return true;
}

function dismissWriteBack(): boolean {
  if (ui.view !== 'write') return false;
  if (ui.codexReturn) {
    ui.codexReturn = false;
    ui.view = 'codex';
    return true;
  }
  if (ui.comicReadExit) {
    ui.comicReadExit();
    return true;
  }
  if (chapterFlow.open) {
    chapterFlow.close();
    return true;
  }
  if (mobile.isCompact && mobile.hasSelection) {
    const view = editorView();
    if (view && !view.state.selection.main.empty) {
      const head = view.state.selection.main.head;
      view.dispatch({ selection: { anchor: head, head } });
    }
    mobile.hasSelection = false;
    return true;
  }
  if (ui.comicScriptBack) {
    ui.comicScriptBack();
    return true;
  }
  if (craftLenses.activeOnProse) {
    craftLenses.clear();
    return true;
  }
  return false;
}

function dismissViewOrSelection(): boolean {
  if (ui.view === 'plot' && plot.armed) {
    plot.armed = null;
    return true;
  }
  if (BACK_TO_WRITE_VIEWS.has(ui.view)) {
    ui.codexReturn = false;
    ui.view = 'write';
    return true;
  }
  if (dismissWriteBack()) return true;
  if (ui.focus) {
    ui.setFocus(false);
    return true;
  }
  return false;
}

function handleAndroidBack(): boolean {
  if (ui.switcherOpen) {
    if (ui.closeSwitcherWithFocus) ui.closeSwitcherWithFocus();
    else ui.closeSwitcher();
    return true;
  }
  return (
    dismissPopupMenu() ||
    dismissUiPopover() ||
    dismissUiSheet() ||
    dismissViewModal() ||
    dismissMobileLayer() ||
    dismissHistoryBack() ||
    deskDock.dismissInDeskBack() ||
    dismissInlineDom() ||
    dismissSceneFind() ||
    dismissViewOrSelection()
  );
}

export function createBackController(): { sync: (armed: boolean) => void; destroy: () => void } {
  let registered = false;
  let seq = 0;
  let unlisten: (() => void) | null = null;

  const setRegistered = (want: boolean): void => {
    if (want === registered) return;
    registered = want;
    mobile.backArmed = want;
    const token = ++seq;
    if (!want) {
      const off = unlisten;
      unlisten = null;
      off?.();
      return;
    }
    if (!isTauri() || os !== 'android') return;
    void onBackButtonPress(() => {
      handleAndroidBack();
    }).then(
      (listener) => {
        if (token !== seq || !registered) {
          void listener.unregister();
          return;
        }
        unlisten = () => {
          void listener.unregister();
        };
      },
      () => {
        if (token === seq) {
          registered = false;
          mobile.backArmed = false;
        }
      },
    );
  };

  window.__kalemAndroidBack = {
    press: () => {
      if (!registered) return false;
      return handleAndroidBack();
    },
    isRegistered: () => registered,
  };

  return {
    sync: setRegistered,
    destroy: () => {
      setRegistered(false);
      delete window.__kalemAndroidBack;
    },
  };
}
