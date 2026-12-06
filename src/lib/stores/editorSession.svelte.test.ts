import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorSelection } from '@codemirror/state';
import { undo } from '@codemirror/commands';
import { EditorView } from '@codemirror/view';
import '../test/dom';
import { codemirror } from '../editor/codemirror';
import { editorMode, setParagraphStyle } from '../editor/setup';
import { TestBackend } from '../test/mock-adapter';
import { hashBody as hashOf } from '../../dev/mock-backend';
import { ipc, KalemError, type DocRead } from '../ipc';
import { AUTOSAVE_MAX_MS, AUTOSAVE_MS, DISCARD_WINDOW_MS, EditorSession, SECURE_MS, UNSAVED_AFTER, saveErrorOf } from './editorSession.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
let session: EditorSession;
let view: EditorView;
let host: HTMLElement;
let action: { destroy(): void };

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await vi.advanceTimersByTimeAsync(0);
};

function type(text: string) {
  const end = view.state.doc.length;
  view.dispatch({ changes: { from: end, insert: text }, selection: { anchor: end + text.length } });
}

beforeEach(async () => {
  vi.useFakeTimers();
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  await backend.openSeed();
  session = new EditorSession();
  host = document.createElement('div');
  document.body.append(host);
  action = codemirror(host, session) as { destroy(): void };
  view = EditorView.findFromDOM(host.querySelector('.cm-editor') as HTMLElement)!;
  ui.reset();
});

