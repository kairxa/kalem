import { describe, expect, it } from 'vitest';
import { MockPacks } from './mock-packs';
import type { PacksStatus } from '../lib/ipc/types/PacksStatus';

describe('MockPacks', () => {
  it('tracks download, failure, import, remove, and persistence round-trip', () => {
    const events: PacksStatus[] = [];
    const mock = new MockPacks((s) => events.push(s));

    expect(mock.status().packs.map((p) => [p.id, p.state])).toEqual([
      ['en-thesaurus', 'not_installed'],
      ['en-grammar', 'not_installed'],
      ['id-thesaurus', 'not_installed'],
      ['id-grammar', 'not_installed'],
    ]);
    expect(mock.lookupThesaurus('quiet').installed).toBe(false);

    mock.setFailDownload('en-thesaurus', 'offline');
    const failed = mock.download('en-thesaurus');
    expect(failed.packs.find((p) => p.id === 'en-thesaurus')?.state).toBe('failed');
    expect(failed.packs.find((p) => p.id === 'en-thesaurus')?.failure).toBe('offline');

    mock.setFailDownload('en-thesaurus', null);
    const ok = mock.download('en-thesaurus');
    expect(ok.packs.find((p) => p.id === 'en-thesaurus')?.state).toBe('installed');
    expect(mock.lookupThesaurus('walking')).toMatchObject({
      installed: true,
      lang: 'en',
      lemma: 'walk',
    });
    expect(mock.lookupThesaurus('run').senses.length).toBe(6);
    expect(mock.lookupThesaurus('petrichor').senses[0].synonyms).toEqual([]);

    mock.download('id-thesaurus');
    expect(mock.lookupThesaurus('menatap', 'id')).toMatchObject({
      installed: true,
      lang: 'id',
      lemma: 'menatap',
    });
    expect(mock.lookupThesaurus('menatap', 'id').senses[0].register).toBe('baku');

    expect(() => mock.importLocal('en-grammar', '/tmp/bad-sig.zip')).toThrow();
    mock.importLocal('en-grammar', '/tmp/en-grammar.zip');
    expect(mock.readWasmBase64('en-grammar')).toBe('AGFzbQEAAA==');

    mock.importLocal('id-grammar', '/tmp/id-grammar.zip');
    expect(JSON.parse(mock.readGrammarJson('id-grammar')).v).toBe(1);

    const dump = mock.dump();
    const copy = new MockPacks(() => {});
    copy.restore(dump);
    expect(copy.status()).toEqual(mock.status());

    mock.remove('en-grammar');
    expect(() => mock.readWasmBase64('en-grammar')).toThrow();
    expect(events.length).toBeGreaterThan(0);
  });

  it('manages custom dictionary words and ignored rules case-insensitively', () => {
    const mock = new MockPacks(() => {});
    mock.addCustomWord('Kairxa');
    mock.addCustomWord('kairxa');
    mock.addCustomWord('Arwen');
    expect(mock.status().custom_words).toEqual(['Arwen', 'Kairxa']);
    mock.removeCustomWord('KAIRXA');
    expect(mock.status().custom_words).toEqual(['Arwen']);

    mock.ignoreRule('AnA');
    mock.ignoreRule('AnA');
    mock.ignoreRule('RepeatedWords');
    expect(mock.status().ignored_rules).toEqual(['AnA', 'RepeatedWords']);
    mock.restoreRule('AnA');
    expect(mock.status().ignored_rules).toEqual(['RepeatedWords']);
  });
});
