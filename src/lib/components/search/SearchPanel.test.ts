import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorView } from '@codemirror/view';
import '../../test/dom';
import { codemirror } from '../../editor/codemirror';
import { ipc, type DocRead } from '../../ipc';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { search } from '../../stores/search.svelte';
import { ui } from '../../stores/ui.svelte';
import SearchPanel from './SearchPanel.svelte';

let backend: TestBackend;
let host: HTMLElement;
let action: { destroy(): void };
const q = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const tid = (id: string) => `[data-testid="${id}"]`;
const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};

async function typeFind(text: string) {
  const input = q<HTMLInputElement>(tid('search-input'))!;
  await fireEvent.input(input, { target: { value: text } });
  await fireEvent.keyDown(input, { key: 'Enter' });
  await settle();
}

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend();
  backend.bodies.set('s2', 'Lanterns on the ferry. The ferry again.');
  backend.install();
  backend.editOnDisk('s2', 'Lanterns on the ferry. The ferry again.');
  host = document.createElement('div');
  document.body.append(host);
  action = codemirror(host, editorSession) as { destroy(): void };
  ui.reset();
  await project.open('/home/me/lantern');
  render(SearchPanel, { props: { onclose: () => search.hide(), onescape: () => editorSession.focus() } });
  search.show();
  await settle();
});