afterEach(() => {
  session.reset();
  action.destroy();
  host.remove();
  clearMocks();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe('state cache', () => {
  it('shows the cached destination in the same turn and preserves its cursor during revalidation', async () => {
    await session.open('s1');
    view.dispatch({ selection: EditorSelection.cursor(4) });
    await session.open('s2');
    let release!: () => void;
    backend.readGate = new Promise((resolve) => (release = resolve));

    const opening = session.open('s1', { holdInput: true });
    expect(session.activeId).toBe('s1');
    expect(view.state.selection.main.head).toBe(4);
    expect(view.state.sliceDoc()).toBe('The ferry was late.');
    release();
    await opening;
  });

  it('keeps one EditorState per doc so undo and selection survive switches', async () => {
    await session.open('s1');
    expect(view.state.doc.toString()).toBe('The ferry was late.');
    type(' Again.');
    view.dispatch({ selection: EditorSelection.cursor(4) });

    await session.open('s2');
    expect(view.state.doc.toString()).toBe('Lanterns on the water.');

    await session.open('s1');
    expect(view.state.doc.toString()).toBe('The ferry was late. Again.');
    expect(view.state.selection.main.head).toBe(4);
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('The ferry was late.');
    expect(backend.callsOf('doc_read').map((a) => a.id)).toEqual(['s1', 's2']);
  });

  it('flushes the previous doc on switch', async () => {
    await session.open('s1');
    type('!');
    await session.open('s2');
    await settle();
    expect(backend.callsOf('doc_write')).toEqual([{ id: 's1', body: 'The ferry was late.!', baseHash: hashOf('The ferry was late.') }]);
    expect(session.docs.s1.dirty).toBe(false);
  });

  it('a cached state swapped in takes the current paragraph style; no IPC, no dirty (P1 #3)', async () => {
    await session.open('s1');
    await session.open('s2');
    const calls = backend.calls.length;
    try {
      setParagraphStyle('spaced');
      expect(view.dom.dataset.paragraphs).toBe('spaced');
      await session.open('s1');
      expect(view.dom.dataset.paragraphs).toBe('spaced');
      expect(view.state.sliceDoc()).toBe('The ferry was late.');
      expect(session.docs.s1.dirty).toBe(false);
      await settle();
      expect(backend.calls.slice(calls).filter((c) => !['doc_write', 'doc_read'].includes(c.cmd))).toEqual([]);
    } finally {
      setParagraphStyle('book');
    }
    expect(editorMode.paragraphs).toBe('book');
  });

  it('close() forgets a doc and empties the view', async () => {
    await session.open('s1');
    session.close('s1');
    expect(session.activeId).toBeNull();
    expect(session.isOpen('s1')).toBe(false);
    expect(view.state.doc.length).toBe(0);
  });
});

describe('held scene input', () => {
  it('a pending scene read can hand held input to a cached scene before its revalidation', async () => {
    await session.open('s1');
    view.dispatch({ selection: EditorSelection.cursor(4) });
    await session.open('s2');
    view.focus();
    let release!: () => void;
    backend.readGate = new Promise((resolve) => (release = resolve));
    const slow = session.open('s3', { holdInput: true });
    view.contentDOM.dispatchEvent(new InputEvent('beforeinput', {
      data: 'late ', inputType: 'insertText', bubbles: true, cancelable: true,
    }));

    const cached = session.open('s1', { holdInput: true });
    expect(view.state.sliceDoc()).toBe('The late ferry was late.');
    expect(session.bodyOf('s2')).toBe('Lanterns on the water.');
    release();
    await Promise.all([slow, cached]);
    expect(session.activeId).toBe('s1');
  });

  it('reset drops held edits even if their read resolves in the next project', async () => {
    await session.open('s1');
    view.focus();
    let release!: () => void;
    backend.readGate = new Promise((resolve) => (release = resolve));
    const slow = session.open('s2', { holdInput: true });
    view.contentDOM.dispatchEvent(new InputEvent('beforeinput', {
      data: 'previous project ', inputType: 'insertText', bubbles: true, cancelable: true,
    }));

    session.reset();
    const key = new KeyboardEvent('keydown', { key: 'x', bubbles: true, cancelable: true });
    document.body.dispatchEvent(key);
    expect(key.defaultPrevented).toBe(false);
    backend.readGate = null;
    const next = session.open('s3', { holdInput: true });
    release();
    await Promise.all([slow, next]);
    expect(session.activeId).toBe('s3');
    expect(view.state.sliceDoc()).toBe(backend.bodies.get('s3'));
    expect(backend.callsOf('doc_write')).toEqual([]);
  });
});

describe('autosave', () => {
  it('debounces 1 s after the last change', async () => {
    await session.open('s1');
    type('a');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS - 100);
    type('b');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS - 100);
    expect(backend.callsOf('doc_write')).toHaveLength(0);
    expect(session.docs.s1.save).toBe('dirty');

    await vi.advanceTimersByTimeAsync(100);
    await settle();
    const writes = backend.callsOf('doc_write');
    expect(writes).toHaveLength(1);
    expect(writes[0].body).toBe('The ferry was late.ab');
    expect(session.docs.s1).toMatchObject({ dirty: false, save: 'saved', hash: hashOf('The ferry was late.ab') });
  });

  it('keeps CRLF line endings, so one edit is a one-line change', async () => {
    backend.editOnDisk('s1', 'One.\r\nTwo.\r\nThree.\r\n');
    await session.open('s1');
    view.dispatch({ changes: { from: 'One.\nTwo'.length, insert: '!' } });
    view.dispatch({ changes: { from: view.state.doc.length, insert: 'Four.' } });
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.callsOf('doc_write')[0].body).toBe('One.\r\nTwo!.\r\nThree.\r\nFour.');
  });

  it('reloads an external edit of a CRLF doc in place', async () => {
    backend.editOnDisk('s1', 'One.\r\nTwo.\r\n');
    await session.open('s1');
    backend.editOnDisk('s1', 'One.\r\nTwo, three.\r\n');
    await session.external({ kind: 'doc_modified', id: 's1', hash: hashOf('One.\r\nTwo, three.\r\n') });
    expect(session.bodyOf('s1')).toBe('One.\r\nTwo, three.\r\n');
    expect(view.state.lineBreak).toBe('\r\n');
    expect(session.docs.s1.dirty).toBe(false);
  });

  it('leaves LF and mixed line endings on the default separator', async () => {
    backend.editOnDisk('s1', 'a\r\nb\nc');
    await session.open('s1');
    expect(view.state.lineBreak).toBe('\n');
    expect(view.state.doc.lines).toBe(3);
  });

  it('never saves mid-composition; compositionend saves within the max wait', async () => {
    await session.open('s1');
    session.setComposing(true);
    type('か');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MAX_MS * 2);
    expect(backend.callsOf('doc_write')).toHaveLength(0);
    await session.flush('s1');
    expect(backend.callsOf('doc_write')).toHaveLength(0);
    session.setComposing(false);
    await vi.advanceTimersByTimeAsync(0);
    await settle();
    expect(backend.callsOf('doc_write')).toHaveLength(1);

    session.setComposing(true);
    type('な');
    await vi.advanceTimersByTimeAsync(300);
    session.setComposing(false);
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS - 1);
    expect(backend.callsOf('doc_write')).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1);
    await settle();
    expect(backend.callsOf('doc_write')).toHaveLength(2);
  });

  it('saves at least every AUTOSAVE_MAX_MS while the user keeps typing', async () => {
    await session.open('s1');
    for (let i = 0; i < 20; i++) {
      type('x');
      await vi.advanceTimersByTimeAsync(900);
    }
    await settle();
    expect(backend.callsOf('doc_write')).toHaveLength(6);
    expect(backend.bodies.get('s1')!.length).toBeGreaterThan('The ferry was late.'.length + 15);
  });

  it('does not mark clean on write if the user typed during the save', async () => {
    let open!: () => void;
    backend.writeGate = new Promise((r) => (open = r));
    await session.open('s1');
    type('a');
    const flushing = session.flush('s1');
    await settle();
    type('b');
    open();
    await flushing;
    expect(session.docs.s1.dirty).toBe(true);
    backend.writeGate = null;
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.bodies.get('s1')).toBe('The ferry was late.ab');
    expect(session.docs.s1.dirty).toBe(false);
  });

  it('keeps the buffer dirty on Busy, retries, and shows "not saved" after 3 failures', async () => {
    backend.writeQueue = ['busy', 'busy', 'busy'];
    await session.open('s1');
    type('x');
    for (let i = 1; i <= UNSAVED_AFTER; i++) {
      await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
      await settle();
      expect(session.docs.s1.failures).toBe(i);
      expect(session.docs.s1.dirty).toBe(true);
      expect(session.docs.s1.save).toBe(i < UNSAVED_AFTER ? 'dirty' : 'unsaved');
    }
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(session.docs.s1).toMatchObject({ dirty: false, failures: 0, save: 'saved' });
    expect(backend.bodies.get('s1')).toBe('The ferry was late.x');
  });

  it('on Conflict keeps mine (rewrites with theirs_hash) and shows a toast', async () => {
    await session.open('s1');
    backend.editOnDisk('s1', 'Their version.');
    type('!');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    const writes = backend.callsOf('doc_write');
    expect(writes).toHaveLength(2);
    expect(writes[1].baseHash).toBe(hashOf('Their version.'));
    expect(backend.bodies.get('s1')).toBe('The ferry was late.!');
    expect(session.docs.s1.dirty).toBe(false);
    expect(ui.toasts).toHaveLength(1);
    expect(ui.toasts[0]).toMatchObject({ kind: 'warn' });
    expect(ui.toasts[0].text).toBe('This scene changed in another app too. Kalem kept your version; compare both in History.');
    expect(ui.toasts[0].title).toBe('.kalem/conflicts/Platform.s1.1792634460.theirs.md');
    const opened: string[] = [];
    ui.openConflict = (id) => opened.push(id);
    ui.toasts[0].action!.run();
    expect(opened).toEqual(['Platform.s1.1792634460.theirs.md']);
    ui.openConflict = null;
  });

  it('flushAll writes every dirty doc', async () => {
    await session.open('s1');
    type('1');
    await session.open('s2');
    type('2');
    await session.flushAll();
    await settle();
    expect(backend.bodies.get('s1')).toBe('The ferry was late.1');
    expect(backend.bodies.get('s2')).toBe('Lanterns on the water.2');
  });
});

