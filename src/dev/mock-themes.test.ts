import { describe, expect, it } from 'vitest';

import contract from '../../src-tauri/tests/fixtures/contract/themes.json';
import type { IpcError } from '../lib/ipc/types/IpcError';
import { MAX_BYTES, MAX_FILES, MOCK_THEMES_DIR, MockThemes, fileName, type VibrancyMode } from './mock-themes';

type Content = string | { hex: string } | { fill: string; bytes: number };
interface ExpectFile {
  file: string;
  bytes: number;
  text: Content | null;
  error: string | null;
}
const table = contract as unknown as {
  max_bytes: number;
  max_files: number;
  file_names: { source: string; file: string }[];
  refusals: { codes: string[]; messages: Record<string, string> };
  list: { name: string; files: Record<string, Content | null> | null; many?: number; expect?: ExpectFile[]; expect_count?: number; expect_last?: string }[];
  import: {
    name: string;
    files: Record<string, Content | null> | null;
    replace?: boolean;
    source: { name: string; content?: Content; relative?: boolean; absent?: boolean; dir?: boolean };
    expect: { file?: ExpectFile; names?: string[]; after?: Record<string, Content>; removed_after?: Record<string, Content>; error?: { kind: string; code?: string } };
  }[];
  remove: {
    name: string;
    files: Record<string, Content | null> | null;
    file: string;
    expect: { names?: string[]; removed?: string[]; removed_after?: Record<string, Content>; error?: { kind: string; code?: string } };
  }[];
};

function bytesOf(c: Content): Uint8Array {
  if (typeof c === 'string') return new TextEncoder().encode(c);
  if ('hex' in c) return Uint8Array.from(c.hex.split(/\s+/).filter(Boolean).map((h) => parseInt(h, 16)));
  return new TextEncoder().encode(c.fill.repeat(c.bytes));
}
const textOf = (c: Content | null) => (c === null ? null : new TextDecoder('utf-8', { ignoreBOM: true }).decode(bytesOf(c)));

function entryOf(c: Content): { text?: string; bytes: number; error?: 'not_utf8' } {
  const bytes = bytesOf(c);
  try {
    return { text: new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes), bytes: bytes.length };
  } catch {
    return { bytes: bytes.length, error: 'not_utf8' };
  }
}

function folder(m: MockThemes, files: Record<string, Content | null> | null, many = 0) {
  const list: Parameters<MockThemes['setFiles']>[0] = [];
  for (const [path, content] of Object.entries(files ?? {})) {
    if (path.endsWith('/')) list.push({ file: path.slice(0, -1), dir: true });
    else if (!path.includes('/')) list.push({ file: path, ...entryOf(content!) });
  }
  for (let i = 0; i < many; i++) list.push({ file: `many-${String(i).padStart(3, '0')}.json`, text: '{}' });
  m.setFiles(list);
}

const messages = table.refusals.messages;
const fresh = () => new MockThemes(messages);
const refusalOf = (fn: () => unknown): IpcError => {
  try {
    fn();
  } catch (e) {
    return e as IpcError;
  }
  throw new Error('expected a refusal');
};
const listed = (m: MockThemes) => m.list().files.map((f) => f.file);

