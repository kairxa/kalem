import { describe, expect, it } from 'vitest';

import publishHelpJson from './entries-publish.json';
import syncHelpJson from './entries-sync.json';
import entriesJson from './entries.json';
import type { HelpEntry } from './index';
import { isShowPlace, SHOW_PLACE_NAMES, SHOW_PLACES } from './show';

const entries = [...entriesJson, ...syncHelpJson.entries, ...publishHelpJson.entries] as HelpEntry[];

describe('SHOW_PLACES', () => {
  it('every show key used in the Help data exists', () => {
    const shown = entries.filter((e) => e.show !== undefined);
    expect(shown.length).toBeGreaterThan(0);
    for (const e of shown) expect(isShowPlace(e.show!), `show of ${e.slug}`).toBe(true);
  });

  it('an unknown key is not a place', () => {
    expect(isShowPlace('corkboard-downstairs')).toBe(false);
    expect(isShowPlace('')).toBe(false);
  });

  it('every place is used by at least one entry', () => {
    const used = new Set(entries.map((e) => e.show).filter((s) => s !== undefined));
    for (const place of Object.keys(SHOW_PLACES)) expect(used.has(place as never), place).toBe(true);
  });

  it('every place names a selector and its flags', () => {
    for (const [place, t] of Object.entries(SHOW_PLACES)) {
      expect(t.selector, `${place} selector`).toMatch(/\S/);
      expect(typeof t.needsProject, `${place} needsProject`).toBe('boolean');
      expect(typeof t.needsScene, `${place} needsScene`).toBe('boolean');
      expect(typeof t.focus, `${place} focus`).toBe('boolean');
      if (t.settingsPage) expect(['general', 'sync', 'publish']).toContain(t.settingsPage);
      if (t.focusSelector !== undefined) expect(t.focusSelector, `${place} focusSelector`).toMatch(/\S/);
    }
  });

  it('every place has an announcement name in both languages', () => {
    for (const place of Object.keys(SHOW_PLACES)) {
      const name = place === 'sync-settings' || place === 'sync-state'
        ? syncHelpJson.topic
        : place === 'publish-sheet' || place === 'settings-publish'
          ? publishHelpJson.topic
          : SHOW_PLACE_NAMES[place as keyof typeof SHOW_PLACE_NAMES];
      expect(name.en, `${place} en`).toMatch(/\S/);
      expect(name.id, `${place} id`).toMatch(/\S/);
    }
  });
});
