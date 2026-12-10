import { describe, expect, it } from 'vitest';

import { LOCALE_CODES } from '../i18n/locales';
import syncEntriesJson from './entries-sync.json';
import entriesJson from './entries.json';
import { helpTextFor, searchHelp, type HelpEntry } from './index';
import { isNotYetPlace, SHOW_PLACES, showTargetFor, type ShowPlace } from './show';
import type { SyncHelp } from './sync';

const base = entriesJson as HelpEntry[];
const { entries: syncEntries } = syncEntriesJson as SyncHelp;
const allEntries = [...base, ...syncEntries];

describe('Android Help overrides', () => {
  it('keeps EN and ID android overrides in exact parity with non-empty copy', () => {
    let overrideCount = 0;
    for (const entry of allEntries) {
      const hasEn = Boolean(entry.en.android);
      const hasId = Boolean(entry.id.android);
      expect(hasEn, `${entry.slug}: en/id android override parity`).toBe(hasId);
      if (!hasEn) continue;
      overrideCount++;
      const enKeys = Object.keys(entry.en.android!).sort();
      const idKeys = Object.keys(entry.id.android!).sort();
      expect(enKeys, `${entry.slug}: matching override fields`).toEqual(idKeys);
      for (const lang of LOCALE_CODES) {
        const ov = entry[lang].android!;
        if (ov.a !== undefined) expect(ov.a.trim(), `${entry.slug} ${lang}.a`).toBeTruthy();
        if (ov.where !== undefined) expect(ov.where.trim(), `${entry.slug} ${lang}.where`).toBeTruthy();
        const resolved = helpTextFor(entry, lang, 'android');
        expect(resolved.a.toLowerCase(), `${entry.slug} ${lang} no right-click`).not.toContain('right-click');
        expect(resolved.a.toLowerCase(), `${entry.slug} ${lang} no klik kanan`).not.toContain('klik kanan');
        expect(resolved.a.toLowerCase(), `${entry.slug} ${lang} no quiet/calm`).not.toMatch(/\b(quiet|calm)\b/);
      }
    }
    expect(overrideCount).toBeGreaterThanOrEqual(25);
  });

  it('keeps desktop text untouched and searches Android wording on Android', () => {
    const bold = base.find((e) => e.slug === 'make-text-bold')!;
    expect(helpTextFor(bold, 'en', 'linux').a).toContain('Ctrl+B');
    expect(helpTextFor(bold, 'en', 'android').a).toContain('bar at the bottom turns into Bold');
    expect(helpTextFor(bold, 'en', 'android').keys).toBe('');
    expect(searchHelp(base, 'Notes under the line', 'en', undefined, 'android').map((e) => e.slug)).toContain('leave-note');
    expect(searchHelp(base, 'Catatan di bawah baris', 'id', undefined, 'android').map((e) => e.slug)).toContain('leave-note');
    expect(searchHelp(base, 'Return to the desk', 'en', undefined, 'android').map((e) => e.slug)).toContain('write-without-distractions');
    for (const slug of ['comic-storyboard', 'storyboard-roughs', 'storyboard-chapter-sheet', 'storyboard-comic-pdf']) {
      const entry = base.find((e) => e.slug === slug)!;
      for (const lang of LOCALE_CODES) {
        expect(helpTextFor(entry, lang, 'android', true), `${slug} ${lang} tablet`).toEqual(helpTextFor(entry, lang, 'android', false));
      }
    }
  });

  it('resolves compact Show me targets for phone and tablet portrait without altering desktop', () => {
    for (const place of Object.keys(SHOW_PLACES) as ShowPlace[]) {
      expect(showTargetFor(place, null)).toBe(SHOW_PLACES[place]);
    }
    expect(showTargetFor('format', 'phone').selector).toBe('[data-testid="mobile-spine"]');
    expect(showTargetFor('format', 'tablet').selector).toBe('[data-testid="mobile-spine"]');
    expect(isNotYetPlace('corkboard', 'phone')).toBe(false);
    expect(isNotYetPlace('corkboard', 'tablet')).toBe(false);
    expect(showTargetFor('corkboard', 'phone').selector).toBe('[data-testid="corkboard"]');
    expect(showTargetFor('corkboard', 'tablet').selector).toBe('[data-testid="view-tab-corkboard"]');
    expect(isNotYetPlace('history', 'phone')).toBe(false);
    expect(showTargetFor('history', 'phone').selector).toBe('[data-testid="history-view"]');
    expect(isNotYetPlace('names', 'phone')).toBe(false);
    expect(isNotYetPlace('plan', 'phone')).toBe(false);
    expect(isNotYetPlace('research', 'phone')).toBe(false);
    expect(isNotYetPlace('research', 'tablet')).toBe(false);
    expect(isNotYetPlace('snapshot', 'phone')).toBe(false);
    expect(isNotYetPlace('snapshot', 'tablet')).toBe(false);
    expect(isNotYetPlace('plot', 'phone')).toBe(false);
    expect(isNotYetPlace('plot', 'tablet')).toBe(false);
    expect(showTargetFor('plot', 'phone').selector).toBe('[data-testid="plot-view"]');
    expect(showTargetFor('plot', 'tablet').selector).toBe('[data-testid="view-tab-plot"]');
    expect(showTargetFor('compile', 'tablet').selector).toBe('[data-testid="mobile-not-yet"]');
    expect(showTargetFor('save-state', 'phone').selector).toBe('[data-testid="save-state"]');
  });

  it('keeps Compile behind the not-yet screen on every mobile form, tablet landscape included', () => {
    for (const form of ['phone', 'tablet', 'tablet-land'] as const) {
      expect(isNotYetPlace('compile', form), form).toBe(true);
      const target = showTargetFor('compile', form);
      expect(target.selector, form).toBe('[data-testid="mobile-not-yet"]');
      expect(target.focus, form).toBe(false);
    }
    expect(isNotYetPlace('compile', null)).toBe(false);
    for (const place of Object.keys(SHOW_PLACES) as ShowPlace[]) {
      if (place === 'compile') continue;
      expect(isNotYetPlace(place, 'tablet-land'), place).toBe(false);
      expect(showTargetFor(place, 'tablet-land'), place).toBe(SHOW_PLACES[place]);
    }
  });
});
