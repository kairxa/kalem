import { describe, expect, it } from 'vitest';

import fixture from '../../src-tauri/tests/fixtures/contract/collections.json';
import { YamlError, flow, parseYaml, scalar } from './mock-yaml';

describe('mock YAML subset', () => {
  it('reads the contract fixture files (block and flow, mixed)', () => {
    const v = parseYaml(fixture.kalem_yaml) as Record<string, unknown>;
    expect(Object.keys(v)).toEqual(['format', 'id', 'title', 'lang', 'targets', 'labels', 'statuses', 'plotlines', 'fields']);
    expect(v.targets).toEqual({ project: null, session: null, unit: 'words' });
    expect(v.labels).toEqual(['scene', 'chapter', 'interlude', { id: 'flashback', name: 'Flashback', color: 'fuji' }]);
    expect(v.plotlines).toEqual([{ id: 'main', name: 'Main plot' }, { id: 'kai-letters', name: "Kai's letters" }, { id: 'harbour' }]);
    expect(Object.keys(v.fields as object)).toEqual(['pov', 'mood', 'tension', 'location', 'drafted', 'story_sort', 'weird', 'Bad', '1a', 'blank', 'odd', 'plain']);
    expect((v.fields as Record<string, unknown>).blank).toEqual({ type: 'choice', options: [1, true, 'x', null, ['a']], name: '  ' });
    const c = parseYaml(fixture.collections_yaml) as Record<string, unknown>[];
    expect(c).toHaveLength(5);
    expect(c[1]).toEqual({
      id: 'kaisalt',
      name: 'Kai by the sea',
      kind: 'smart',
      color: 'kaki',
      query: { text: 'salt', filters: { 'meta.pov': ['Kai'] } },
      note: 'unknown keys are kept',
    });
    expect(c[2]).toMatchObject({ query: { text: '(', regex: true } });
  });

  it('core schema scalars, quotes, comments and a flow map over two lines', () => {
    const v = parseYaml(
      [
        '# a comment',
        'a: yes        # stays text in YAML 1.2',
        'b: 2024',
        'c: "2024"',
        "d: 'it''s'",
        'e: ~',
        'f: true',
        'g: "tab\\there #not a comment"',
        'h: { text: "rooftop|night", regex: true,',
        '     scope: [body] }',
        'list:',
        '- one',
        '- - nested',
        'empty:',
      ].join('\n'),
    );
    expect(v).toEqual({
      a: 'yes',
      b: 2024,
      c: '2024',
      d: "it's",
      e: null,
      f: true,
      g: 'tab\there #not a comment',
      h: { text: 'rooftop|night', regex: true, scope: ['body'] },
      list: ['one', ['nested']],
      empty: null,
    });
    expect(parseYaml('')).toBeNull();
  });

  it('throws on what it cannot read', () => {
    for (const bad of ['- { id: x, name: [unclosed\n', 'a: "open\n', 'a: |\n  block\n', 'a: b\n  c: d\n']) {
      expect(() => parseYaml(bad), bad).toThrow(YamlError);
    }
  });

  it('writes scalars that read back as the same value', () => {
    for (const s of ['Needs revision', 'meta.pov', '2024', 'true', 'null', "Kai's letters", 'a, b', ' padded', 'x: y', '']) {
      expect(parseYaml(`k: ${scalar(s)}`), s).toEqual({ k: s });
    }
    const v = { id: 'a', items: ['b', '3'], query: { filters: { 'meta.pov': ['Kai'] }, regex: true }, n: 3, e: {} };
    expect(flow(v)).toBe('{ id: a, items: [b, "3"], query: { filters: { meta.pov: [Kai] }, regex: true }, n: 3, e: {} }');
    expect(parseYaml(`- ${flow(v)}`)).toEqual([v]);
  });
});