describe('external changes', () => {
  it('reloads a clean doc quietly, without marking it dirty', async () => {
    await session.open('s1');
    view.dispatch({ selection: EditorSelection.cursor(3) });
    backend.editOnDisk('s1', 'The ferry was very late.');
    await session.external({ kind: 'doc_modified', id: 's1', hash: hashOf('The ferry was very late.') });
    expect(view.state.doc.toString()).toBe('The ferry was very late.');
    expect(view.state.selection.main.head).toBe(3);
    expect(session.docs.s1).toMatchObject({ dirty: false, hash: hashOf('The ferry was very late.') });
    expect(ui.toasts).toHaveLength(0);
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS * 2);
    expect(backend.callsOf('doc_write')).toHaveLength(0);
  });

  it('reloads a clean doc that is cached but not shown', async () => {
    await session.open('s1');
    await session.open('s2');
    backend.editOnDisk('s1', 'Changed.');
    await session.external({ kind: 'doc_modified', id: 's1', hash: hashOf('Changed.') });
    await session.open('s1');
    expect(view.state.doc.toString()).toBe('Changed.');
  });

  it('keeps a dirty doc and both data-safety toasts until closed', async () => {
    await session.open('s1');
    type(' Mine.');
    backend.editOnDisk('s1', 'Theirs.');
    await session.external({ kind: 'doc_modified', id: 's1', hash: hashOf('Theirs.') });
    expect(view.state.doc.toString()).toBe('The ferry was late. Mine.');
    expect(ui.toasts.map((x) => x.kind)).toEqual(['warn']);
    const warning = ui.toasts[0];
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.bodies.get('s1')).toBe('The ferry was late. Mine.');
    expect(ui.toasts[1].title).toContain('conflicts');
    await vi.advanceTimersByTimeAsync(8_000);
    expect(ui.toasts).toHaveLength(2);
    ui.dismiss(warning.id);
    expect(ui.toasts).toHaveLength(1);
  });

  it('ignores our own hash and closes removed docs', async () => {
    await session.open('s1');
    await session.external({ kind: 'doc_modified', id: 's1', hash: hashOf('The ferry was late.') });
    expect(backend.callsOf('doc_read')).toHaveLength(1);
    await session.external({ kind: 'doc_removed', id: 's1' });
    expect(session.activeId).toBeNull();
  });

  it('keeps a dirty buffer whose file was removed, backs it up, and stops saving', async () => {
    await session.open('s1');
    type(' Unsaved paragraph.');
    await session.external({ kind: 'doc_removed', id: 's1' });
    expect(session.isOpen('s1')).toBe(true);
    expect(session.activeId).toBe('s1');
    expect(view.state.doc.toString()).toBe('The ferry was late. Unsaved paragraph.');
    expect(session.docs.s1).toMatchObject({ orphan: true, save: 'unsaved', error: 'missing' });
    expect([...backend.recovered.values()]).toEqual(['The ferry was late. Unsaved paragraph.']);
    expect(ui.toasts.map((x) => x.text).join()).toContain('.kalem/recovery/');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS * 5);
    expect(backend.callsOf('doc_write')).toHaveLength(0);
    expect(session.close('s1')).toBe(true);
  });

  it('an orphan saves again once the file is back (keep mine on conflict)', async () => {
    await session.open('s1');
    type(' Mine.');
    await session.external({ kind: 'doc_removed', id: 's1' });
    backend.editOnDisk('s1', 'Recreated by sync.');
    session.revive('s1');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.bodies.get('s1')).toBe('The ferry was late. Mine.');
    expect(session.docs.s1).toMatchObject({ dirty: false, orphan: false, save: 'saved' });
  });

  it('re-reads a clean cached doc on reopen (a watcher event may have been missed)', async () => {
    await session.open('s1');
    await session.open('s2');
    backend.editOnDisk('s1', 'Edited on the phone.');
    await session.open('s1');
    expect(view.state.doc.toString()).toBe('Edited on the phone.');
    expect(session.docs.s1).toMatchObject({ dirty: false, hash: hashOf('Edited on the phone.') });
    type('!');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.callsOf('doc_write').map((w) => w.baseHash)).toEqual([hashOf('Edited on the phone.')]);
  });
});