describe('mock themes: the shared table', () => {
  it('keeps the limits of the contract', () => {
    expect(MAX_BYTES).toBe(table.max_bytes);
    expect(MAX_FILES).toBe(table.max_files);
  });

  it('has cases to run', () => {
    expect([table.file_names.length, table.list.length, table.import.length, table.remove.length].every((n) => n > 0)).toBe(true);
  });

  it.each(table.file_names)('names the copy of $source $file', ({ source, file }) => {
    expect(fileName(source)).toBe(file);
  });

  it.each(table.list)('lists: $name', (c) => {
    const m = fresh();
    folder(m, c.files, c.many);
    const got = m.list().files;
    if (c.expect_count !== undefined) {
      expect(got).toHaveLength(c.expect_count);
      expect(got.at(-1)!.file).toBe(c.expect_last);
      return;
    }
    expect(got.map((f) => ({ ...f, text: f.text }))).toEqual(c.expect!.map((e) => ({ file: e.file, bytes: e.bytes, text: textOf(e.text), error: e.error })));
  });

  it.each(table.import)('imports: $name', (c) => {
    const m = fresh();
    folder(m, c.files);
    const src = c.source;
    const path = src.relative ? src.name : `/host/${src.name}`;
    if (!src.relative && !src.absent) {
      if (src.dir) m.hostFile(path, '', { dir: true });
      else {
        const e = entryOf(src.content!);
        m.hostFile(path, e.text ?? '', { bytes: e.bytes, notUtf8: e.error === 'not_utf8' });
      }
    }
    const want = c.expect;
    if (want.error) {
      const files = JSON.stringify(m.dump().files);
      const e = refusalOf(() => m.import(path, c.replace));
      expect(e.kind).toBe(want.error.kind);
      if (want.error.code) expect(e.message).toBe(messages[want.error.code]);
      expect(JSON.stringify(m.dump().files), 'a refused import changes nothing').toBe(files);
      return;
    }
    const before = JSON.stringify(m.dump().host);
    const got = m.import(path, c.replace);
    expect(got).toEqual({ file: want.file!.file, bytes: want.file!.bytes, text: textOf(want.file!.text), error: want.file!.error });
    expect(listed(m)).toEqual(want.names);
    for (const [name, content] of Object.entries(want.after ?? {})) {
      const f = m.files.get(name)!;
      expect(f.bytes ?? new TextEncoder().encode(f.text ?? '').length).toBe(bytesOf(content).length);
      if (typeof content === 'string') expect(f.text).toBe(content);
    }
    expect(Object.fromEntries([...m.removed].map(([k, e]) => [k, e.text])), 'removed/').toEqual(Object.fromEntries(Object.entries(want.removed_after ?? {}).map(([k, c]) => [k, textOf(c)])));
    expect(JSON.stringify(m.dump().host), 'the source is never changed').toBe(before);
  });

  it.each(table.remove)('removes: $name', (c) => {
    const m = fresh();
    folder(m, c.files);
    const want = c.expect;
    if (want.error) {
      const e = refusalOf(() => m.remove(c.file));
      expect(e.kind).toBe(want.error.kind);
      if (want.error.code) expect(e.message).toBe(messages[want.error.code]);
      return;
    }
    expect(m.remove(c.file).files.map((f) => f.file)).toEqual(want.names);
    expect([...m.removed.keys()].sort()).toEqual(want.removed ?? []);
    for (const [name, content] of Object.entries(want.removed_after ?? {})) expect(m.removed.get(name)?.text).toBe(textOf(content));
  });
});

describe('mock themes: the folder', () => {
  const j = (file: string, text = '{}') => ({ file, text });

  it('lists only *.json names, not hidden, not links, sorted by lowercase name', () => {
    const m = fresh();
    m.setFiles([j('b.json'), j('A.JSON'), j('.hidden.json'), j('x.txt'), j('x.json.bak'), { file: 'link.json', link: true, text: '{}' }, j('a.json')]);
    const l = m.list();
    expect(l.dir).toBe(MOCK_THEMES_DIR);
    expect(l.files.map((f) => f.file)).toEqual(['A.JSON', 'a.json', 'b.json']);
  });

  it('lists the first 100 by name', () => {
    const m = fresh();
    m.setFiles(Array.from({ length: 130 }, (_, i) => j(`t${String(i).padStart(3, '0')}.json`)));
    const files = m.list().files;
    expect(files).toHaveLength(MAX_FILES);
    expect(files[0].file).toBe('t000.json');
    expect(files.at(-1)!.file).toBe('t099.json');
  });

  it('measures bytes as UTF-8 and strips a leading BOM from the text', () => {
    const m = fresh();
    m.setFiles([j('a.json', '\uFEFF{"é":1}')]);
    const f = m.list().files[0];
    expect(f.text).toBe('{"é":1}');
    expect(f.bytes).toBe(3 + 8);
    expect(f.error).toBeNull();
  });

  it('marks a file over 65,536 bytes too_large and gives no text', () => {
    const m = fresh();
    m.setFiles([{ file: 'big.json', text: '{}', bytes: 70_000 }, { file: 'edge.json', text: '{}', bytes: MAX_BYTES }]);
    const [big, edge] = m.list().files;
    expect(big).toEqual({ file: 'big.json', bytes: 70_000, text: null, error: 'too_large' });
    expect(edge.error).toBeNull();
  });

  it('passes a preset error through', () => {
    const m = fresh();
    m.setFiles([{ file: 'bad.json', error: 'not_utf8', bytes: 12 }]);
    expect(m.list().files[0]).toEqual({ file: 'bad.json', bytes: 12, text: null, error: 'not_utf8' });
  });
});

