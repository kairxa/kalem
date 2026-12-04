import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { EditorState } from '@codemirror/state';
import { codexRanges } from '../editor/extensions/codex';
import { compartments, editorExtensions, editorMode, registerView } from '../editor/setup';
import { makeView } from '../test/dom';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { codex, foldName, inkOf, MENTIONS_MS, sortEntries } from './codex.svelte';
import { connectBackend } from './backend';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';
import type { CodexEntry } from '../ipc';

let backend: TestBackend;
const flush = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
};
const cmds = () => backend.calls.map((c) => c.cmd);

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend();
  backend.addEntry('mara0001', 'character', 'Mara Kisaragi', [{ text: 'Mara', case: 'auto', disabled: false }], { summary: 'Back after eleven years.' });
  backend.addEntry('shio0001', 'place', 'Shiomi Harbour', [{ text: 'Shiomi', case: 'auto', disabled: false }]);
  backend.bodies.set('s1', 'Mara stood in Shiomi. Mara waited for Tokio.');
  backend.install();
  ui.reset();
  editorSession.configure(() => editorExtensions());
  await project.open('/home/me/lantern');
  await flush();
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  codex.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('codex store', () => {
  it('loads the list and the patterns on project open, and resets on close', async () => {
    expect(codex.entries.map((e) => e.id)).toEqual(['mara0001', 'shio0001']);
    expect(codex.patterns.map((p) => p.text)).toEqual(['Shiomi Harbour', 'Mara Kisaragi', 'Shiomi', 'Mara']);
    expect(cmds()).toContain('codex_patterns');
    await project.close();
    expect(codex.entries).toEqual([]);
    expect(codex.patterns).toEqual([]);
  });

  it('a new entry decorates the open scene at once: no doc_read, caret and text kept', async () => {
    const view = makeView();
    const unregister = registerView(view);
    editorSession.attach(view);
    await editorSession.open('s1');
    view.dispatch({ selection: { anchor: 5 } });
    const marks = () => {
      const out: string[] = [];
      codexRanges(view).between(0, view.state.doc.length, (f, t, d) => void out.push(`${view.state.sliceDoc(f, t)}:${d.spec.entryId}`));
      return out;
    };
    expect(marks()).toEqual(['Mara:mara0001', 'Shiomi:shio0001', 'Mara:mara0001']);
    backend.calls = [];
    const id = await codex.create('character', 'Tokio', [], null);
    expect(id).toBeTruthy();
    expect(marks()).toContain(`Tokio:${id}`);
    await flush();
    expect(cmds()).not.toContain('doc_read');
    expect(cmds()).not.toContain('doc_write');
    expect(view.state.selection.main.head).toBe(5);
    expect(editorSession.bodyOf('s1')).toBe('Mara stood in Shiomi. Mara waited for Tokio.');
    unregister();
    view.destroy();
  });

  it('cached states not on screen take the new patterns too', async () => {
    const view = makeView();
    editorSession.attach(view);
    await editorSession.open('s1');
    await editorSession.open('s2');
    await codex.create('item', 'Lanterns', [], null);
    const cached = editorSession.stateOf('s1')!;
    expect(compartments.codex.get(cached)).toBe(editorMode.codex);
    view.destroy();
  });

  it('M7b: a summary changes no pattern (no codex_patterns); an alias or linking off does', async () => {
    backend.calls = [];
    expect(await codex.set('mara0001', { summary: 'Back for Obon.' })).toBe(true);
    expect(cmds()).toEqual(['codex_set']);
    backend.calls = [];
    expect(await codex.set('mara0001', { aliases: [{ text: 'Lamplighter', case: 'auto', disabled: false }] })).toBe(true);
    expect(cmds()).toEqual(['codex_set', 'codex_patterns']);
    backend.calls = [];
    expect(await codex.set('mara0001', { link: false })).toBe(true);
    expect(cmds()).toEqual(['codex_set', 'codex_patterns']);
    expect(codex.patterns.some((p) => p.entry_id === 'mara0001')).toBe(false);
  });

  it('sets a key with one codex_set and keeps the list sorted', async () => {
    backend.calls = [];
    expect(await codex.set('mara0001', { kind: 'place' })).toBe(true);
    expect(cmds()).toEqual(['codex_set']);
    expect(codex.entries.map((e) => [e.id, e.kind])).toEqual([
      ['mara0001', 'place'],
      ['shio0001', 'place'],
    ]);
  });

  it('renames through node_rename and refreshes the list', async () => {
    await codex.rename('mara0001', '  Mara  Asano ');
    await flush();
    expect(backend.calls.find((c) => c.cmd === 'node_rename')?.args).toEqual({ id: 'mara0001', title: 'Mara  Asano' });
    expect(codex.find('mara0001')?.title).toBe('Mara  Asano');
  });

  it('trashes and restores an entry (Trash lists it; the Codex gets it back)', async () => {
    expect(await codex.trash('shio0001')).toBe(true);
    expect(codex.find('shio0001')).toBeNull();
    expect(binder.tree?.trash.map((n) => [n.id, n.trashed_from])).toEqual([['shio0001', 'codex-place']]);
    await binder.restore('shio0001');
    await flush();
    expect(codex.find('shio0001')?.title).toBe('Shiomi Harbour');
  });

  it('caches mentions and refreshes the cached ones on MENTIONS_UPDATED', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const off = await connectBackend();
    await codex.ensureMentions('mara0001');
    expect(codex.mentions.mara0001).toEqual([{ doc: 's1', title: 'Platform', path: 'manuscript/Chapter 1/Platform.md', count: 2, first_start: 0, first_end: 4 }]);
    backend.calls = [];
    await codex.ensureMentions('mara0001');
    expect(cmds()).toEqual([]);
    backend.bodies.set('s3', 'Mara again.');
    await emit('kalem://mentions-updated', { entries: ['mara0001', 'shio0001'] });
    await flush();
    vi.advanceTimersByTime(MENTIONS_MS);
    await flush();
    expect(backend.calls.filter((c) => c.cmd === 'mentions').map((c) => c.args.entryId)).toEqual(['mara0001']);
    expect(codex.mentions.mara0001.map((m) => m.doc)).toEqual(['s1', 's3']);
    off();
    vi.useRealTimers();
  });

  it('CODEX_CHANGED replaces the list and the marks', async () => {
    const off = await connectBackend();
    const list: CodexEntry[] = [{ id: 'kaia0001', kind: 'character', title: 'Kai', aliases: [], summary: null, tint: 'ai', meta: {}, path: 'codex/characters/Kai.md', link: true, family: [], name: null }];
    backend.mock.externalCodexEdit('codex/characters/Mara Kisaragi.md', null);
    backend.mock.externalCodexEdit('codex/places/Shiomi Harbour.md', null);
    backend.mock.externalCodexEdit('codex/characters/Kai.md', '---\nid: kaia0001\ntitle: Kai\ntint: ai\n---\n');
    await emit('kalem://codex-changed', list);
    await flush();
    expect(codex.entries.map((e) => e.id)).toEqual(['kaia0001']);
    expect(codex.patterns.map((p) => p.text)).toEqual(['Kai']);
    off();
  });

  it('review fix: an orphaned entry buffer saves again when CODEX_CHANGED lists its file again', async () => {
    await editorSession.open('mara0001');
    editorSession.markDirty('mara0001');
    await editorSession.external({ kind: 'doc_removed', id: 'mara0001' });
    expect(editorSession.docs.mara0001.orphan).toBe(true);
    codex.replace(await backend.call<CodexEntry[]>('codex_list'));
    expect(editorSession.docs.mara0001.orphan).toBe(false);
    expect(editorSession.docs.mara0001.error).toBe(null);
  });

  it('M7b review fix: a Contents filter lets go when an entry of another kind is made or moved, never for its own kind', async () => {
    codex.filter = 'place';
    await codex.create('place', 'The Pier');
    expect(codex.filter).toBe('place');
    await codex.create('character', 'Ren');
    expect(codex.filter).toBeNull();
    codex.filter = 'place';
    await codex.set('shio0001', { kind: 'item' });
    expect(codex.filter).toBeNull();
    codex.filter = 'place';
    codex.adopt(codex.entries);
    expect(codex.filter).toBeNull();
    codex.filter = 'place';
    await codex.set('shio0001', { summary: 'Salt.' });
    expect(codex.filter).toBe('place');
  });

  it('a failed create is toasted and returns null', async () => {
    backend.m4Fail.set('codex_create', { kind: 'invalid', message: 'blank title' });
    expect(await codex.create('character', ' ', [], null)).toBeNull();
    expect(ui.toasts.at(-1)?.kind).toBe('error');
  });
});