describe('never losing a dirty buffer', () => {
  it('close() refuses a dirty buffer unless told to discard', async () => {
    await session.open('s1');
    type('x');
    expect(session.close('s1')).toBe(false);
    expect(session.isOpen('s1')).toBe(true);
    expect(session.close('s1', { discard: true })).toBe(true);
  });

  it('closeAll retries a busy save, then writes a recovery file before letting go', async () => {
    await session.open('s1');
    type(' NEW TEXT');
    backend.writeQueue = Array(20).fill('busy');
    const closing = session.closeAll();
    await vi.advanceTimersByTimeAsync(SECURE_MS + 500);
    expect(await closing).toBe(true);
    expect(backend.callsOf('doc_write').length).toBeGreaterThan(1);
    expect(backend.bodies.get('s1')).toBe('The ferry was late.');
    expect([...backend.recovered.values()]).toEqual(['The ferry was late. NEW TEXT']);
    expect(session.isOpen('s1')).toBe(false);
  });

  it('closeAll saves normally when a retry gets through', async () => {
    await session.open('s1');
    type(' NEW TEXT');
    backend.writeQueue = [{ error: new Error('io') }, 'busy'];
    const closing = session.closeAll();
    await vi.advanceTimersByTimeAsync(SECURE_MS);
    expect(await closing).toBe(true);
    expect(backend.bodies.get('s1')).toBe('The ferry was late. NEW TEXT');
    expect(backend.recovered.size).toBe(0);
  });

  it('closeAll refuses when even the recovery write fails; a second close discards', async () => {
    await session.open('s1');
    type(' NEW TEXT');
    backend.writeQueue = Array(40).fill({ error: { kind: 'io', message: 'disk full (os error 28)' } });
    backend.recoveryQueue = [{ error: { kind: 'io', message: 'disk full' } }];
    let closing = session.closeAll();
    await vi.advanceTimersByTimeAsync(SECURE_MS + 500);
    expect(await closing).toBe(false);
    expect(session.isOpen('s1')).toBe(true);
    expect(view.state.doc.toString()).toBe('The ferry was late. NEW TEXT');
    expect(ui.toasts.find((x) => x.key === 'close-refused')?.text).toContain('“Platform”');

    backend.recoveryQueue = [{ error: { kind: 'io', message: 'disk full' } }];
    closing = session.closeAll();
    await vi.advanceTimersByTimeAsync(SECURE_MS + 500);
    expect(await closing).toBe(true);
    expect(session.isOpen('s1')).toBe(false);
    expect(DISCARD_WINDOW_MS).toBeGreaterThan(SECURE_MS);
  });

  it('a close mid-composition still saves the text', async () => {
    await session.open('s1');
    session.setComposing(true);
    type('か');
    const closing = session.closeAll();
    await vi.advanceTimersByTimeAsync(0);
    expect(await closing).toBe(true);
    expect(backend.bodies.get('s1')).toBe('The ferry was late.か');
  });

  it('a doc_read that lands after reset() does not leak into the new session', async () => {
    let release!: () => void;
    backend.readGate = new Promise((r) => (release = r));
    const opening = session.open('s1');
    await settle();
    session.reset();
    release();
    await opening;
    expect(session.activeId).toBeNull();
    expect(session.docs).toEqual({});
  });
});

