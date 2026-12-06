import { afterEach, beforeEach, describe, expect, it } from 'vitest';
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
    revision.closeCompare();
    back = createBackController();
  });

  afterEach(() => {
    back.destroy();
    document.body.innerHTML = '';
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
});