describe('helpers', () => {
  it('sorts like codex_list: kind, then title case-insensitively, then id', () => {
    const e = (id: string, kind: CodexEntry['kind'], title: string): CodexEntry => ({ id, kind, title, aliases: [], summary: null, tint: null, meta: {}, path: '', link: true, family: [], name: null });
    expect(sortEntries([e('3', 'item', 'a'), e('2', 'character', 'b'), e('1', 'character', 'B'), e('0', 'place', 'a')]).map((x) => x.id)).toEqual(['1', '2', '0', '3']);
  });

  it('folds case and macrons for name clashes', () => {
    expect(foldName(' Satō  Yūki ')).toBe('sato yuki');
    expect(foldName('ŌNO')).toBe('ono');
  });

  it('finds a clash with a title or an enabled alias', () => {
    expect(codex.clash('mara')?.id).toBe('mara0001');
    expect(codex.clash('Shiomi harbour')?.id).toBe('shio0001');
    expect(codex.clash('Nobody')).toBeNull();
  });

  it("an entry's ink: its tint, else its kind's", () => {
    expect(inkOf({ kind: 'place', tint: null })).toBe('koke');
    expect(inkOf({ kind: 'place', tint: 'shu' })).toBe('shu');
  });
});

describe('a view without the store', () => {
  it('new states start with the current codex extension', () => {
    const state = EditorState.create({ extensions: editorExtensions() });
    expect(compartments.codex.get(state)).toBe(editorMode.codex);
  });
});
