import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

import { normalizeLangTag, slugifyTitle, validateNewSiteSlug } from './slug';

const root = join(dirname(fileURLToPath(import.meta.url)), '../../..');

describe('publish slug parity with kalem-publish-client vectors', () => {
  it('matches every new-site slug vector in crates/kalem-publish-client/tests/fixtures/slugs.json', () => {
    const raw = readFileSync(
      join(root, 'crates/kalem-publish-client/tests/fixtures/slugs.json'),
      'utf8',
    );
    const data = JSON.parse(raw) as {
      siteSlugNew?: { valid?: string[]; invalid?: string[] };
      validSiteSlugs?: string[];
      invalidSiteSlugs?: string[];
    };
    const valid = data.siteSlugNew?.valid ?? data.validSiteSlugs ?? [];
    const invalid = data.siteSlugNew?.invalid ?? data.invalidSiteSlugs ?? [];
    for (const s of valid) {
      expect(validateNewSiteSlug(s), `expected valid: ${s}`).toBeNull();
    }
    for (const s of invalid) {
      expect(validateNewSiteSlug(s), `expected invalid: ${s}`).not.toBeNull();
    }
    expect(validateNewSiteSlug('kalem-story')).toBe('pattern');
    expect(validateNewSiteSlug('story-kalem')).toBe('pattern');
    expect(validateNewSiteSlug('my-kalem-book')).toBe('pattern');
    expect(validateNewSiteSlug('stories')).toBe('reserved');
    expect(slugifyTitle('Kalem')).toBe('my-book');
    expect(normalizeLangTag('id_id')).toBe('id-ID');
  });
});
