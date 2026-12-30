import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { history } from '../stores/history.svelte';
import { importer } from '../stores/import.svelte';
import { revision } from '../stores/revision.svelte';
import { ui } from '../stores/ui.svelte';
import { createBackController, isBackLayerOpen } from './back';

function mountSheet(testid: string): KeyboardEvent[] {
  const el = document.createElement('div');
  el.dataset.testid = testid;
  document.body.append(el);
  const heard: KeyboardEvent[] = [];
  el.addEventListener('keydown', (e) => heard.push(e));
  return heard;
}

describe('Android Back hands sheets their own Escape', () => {
  let back: ReturnType<typeof createBackController>;

  beforeEach(() => {
    ui.reset();
    importer.running = false;
    importer.reset();
    revision.closeCompare();
    back = createBackController();
  });

  afterEach(() => {
    back.destroy();
    document.body.innerHTML = '';
    importer.running = false;
    importer.reset();
    revision.closeCompare();
    ui.reset();
  });

  it('FamilyPanel gets Escape so its discard check and focus return run', () => {
    const heard = mountSheet('family-panel');
    ui.familyPanel = { person: {} as never, entry: null };
    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(heard.map((e) => e.key)).toEqual(['Escape']);
    expect(heard[0].bubbles).toBe(true);
    expect(heard[0].cancelable).toBe(true);
    expect(ui.familyPanel).not.toBeNull();
  });

  it('FamilyPanel not mounted yet: Back still clears the request', () => {
    ui.familyPanel = { person: {} as never, entry: null };
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.familyPanel).toBeNull();
  });

  it('RevisionCompareSheet gets Escape so its close() restores focus', () => {
    const heard = mountSheet('revision-compare-sheet');
    revision.compare = { id: 'r1', round: 1, diff: [], granularity: 'word', layout: 'inline' } as never;
    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(heard.map((e) => e.key)).toEqual(['Escape']);
    expect(revision.compare).not.toBeNull();
  });

  it('RevisionCompareSheet not mounted yet: Back still closes the compare', () => {
    revision.compare = { id: 'r1', round: 1, diff: [], granularity: 'word', layout: 'inline' } as never;
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(revision.compare).toBeNull();
  });

  it('grammar and thesaurus popovers are Back layers and Back dismisses them', () => {
    ui.grammarPopover = {} as never;
    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.grammarPopover).toBeNull();
    ui.thesaurusPopover = {} as never;
    expect(isBackLayerOpen()).toBe(true);
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.thesaurusPopover).toBeNull();
    expect(isBackLayerOpen()).toBe(false);
  });

  it('ImportSheet while running swallows Back without dismissing or dispatching Escape', () => {
    const heard = mountSheet('import-sheet');
    ui.importOpen = true;
    importer.running = true;
    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(heard).toEqual([]);
    expect(ui.importOpen).toBe(true);
  });

  it('ImportSheet when idle gets Escape when mounted and clears ui.importOpen when unmounted', () => {
    const heard = mountSheet('import-sheet');
    ui.importOpen = true;
    importer.running = false;
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(heard.map((e) => e.key)).toEqual(['Escape']);
    expect(ui.importOpen).toBe(true);

    document.body.innerHTML = '';
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.importOpen).toBe(false);
  });

  it('Android Back closes Storyboard dialogs before exiting Read mode back to Script', () => {
    ui.view = 'write';
    let dialogClosed = false;
    let readExited = false;
    ui.comicDialogClose = () => {
      dialogClosed = true;
      ui.comicDialogClose = null;
    };
    ui.comicReadExit = () => {
      readExited = true;
      ui.comicReadExit = null;
    };
    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(dialogClosed).toBe(true);
    expect(readExited).toBe(false);

    expect(isBackLayerOpen()).toBe(true);
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(readExited).toBe(true);
    expect(isBackLayerOpen()).toBe(false);
  });

  it('Android Back arms on ui.comicScriptBack and returns from Script to Pages after higher layers', () => {
    ui.view = 'write';
    let dialogClosed = false;
    let scriptBacked = false;
    ui.comicDialogClose = () => {
      dialogClosed = true;
      ui.comicDialogClose = null;
    };
    ui.comicScriptBack = () => {
      scriptBacked = true;
      ui.comicScriptBack = null;
    };
    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(dialogClosed).toBe(true);
    expect(scriptBacked).toBe(false);

    expect(isBackLayerOpen()).toBe(true);
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(scriptBacked).toBe(true);
    expect(isBackLayerOpen()).toBe(false);
  });

  it('Android Back dismisses Veil popover, Sprint popover, and Quote Card modal before exiting Focus mode', () => {
    ui.view = 'write';
    ui.setFocus(true);
    ui.veilPopoverOpen = true;
    ui.sprintPopoverOpen = true;

    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());

    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.veilPopoverOpen).toBe(false);
    expect(ui.sprintPopoverOpen).toBe(true);
    expect(ui.focus).toBe(true);

    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.sprintPopoverOpen).toBe(false);
    expect(ui.focus).toBe(true);

    ui.openQuoteCard('A lantern on the water.');
    expect(ui.quoteCardOpen).toBe(true);
    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.quoteCardOpen).toBe(false);
    expect(ui.focus).toBe(true);

    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.focus).toBe(false);
    expect(isBackLayerOpen()).toBe(false);
  });

  it('Android Back walks Online History back handler before leaving History view', () => {
    ui.view = 'history';
    history.tab = 'online';
    let stage: 'confirm' | 'detail' | 'list' = 'confirm';
    history.onlineBack = () => {
      if (stage === 'confirm') {
        stage = 'detail';
        return true;
      }
      if (stage === 'detail') {
        stage = 'list';
        return true;
      }
      return false;
    };

    expect(isBackLayerOpen()).toBe(true);
    back.sync(isBackLayerOpen());

    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(stage).toBe('detail');
    expect(ui.view).toBe('history');

    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(stage).toBe('list');
    expect(ui.view).toBe('history');

    expect(window.__kalemAndroidBack?.press()).toBe(true);
    expect(ui.view).toBe('write');
    history.onlineBack = null;
    history.tab = 'versions';
  });
});
