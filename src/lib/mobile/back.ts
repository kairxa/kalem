import { isTauri } from '@tauri-apps/api/core';
import { onBackButtonPress } from '@tauri-apps/api/app';
import { os } from '../platform';
import { editorView } from '../editor/codemirror';
import { collections } from '../stores/collections.svelte';
import { conflicts } from '../stores/conflicts.svelte';
import { history } from '../stores/history.svelte';
import { importer } from '../stores/import.svelte';
import { plot } from '../stores/plot.svelte';
import { project } from '../stores/project.svelte';
import { clip } from '../stores/research.svelte';
import { revision } from '../stores/revision.svelte';
import { search } from '../stores/search.svelte';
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

export function isBackLayerOpen(): boolean {
  if (mobile.formatMoreOpen) return true;
  if (hasOpenRowMenu() || hasOpenInlineEditor()) return true;
  if (ui.editorMenu || ui.linkPopover || ui.thesaurusPopover || ui.grammarPopover || ui.codexCreate) return true;
  if (ui.confirm || ui.codexKindSheet || ui.familyPanel || ui.reportOpen || ui.compileOpen) return true;
  if (ui.importOpen || ui.templatePicker || ui.snapshotOpen || collections.editing || clip.open || revision.compare) return true;
  if (ui.hasViewModal || ui.timelineSheet) return true;
  if (ui.settingsOpen) return true;
  if (mobile.commentComposer || mobile.codexCard || mobile.marginOpen || mobile.contentsOpen) return true;
  if (mobile.reanchoringDraftId) return true;
  if (mobile.notYetView) return true;
  if (BACK_TO_WRITE_VIEWS.has(ui.view) || (ui.view === 'write' && ui.codexReturn)) return true;
  if (mobile.isCompact && mobile.hasSelection && ui.view === 'write') return true;
  if (ui.focus) return true;
  return false;
}

function escapeTo(selector: string): boolean {
  const el = document.querySelector<HTMLElement>(selector);
  if (!el) return false;
  el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  return true;
}

function handleAndroidBack(): boolean {
  if (mobile.formatMoreOpen) {
    mobile.formatMoreOpen = false;
    return true;
  }
  const openMenu = document.querySelector<HTMLElement>('[role="menu"]');
  if (openMenu) {
    openMenu.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    return true;
  }
  const openListbox = document.querySelector<HTMLElement>('[role="listbox"]');
  if (openListbox) {
    const trigger = document.querySelector<HTMLElement>('[aria-haspopup="listbox"][aria-expanded="true"]') ?? openListbox;
    trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    return true;
  }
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
  if (ui.hasViewModal) {
    const modals = [...document.querySelectorAll<HTMLElement>('[aria-modal="true"]')].filter((el) => {
      if (el.dataset.testid === 'settings-sheet' || el.closest('[inert], [hidden]')) return false;
      const s = getComputedStyle(el);
      const r = el.getBoundingClientRect();
      return s.display !== 'none' && s.visibility !== 'hidden' && r.width > 0 && r.height > 0;
    });
    const top = modals.at(-1);
    if (top) {
      if (top.dataset.modalLocked === 'true') return true;
      top.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
      return true;
    }
    if (ui.hasLockedViewModal) return true;
    if (ui.timelineSheet) {
      ui.timelineSheet = false;
      return true;
    }
    return true;
  }
  if (ui.settingsOpen) {
    ui.settingsOpen = false;
    if (mobile.settingsFromContents && mobile.isCompact && project.info) {
      mobile.settingsFromContents = false;
      mobile.openContents();
    } else {
      mobile.settingsFromContents = false;
    }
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
  if (mobile.marginOpen) {
    mobile.closeMargin();
    return true;
  }
  if (ui.timelineSheet) {
    ui.timelineSheet = false;
    return true;
  }
  if (mobile.contentsOpen) {
    if (search.open) {
      search.hide();
      return true;
    }
    mobile.closeContents();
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
  if (ui.view === 'history' && history.tab === 'versions' && history.confirming) {
    history.confirming = false;
    return true;
  }
  if (ui.view === 'history' && mobile.isPhone && history.tab === 'versions' && history.selectedId) {
    history.clearSelection();
    return true;
  }
  if (ui.view === 'history' && history.tab === 'conflicts' && conflicts.busy) {
    return true;
  }
  if (ui.view === 'history' && mobile.isPhone && history.tab === 'conflicts' && conflicts.selectedId) {
    conflicts.close();
    return true;
  }
  const datePop = document.querySelector<HTMLElement>('.date > .pop[role="dialog"]');
  if (datePop) {
    datePop.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    return true;
  }
  const fieldForm = document.querySelector<HTMLElement>('[data-testid="field-form"]');
  if (fieldForm) {
    fieldForm.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    return true;
  }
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
  if (ui.view === 'plot' && plot.armed) {
    plot.armed = null;
    return true;
  }
  if (BACK_TO_WRITE_VIEWS.has(ui.view)) {
    ui.codexReturn = false;
    ui.view = 'write';
    return true;
  }
  if (ui.view === 'write' && ui.codexReturn) {
    ui.codexReturn = false;
    ui.view = 'codex';
    return true;
  }
  if (mobile.isCompact && mobile.hasSelection && ui.view === 'write') {
    const view = editorView();
    if (view && !view.state.selection.main.empty) {
      const head = view.state.selection.main.head;
      view.dispatch({ selection: { anchor: head, head } });
    }
    mobile.hasSelection = false;
    return true;
  }
  if (ui.focus) {
    ui.setFocus(false);
    return true;
  }
  return false;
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