describe('mock themes: theme_import', () => {
  it('refuses in the order of Rust and with the contract messages', () => {
    const m = fresh();
    m.hostFile('/h/dir.json', '', { dir: true });
    m.hostFile('/h/notes.txt', 'x');
    m.hostFile('/h/big.json', '{}', { bytes: MAX_BYTES + 1 });
    m.hostFile('/h/latin.json', '\xe9', { notUtf8: true });
    m.hostFile('C:\\Users\\w\\ok.json', '{}');
    expect(refusalOf(() => m.import('rel/a.json')).message).toBe(messages.not_absolute);
    expect(refusalOf(() => m.import('/h/none.json')).kind).toBe('not_found');
    expect(refusalOf(() => m.import('/h/dir.json'))).toEqual({ kind: 'invalid', message: messages.not_file });
    expect(refusalOf(() => m.import('/h/notes.txt')).message).toBe(messages.not_json_ext);
    expect(refusalOf(() => m.import('/h/big.json')).message).toBe(messages.too_large);
    expect(refusalOf(() => m.import('/h/latin.json')).message).toBe(messages.not_utf8);
    expect(m.import('C:\\Users\\w\\ok.json').file).toBe('ok.json');
  });

  it('copies under the cleaned name, replaces a file of that name only when asked, and returns it listed', () => {
    const m = fresh();
    m.hostFile('/h/Sea Glass.json', '{"a":1}');
    expect(m.import('/h/Sea Glass.json')).toEqual({ file: 'sea-glass.json', bytes: 7, text: '{"a":1}', error: null });
    m.hostFile('/h/sea glass.JSON', '{"a":22}');
    expect(refusalOf(() => m.import('/h/sea glass.JSON'))).toEqual({ kind: 'already_exists', message: `already exists: ${MOCK_THEMES_DIR}/sea-glass.json` });
    expect(m.list().files[0].text).toBe('{"a":1}');
    expect(m.import('/h/sea glass.JSON', true).text).toBe('{"a":22}');
    expect(m.list().files).toHaveLength(1);
    expect(m.import('/h/sea glass.JSON').text).toBe('{"a":22}');
  });
});

describe('mock themes: theme_remove', () => {
  const m = () => {
    const x = fresh();
    x.setFiles([{ file: 'a.json', text: '{}' }, { file: 'l.json', text: '{}', link: true }]);
    return x;
  };

  it('moves the file to removed/ and returns the listing', () => {
    const x = m();
    expect(x.remove('a.json').files).toEqual([]);
    expect([...x.removed.keys()]).toEqual(['a.json']);
  });

  it.each(['../x.json', 'a/b.json', 'a\\b.json', 'C:x.json', 'x\0.json', '.', '..', '.hidden.json', 'x.txt', 'l.json'])('refuses %j as bad_file', (name) => {
    expect(refusalOf(() => m().remove(name))).toEqual({ kind: 'invalid', message: messages.bad_file });
  });

  it('answers not_found for a missing file', () => {
    expect(refusalOf(() => m().remove('nope.json')).kind).toBe('not_found');
  });
});

describe('mock themes: persistence', () => {
  it('survives a dump and restore (a page reload)', () => {
    const a = fresh();
    a.setFiles([{ file: 'a.json', text: '{}' }]);
    a.hostFile('/h/b.json', '{}');
    a.vibrancy = 'mica';
    const b = fresh();
    b.restore(JSON.parse(JSON.stringify(a.dump())));
    expect(b.list().files.map((f) => f.file)).toEqual(['a.json']);
    expect(b.import('/h/b.json').file).toBe('b.json');
    expect(b.vibrancy).toBe('mica');
  });
});

describe('mock window material: window_vibrancy_set', () => {
  const table: [VibrancyMode, string, { applied: string; reason: string | null }][] = [
    ['mica', 'mica', { applied: 'mica', reason: null }],
    ['mica', 'acrylic', { applied: 'acrylic', reason: null }],
    ['acrylic', 'mica', { applied: 'acrylic', reason: null }],
    ['vibrancy', 'mica', { applied: 'vibrancy', reason: null }],
    ['none', 'mica', { applied: 'none', reason: 'unsupported' }],
    ['fail', 'mica', { applied: 'none', reason: 'failed: mock' }],
    ['transparency_off', 'mica', { applied: 'none', reason: 'transparency_off' }],
    ['mica', 'none', { applied: 'none', reason: null }],
    ['none', 'none', { applied: 'none', reason: null }],
    ['fail', 'none', { applied: 'none', reason: null }],
  ];
  it.each(table)('mode %s, effect %s', (mode, effect, want) => {
    const m = fresh();
    m.vibrancy = mode;
    expect(m.setVibrancy(effect, true)).toEqual(want);
  });
});
