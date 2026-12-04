import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { hashBody } from '../../dev/mock-backend';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { clipAfter, clipBefore, search, SEARCH_DEBOUNCE_MS } from './search.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;

const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await vi.advanceTimersByTimeAsync(0);
};

beforeEach(async () => {
  vi.useFakeTimers();
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
  backend.calls.length = 0;
});

afterEach(() => {
  search.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('search store', () => {
  it('searches 250 ms after the last keystroke, once', async () => {
    search.text = 'f';
    search.schedule();
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 50);
    search.text = 'ferry';
    search.schedule();
    await vi.advanceTimersByTimeAsync(SEARCH_DEBOUNCE_MS - 1);
    expect(backend.callsOf('search')).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(1);
    await settle();
    expect(backend.callsOf('search')).toEqual([
      { query: { text: 'ferry', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } } },
    ]);
    expect(search.total).toBe(1);
    expect(search.summary).toBe('1 match in 1 scene');
  });

  it('flushes dirty buffers before searching', async () => {
    await binder.select('s1');
    editorSession.markDirty('s1');
    search.text = 'ferry';
    await search.run();
    const cmds = backend.calls.map((c) => c.cmd).filter((c) => c === 'doc_write' || c === 'search');
    expect(cmds).toEqual(['doc_write', 'search']);
  });

  it('checks a regex first; a bad one is an inline error and never reaches search', async () => {
    search.regex = true;
    search.text = '(unclosed';
    await search.run();
    expect(backend.callsOf('regex_check')).toEqual([{ pattern: '(unclosed' }]);
    expect(backend.callsOf('search')).toHaveLength(0);
    expect(search.error).toBeTruthy();
    expect(search.results).toBeNull();
    search.text = 'fe(r+)y';
    await search.run();
    expect(search.error).toBeNull();
    expect(search.total).toBe(1);
  });

  it('builds the query from the toggles, fields and scope', () => {
    search.text = 'x';
    search.matchCase = true;
    search.wholeWord = true;
    search.alsoTitle = true;
    search.scope = 'folder:ch1';
    expect(search.query).toEqual({ text: 'x', regex: false, case: true, whole_word: true, fields: ['title', 'body'], scope: { kind: 'folders', ids: ['ch1'] } });
    search.scope = 'collection:needsrev';
    search.alsoTitle = false;
    search.alsoSynopsis = true;
    expect(search.query.scope).toEqual({ kind: 'collection', id: 'needsrev' });
    expect(search.query.fields).toEqual(['synopsis', 'body']);
  });

  it('with a replacement typed, previews it', async () => {
    search.text = 'ferry';
    search.replaceMode = true;
    search.replacement = 'boat';
    await search.run();
    expect(backend.callsOf('replace_preview')).toHaveLength(1);
    expect(search.results?.docs[0].hits[0].replacement).toBe('boat');
  });

  it('replace all: flushes, applies, reloads open buffers, refreshes, and offers Undo (a project restore)', async () => {
    await binder.select('s1');
    search.text = 'ferry';
    search.replaceMode = true;
    search.replacement = 'boat';
    await search.run();
    expect(await search.replace(null)).toBe(true);
    expect(backend.bodies.get('s1')).toBe('The boat was late.');
    expect(editorSession.bodyOf('s1')).toBe('The boat was late.');
    expect(editorSession.docs.s1.dirty).toBe(false);
    expect(search.undo?.checkpoint.reason).toBe('before_replace');
    expect(search.total).toBe(0);
    expect(await search.undoReplace()).toBe(true);
    expect(backend.callsOf('history_restore').at(-1)).toEqual({ id: null, version: expect.any(String) });
    expect(backend.bodies.get('s1')).toBe('The ferry was late.');
    expect(editorSession.bodyOf('s1')).toBe('The ferry was late.');
    expect(search.undo).toBeNull();
  });

  it('review fix (M6b): Undo reads Research and the rounds again (the restore sends no event)', async () => {
    search.text = 'ferry';
    search.replaceMode = true;
    search.replacement = 'boat';
    await search.run();
    expect(await search.replace(null)).toBe(true);
    const lists = backend.callsOf('research_list').length;
    const statuses = backend.callsOf('revision_status').length;
    expect(await search.undoReplace()).toBe(true);
    expect(backend.callsOf('research_list')).toHaveLength(lists + 1);
    expect(backend.callsOf('revision_status')).toHaveLength(statuses + 1);
  });

  it('with nothing pending (no checkpoint), Undo restores the version before the replace', async () => {
    backend.editOnDisk('s2', 'Lanterns on the water. A note.');
    const before = await backend.addVersion('checkpoint', { reason: 'idle' });
    search.text = 'ferry';
    search.replaceMode = true;
    search.replacement = 'boat';
    await search.run();
    expect(await search.replace(null)).toBe(true);
    expect(search.undo?.checkpoint.id).toBe(before.id);
    expect(await search.undoReplace()).toBe(true);
    expect(backend.bodies.get('s1')).toBe('The ferry was late.');
  });

  it('replace one sends that hit only', async () => {
    backend.editOnDisk('s2', 'ferry and ferry');
    search.text = 'ferry';
    search.replaceMode = true;
    search.replacement = 'boat';
    await search.run();
    const hit = search.results!.docs.find((d) => d.id === 's2')!.hits[1];
    await search.replace([{ doc: 's2', field: 'body', start: hit.start, end: hit.end }]);
    expect(backend.bodies.get('s2')).toBe('ferry and boat');
  });

  it('Undo is withdrawn once anything changed after the replace, and on hide', async () => {
    await binder.select('s1');
    search.text = 'ferry';
    search.replaceMode = true;
    search.replacement = 'boat';
    await search.run();
    expect(await search.replace(null)).toBe(true);
    expect(search.undo).not.toBeNull();
    backend.calls.length = 0;
    const s2 = backend.bodies.get('s2')!;
    await backend.handle('doc_write', {
      id: 's2',
      body: `${s2} More.`,
      baseHash: hashBody(s2),
    });
    expect(await search.undoReplace()).toBe(false);
    expect(backend.callsOf('history_restore')).toHaveLength(0);
    expect(search.undo).toBeNull();
    expect(backend.bodies.get('s2')).toBe(`${s2} More.`);
    backend.editOnDisk('s1', 'The ferry was late.');
    await search.run();
    await search.replace(null);
    const u = search.undo!;
    search.onCommitted(u.checkpoint);
    search.onCommitted(u.version!);
    expect(search.undo).toBe(u);
    backend.editOnDisk('s2', 'Lanterns on the water. Another note.');
    search.onCommitted(await backend.addVersion('checkpoint', { reason: 'idle' }));
    expect(search.undo).toBeNull();
    backend.editOnDisk('s1', 'The ferry was late.');
    await search.run();
    await search.replace(null);
    expect(search.undo).not.toBeNull();
    search.hide();
    expect(search.undo).toBeNull();
  });

  it('an empty replacement deletes the matches once the replace field is used', async () => {
    backend.editOnDisk('s2', 'one [TK] two');
    search.text = '[TK] ';
    await search.run();
    expect(backend.callsOf('replace_preview')).toHaveLength(0);
    search.replaceMode = true;
    await search.run();
    expect(backend.callsOf('replace_preview')).toEqual([expect.objectContaining({ replacement: '' })]);
    expect(await search.replace(null)).toBe(true);
    expect(backend.bodies.get('s2')).toBe('one two');
  });

  it('a hit in a scene with unsaved typing is searched again before it opens', async () => {
    await binder.select('s1');
    search.text = 'ferry';
    await search.run();
    const hit = search.results!.docs.find((d) => d.id === 's1')!.hits[0];
    expect(await search.fresh('s1', hit)).toBe(hit);
    editorSession.markDirty('s1');
    (editorSession as unknown as { stateOf(id: string): unknown }).stateOf('s1');
    const before = backend.callsOf('search').length;
    const again = await search.fresh('s1', hit);
    expect(backend.callsOf('search').length).toBe(before + 1);
    expect(again).toEqual(search.results!.docs.find((d) => d.id === 's1')!.hits[0]);
  });

  it('an empty find clears the results without a call', async () => {
    search.text = '';
    await search.run();
    expect(backend.calls).toHaveLength(0);
    expect(search.results).toBeNull();
  });
});

describe('context clipping', () => {
  it('cuts long context at a word, with an ellipsis', () => {
    const long = 'a'.repeat(5) + ' ' + 'word '.repeat(7);
    expect(clipBefore('short one')).toBe('short one');
    expect(clipBefore(long).startsWith('…word')).toBe(true);
    expect(clipAfter('the closing hour like a rumour, and on it goes')).toBe('the closing hour like a rumour, and on it…');
    expect(clipAfter('駅'.repeat(45))).toBe(`${'駅'.repeat(45)}…`);
  });
});