describe('save errors', () => {
  it('one keyed toast, backoff retries, and a hint that names the cause', async () => {
    await session.open('s1');
    backend.writeQueue = Array(10).fill({ error: { kind: 'io', message: 'i/o error at x: No space left on device (os error 28)' } });
    type('x');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS + 6000);
    await settle();
    expect(ui.toasts.filter((x) => x.kind === 'error')).toHaveLength(1);
    expect(ui.toasts[0].text).toContain('The disk is full');
    expect(ui.toasts[0].text).not.toContain('os error');
    expect(session.docs.s1).toMatchObject({ save: 'unsaved', error: 'disk_full', dirty: true });
    expect(backend.callsOf('doc_write')).toHaveLength(3);
    backend.writeQueue = [];
    await vi.advanceTimersByTimeAsync(10_000);
    await settle();
    expect(session.docs.s1).toMatchObject({ save: 'saved', error: null, dirty: false });
    expect(ui.toasts.filter((x) => x.kind === 'error')).toHaveLength(0);
  });

  it('sorts errors by cause', () => {
    const io = (m: string) => new KalemError('doc_write', 'io', m);
    expect(saveErrorOf(new KalemError('doc_write', 'busy', 'x'))).toBe('locked');
    expect(saveErrorOf(new KalemError('doc_write', 'not_found', 'x'))).toBe('missing');
    expect(saveErrorOf(io('No space left on device (os error 28)'))).toBe('disk_full');
    expect(saveErrorOf(io('There is not enough space on the disk. (os error 112)'))).toBe('disk_full');
    expect(saveErrorOf(io('Permission denied (os error 13)'))).toBe('permission');
    expect(saveErrorOf(io('Access is denied. (os error 5)'))).toBe('permission');
    expect(saveErrorOf(io('something else'))).toBe('other');
    expect(saveErrorOf('boom')).toBe('other');
  });
});

