import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import { LICENCES, MAX_BYTES, checkNames } from './check-names';

const fixture = JSON.parse(readFileSync('src-tauri/tests/fixtures/contract/names.json', 'utf8')).data;
const ok = (d: unknown) => {
  const t = JSON.stringify(d);
  return checkNames(t, t.length);
};

describe('check-names', () => {
  it('passes the names.json mini dataset and the bundled file', () => {
    expect(ok(fixture)).toEqual([]);
    const real = readFileSync('src-tauri/resources/names.v1.json');
    expect(checkNames(real.toString('utf8'), real.length)).toEqual([]);
  });

  it('fails at 2 MB and on text that is not JSON', () => {
    expect(checkNames(JSON.stringify(fixture), MAX_BYTES)).toEqual([expect.stringContaining('limit')]);
    expect(checkNames('{"v":1,', 7)[0]).toMatch(/^not JSON/);
  });

  it('fails on schema problems: version, a bad order, a missing list, a bad weight, a closed licence', () => {
    const d = structuredClone(fixture);
    d.v = 2;
    d.cultures.en.order = 'surname-first';
    delete d.cultures.id.family;
    d.cultures.ja.given[0].w = 0;
    d.sources[0].licence = 'All rights reserved';
    const got = ok(d);
    expect(got).toEqual(
      expect.arrayContaining([
        expect.stringContaining('v is 2'),
        expect.stringContaining('cultures.en.order'),
        expect.stringContaining('cultures.id.family is missing'),
        expect.stringContaining('cultures.ja.given[0]: w'),
        expect.stringContaining('not an allowed open licence'),
      ]),
    );
  });

  it('takes a licence only as a whole allowed id (review fix: "not public domain" used to pass)', () => {
    for (const ok of ['CC0-1.0', 'MIT', 'BSD-3-Clause', 'BSD', 'public-domain', 'Public Domain', 'PD', 'CC-BY-SA-4.0']) expect(LICENCES.test(ok), ok).toBe(true);
    for (const bad of ['not public domain', 'public domain?', 'MIT-ish', 'CC-BY-NC-4.0', 'proprietary', 'GPL-3.0', 'BSD-4-Clause-Shortened']) expect(LICENCES.test(bad), bad).toBe(false);
  });
});