afterEach(() => {
  cleanup();
  search.reset();
  editorSession.reset();
  action.destroy();
  host.remove();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('search panel', () => {
  it('focuses the find field; groups hits by scene in binder order with the count', async () => {
    expect(document.activeElement).toBe(q(tid('search-input')));
    await typeFind('ferry');
    expect(qa(tid('search-doc')).map((d) => d.dataset.docId)).toEqual(['s1', 's2']);
    expect(q(tid('search-summary'))?.textContent).toBe('3 matches in 2 scenes');
    const hit = qa(tid('search-hit'))[1];
    expect(hit.dataset.start).toBe('16');
    expect(hit.dataset.end).toBe('21');
    expect(hit.querySelector('mark')?.textContent).toBe('ferry');
  });

  it('toggles are pressed buttons and re-run the search', async () => {
    await typeFind('Ferry');
    const caseBtn = q(tid('search-case'))!;
    expect(caseBtn.getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(caseBtn);
    expect(caseBtn.getAttribute('aria-pressed')).toBe('true');
    await search.run();
    await settle();
    expect(q(tid('search-summary'))?.textContent).toBe('No matches.');
    for (const id of ['search-regex', 'search-word']) expect(q(tid(id))?.getAttribute('aria-pressed')).toBe('false');
  });

  it('a bad regex shows inline, and no search runs', async () => {
    await fireEvent.click(q(tid('search-regex'))!);
    await typeFind('(ferry');
    expect(q(tid('search-error'))).not.toBeNull();
    expect(backend.callsOf('search')).toHaveLength(0);
    expect(q<HTMLInputElement>(tid('search-input'))!.getAttribute('aria-invalid')).toBe('true');
  });

  it('with a replacement, previews <del>/<ins>; Replace all asks, then replaces and offers Undo', async () => {
    await fireEvent.input(q(tid('search-replace'))!, { target: { value: 'boat' } });
    await typeFind('ferry');
    const hit = qa(tid('search-hit'))[0];
    expect(hit.querySelector('del')?.textContent).toBe('ferry');
    expect(hit.querySelector('ins')?.textContent).toBe('boat');
    await fireEvent.click(q(tid('search-replace-all'))!);
    const confirm = q(tid('search-replace-confirm'))!;
    expect(confirm.textContent?.trim()).toBe('Replace 3 matches in 2 scenes?');
    expect(backend.callsOf('replace_apply')).toHaveLength(0);
    await fireEvent.click(confirm);
    await vi.waitFor(() => expect(backend.callsOf('replace_apply')).toHaveLength(1));
    await settle();
    expect(backend.bodies.get('s2')).toBe('Lanterns on the boat. The boat again.');
    await vi.waitFor(() => expect(q(tid('search-undo'))?.hasAttribute('disabled')).toBe(false));
    await fireEvent.click(q(tid('search-undo'))!);
    await vi.waitFor(() => expect(backend.bodies.get('s2')).toBe('Lanterns on the ferry. The ferry again.'));
  });

  it('Replace on one hit replaces only that one', async () => {
    await fireEvent.input(q(tid('search-replace'))!, { target: { value: 'boat' } });
    await typeFind('ferry');
    await fireEvent.click(qa(tid('search-replace-one'))[2]);
    await vi.waitFor(() => expect(backend.bodies.get('s2')).toBe('Lanterns on the ferry. The boat again.'));
  });

  it('↓ from the find field reaches the hits; arrows move; Enter opens the scene with the match selected', async () => {
    await typeFind('ferry');
    await fireEvent.keyDown(q(tid('search-input'))!, { key: 'ArrowDown' });
    await settle();
    expect(document.activeElement).toBe(qa(tid('search-hit'))[0]);
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    await settle();
    const hit = qa(tid('search-hit'))[1];
    expect(document.activeElement).toBe(hit);
    expect(qa(`${tid('search-hit')}[tabindex="0"]`)).toEqual([hit]);
    hit.click();
    await vi.waitFor(() => expect(editorSession.activeId).toBe('s2'));
    const view = EditorView.findFromDOM(host.querySelector('.cm-editor') as HTMLElement)!;
    const { from, to } = view.state.selection.main;
    expect([from, to]).toEqual([16, 21]);
    expect(ui.view).toBe('write');
  });

  it('a title hit asks Write to open the title with the match selected', async () => {
    await fireEvent.click(q(tid('search-field-title'))!);
    await typeFind('Postmark');
    search.results = { docs: [{ id: 's3', title: 'Postmark', path: 'manuscript/s3.md', hits: [{ field: 'title', start: 0, end: 8, line: 1, before: '', text: 'Postmark', after: '', replacement: null }] }], total: 1, truncated: false, skipped_ruby_boundary: 0 };
    await settle();
    qa(tid('search-hit'))[0].click();
    await vi.waitFor(() => expect(ui.fieldReveal).toMatchObject({ id: 's3', field: 'title', start: 0, end: 8 }));
    expect(search.query.fields).toEqual(['title', 'body']);
  });

  it('Esc gives the keys back to the editor', async () => {
    await binder.select('s1');
    q(tid('search-input'))!.focus();
    await fireEvent.keyDown(q(tid('search-input'))!, { key: 'Escape' });
    expect(host.contains(document.activeElement)).toBe(true);
  });

  it('a pending jump invalidated by clearing the query does not select or focus the stale hit', async () => {
    await editorSession.open('s1');
    await settle();
    await typeFind('ferry');
    const origRead = ipc.docRead.bind(ipc);
    let releaseRead!: (doc: DocRead) => void;
    vi.spyOn(ipc, 'docRead').mockImplementation((id) => {
      if (id === 's2') {
        return new Promise<DocRead>((resolve) => {
          releaseRead = resolve;
        });
      }
      return origRead(id);
    });

    const hit = qa(tid('search-hit'))[1];
    expect(hit.dataset.key).toBe('s2:body:16:21');
    hit.click();
    await settle();

    const input = q<HTMLInputElement>(tid('search-input'))!;
    input.focus();
    await fireEvent.input(input, { target: { value: '' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    await settle();

    releaseRead(await origRead('s2'));
    await settle();
    expect(editorSession.activeId).toBe('s1');
    expect(document.activeElement).toBe(input);
  });

  it('unrelated results at identical offsets do not inherit aria-current', async () => {
    await typeFind('ferry');
    const hit = qa(tid('search-hit'))[1];
    hit.click();
    await vi.waitFor(() => expect(hit.getAttribute('aria-current')).toBe('true'));

    search.results = {
      docs: [
        {
          id: 's2',
          title: 'Lanterns',
          path: 'manuscript/s2.md',
          hits: [{ field: 'body', start: 16, end: 21, line: 1, before: 'Lanterns on the ', text: 'ferry', after: '.', replacement: null }],
        },
      ],
      total: 1,
      truncated: false,
      skipped_ruby_boundary: 0,
    };
    await settle();
    expect(qa(tid('search-hit'))[0].hasAttribute('aria-current')).toBe(false);
  });
});