describe('applyChanges (M3 restore / replace / resolve)', () => {
  it('replaces an open buffer as one undoable step, clean, with the new hash; the next save is written', async () => {
    await session.open('s1');
    type(' Typed.');
    await session.flushAll();
    backend.editOnDisk('s1', 'The ferry was early.');
    await session.applyChanges([{ id: 's1', hash: hashOf('The ferry was early.'), counts: { words: 4, chars: 17 } }]);
    expect(view.state.doc.toString()).toBe('The ferry was early.');
    expect(session.docs.s1).toMatchObject({ dirty: false, save: 'saved', hash: hashOf('The ferry was early.') });
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('The ferry was late. Typed.');
    expect(session.docs.s1.dirty).toBe(true);
    backend.calls.length = 0;
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.callsOf('doc_write')).toEqual([{ id: 's1', body: 'The ferry was late. Typed.', baseHash: hashOf('The ferry was early.') }]);
    expect(session.docs.s1.save).toBe('saved');
  });

  it('a cached (not shown) buffer is replaced too; docs that are not open are not read', async () => {
    await session.open('s1');
    await session.open('s2');
    backend.editOnDisk('s1', 'New one.');
    backend.editOnDisk('s3', 'New three.');
    backend.calls.length = 0;
    await session.applyChanges([
      { id: 's1', hash: hashOf('New one.'), counts: { words: 2, chars: 7 } },
      { id: 's3', hash: hashOf('New three.'), counts: { words: 2, chars: 9 } },
    ]);
    expect(backend.callsOf('doc_read').map((a) => a.id)).toEqual(['s1']);
    expect(session.bodyOf('s1')).toBe('New one.');
    await session.open('s1');
    expect(view.state.doc.toString()).toBe('New one.');
  });
});

describe('applyChanges keeps typing that came after the flush', () => {
  it('rebases the disk change onto it: both survive, the buffer stays dirty and saves on the new base', async () => {
    await session.open('s1');
    await session.flushAll();
    type(' Two more words.');
    backend.editOnDisk('s1', 'The boat was late.');
    await session.applyChanges([{ id: 's1', hash: hashOf('The boat was late.'), counts: { words: 4, chars: 15 } }]);
    expect(view.state.doc.toString()).toBe('The boat was late. Two more words.');
    expect(session.docs.s1).toMatchObject({ dirty: true, hash: hashOf('The boat was late.') });
    backend.calls.length = 0;
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.callsOf('doc_write')).toEqual([{ id: 's1', body: 'The boat was late. Two more words.', baseHash: hashOf('The boat was late.') }]);
    expect(session.docs.s1.save).toBe('saved');
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe('The ferry was late. Two more words.');
  });

  it('rewriting() holds autosave while the command runs, then saves what was typed', async () => {
    await session.open('s1');
    let release!: () => void;
    const done = session.rewriting(
      () =>
        new Promise<void>((r) => {
          release = r;
        }),
    );
    await settle();
    type(' Meanwhile.');
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MAX_MS + 500);
    expect(backend.callsOf('doc_write')).toHaveLength(0);
    release();
    await done;
    await vi.advanceTimersByTimeAsync(AUTOSAVE_MS);
    await settle();
    expect(backend.callsOf('doc_write').map((a) => a.body)).toEqual(['The ferry was late. Meanwhile.']);
  });

  it('dropGone closes the docs a project restore removed, without a save; typing goes to recovery', async () => {
    await session.open('s2');
    await session.open('s1');
    type(' Unsaved.');
    backend.calls.length = 0;
    await session.dropGone((id) => id !== 's1' && id !== 's2');
    expect(session.isOpen('s1') || session.isOpen('s2')).toBe(false);
    expect(session.activeId).toBeNull();
    expect(backend.callsOf('doc_write')).toHaveLength(0);
    expect(backend.callsOf('recovery_save').map((a) => a.id)).toEqual(['s1']);
  });
});

describe('select (M3 search hits)', () => {
  it('opens the doc and selects [from, to) given in UTF-16 offsets of the text on disk', async () => {
    backend.editOnDisk('s2', 'One.\r\nThe 駅の lanterns.\r\n');
    await session.select('s2', 'One.\r\nThe '.length, 'One.\r\nThe 駅の'.length);
    const { from, to } = view.state.selection.main;
    expect(view.state.sliceDoc(from, to)).toBe('駅の');
  });

  it('LF text maps one to one', async () => {
    backend.editOnDisk('s3', 'A postmark.\nA ferry.');
    await session.select('s3', 14, 19);
    const { from, to } = view.state.selection.main;
    expect(view.state.sliceDoc(from, to)).toBe('ferry');
  });
});

describe('stale reads never hijack the editor', () => {
  function gateReads(match: (id: string, n: number) => boolean, rewrite?: (read: DocRead) => DocRead) {
    const real = ipc.docRead.bind(ipc);
    const held: Array<() => void> = [];
    let n = 0;
    vi.spyOn(ipc, 'docRead').mockImplementation(async (id: string) => {
      if (!match(id, n++)) return real(id);
      await new Promise<void>((r) => held.push(r));
      const read = await real(id);
      return rewrite ? rewrite(read) : read;
    });
    return { release: () => held.splice(0).forEach((r) => r()) };
  }

  it('A -> B -> A: a late read of B does not take the editor away from A', async () => {
    await session.open('s1');
    const gate = gateReads((id) => id === 's2');
    const toB = session.open('s2');
    expect(session.openingId).toBe('s2');
    await session.open('s1');
    expect(session.openingId).toBeNull();
    gate.release();
    await toB;
    await settle();
    expect(session.activeId).toBe('s1');
    expect(view.state.sliceDoc()).toBe('The ferry was late.');
  });

  it('a revalidation read from the previous project does not overwrite a same-id doc in the next one', async () => {
    await session.open('s1');
    await session.open('s2');
    const gate = gateReads((id, n) => id === 's1' && n === 0, (read) => ({ ...read, body: 'Project one.', hash: 'stale' }));
    const reopen = session.open('s1');
    expect(session.activeId).toBe('s1');
    session.reset();
    await session.open('s1');
    gate.release();
    await reopen;
    await settle();
    expect(session.activeId).toBe('s1');
    expect(view.state.sliceDoc()).toBe('The ferry was late.');
    expect(session.docs.s1.hash).toBe(hashOf('The ferry was late.'));
  });

  it('an external-change read from the previous project does not overwrite a same-id doc in the next one', async () => {
    await session.open('s1');
    const gate = gateReads((id, n) => id === 's1' && n === 0, (read) => ({ ...read, body: 'Project one.', hash: 'stale' }));
    const external = session.external({ kind: 'doc_modified', id: 's1', hash: 'stale' });
    session.reset();
    await session.open('s1');
    gate.release();
    await external;
    await settle();
    expect(view.state.sliceDoc()).toBe('The ferry was late.');
    expect(session.docs.s1).toMatchObject({ hash: hashOf('The ferry was late.'), dirty: false });
  });

  it('applyChanges does not overwrite a same-id doc reopened while awaiting an in-flight write', async () => {
    await session.open('s1');
    let releaseWrite!: () => void;
    const writeGate = new Promise<void>((r) => {
      releaseWrite = r;
    });
    const realWrite = ipc.docWrite.bind(ipc);
    vi.spyOn(ipc, 'docWrite').mockImplementationOnce(async (...args) => {
      await writeGate;
      return realWrite(...args);
    });
    view.dispatch({ changes: { from: 0, insert: 'Draft ' } });
    const flushing = session.flush('s1');
    await vi.waitFor(() => expect(ipc.docWrite).toHaveBeenCalled());

    const readGate = gateReads((id, n) => id === 's1' && n === 0, (read) => ({ ...read, body: 'Project one.', hash: 'stale' }));
    const applying = session.applyChanges([{ id: 's1', hash: 'stale', counts: { words: 2, chars: 12 } }]);
    readGate.release();
    await Promise.resolve();
    await Promise.resolve();

    session.reset();
    await session.open('s1');
    releaseWrite();
    await flushing;
    await applying;
    await settle();
    expect(view.state.sliceDoc()).toBe('The ferry was late.');
    expect(session.docs.s1.hash).toBe(hashOf('The ferry was late.'));
  });

  it('opening a heading scene in never mode starts the caret past the hidden prefix', async () => {
    backend.editOnDisk('s3', '## Harbour\n\nStill water.');
    await session.open('s3');
    expect(view.state.selection.main.head).toBe(3);
  });
});
