import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../lib/test/dom';
import '../lib/test/resize-observer';
import { TestBackend } from '../lib/test/mock-adapter';
import type { Version } from '../lib/ipc/types/Version';
import { binder } from '../lib/stores/binder.svelte';
import { conflicts } from '../lib/stores/conflicts.svelte';
import { editorSession } from '../lib/stores/editorSession.svelte';
import { history } from '../lib/stores/history.svelte';
import { project } from '../lib/stores/project.svelte';
import { ui } from '../lib/stores/ui.svelte';
import { setLocale } from '../lib/i18n';
import History from './History.svelte';

let backend: TestBackend;
const q = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const tid = (id: string) => `[data-testid="${id}"]`;
const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};

const SOUP412 = `ferry ${'word '.repeat(411).trim()}`;
const SOUP374 = `ferry ${'word '.repeat(373).trim()}`;

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  await backend.openSeed();
  backend.editOnDisk('s1', SOUP412);
  const v1 = await backend.addVersion('snapshot', { title: 'Before rooftop' });
  backend.editOnDisk('s1', SOUP374);
  await backend.addVersion('checkpoint', { reason: 'idle' });
  await backend.call('history_restore', { id: 's1', version: v1.id });
  await backend.call('replace_apply', {
    query: { text: 'ferry', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } },
    replacement: 'boat',
    hits: null,
  });
  ui.reset();
  await project.open('/home/me/lantern');
  backend.editOnDisk('s1', SOUP412);
  await binder.select('s1');
  ui.view = 'history';
  render(History);
  await vi.waitFor(() => expect(qa(tid('version-row')).length + qa(tid('version-day')).length).toBeGreaterThan(0));
  await settle();
});

afterEach(() => {
  cleanup();
  setLocale('en');
  history.reset();
  conflicts.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('History view', () => {
  it('kicker, the scene title, scope radios and the three tabs', () => {
    expect(q(tid('history-view'))?.textContent).toContain('History');
    expect(q('h1')?.textContent).toBe('Platform');
    const radios = qa(`${tid('history-scope')} input[type=radio]`) as HTMLInputElement[];
    expect(radios.map((r) => r.value)).toEqual(['scene', 'project']);
    expect(radios[0].checked).toBe(true);
    expect(qa('[role=tab]').map((x) => x.dataset.testid)).toEqual(['history-tab-versions', 'history-tab-writing', 'history-tab-conflicts']);
  });

  it('a snapshot is a prominent row; the rest of the day folds into one row that unfolds', async () => {
    const snap = qa(tid('version-row')).filter((r) => r.dataset.kind === 'snapshot');
    expect(snap).toHaveLength(1);
    expect(snap[0].textContent).toContain('Before rooftop');
    expect(snap[0].textContent).toContain('+412 words');
    const folds = qa(tid('version-day'));
    expect(folds).toHaveLength(1);
    expect(folds[0].textContent).toContain('3 versions');
    await fireEvent.click(q(tid('version-day-toggle'))!);
    const rows = qa(tid('version-row')).map((r) => `${r.dataset.kind}:${r.dataset.reason ?? ''}`);
    expect(rows).toEqual(['replace:', 'restore:', 'checkpoint:idle', 'snapshot:']);
    const text = q(tid('history-list'))!.textContent!;
    expect(text).toContain('Replaced “ferry” → “boat”');
    expect(text).toContain('Restored to “Before rooftop”');
    expect(text).toContain('−38 words');
  });

  it('shows no version id, hash or git word', async () => {
    await fireEvent.click(q(tid('version-day-toggle'))!);
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    const text = q(tid('history-view'))!.textContent!;
    expect(text).not.toMatch(/\b[0-9a-f]{7,40}\b/);
    expect(text).not.toMatch(/\b(git|commit|repository|repo|branch|checkout|HEAD|SHA|hash)\b/i);
    const versions = await backend.call<Version[]>('history_list', { id: 's1' });
    expect(versions.length, 'the list has versions to check').toBeGreaterThan(0);
    for (const v of versions) expect(text).not.toContain(v.id);
  });

  it('choosing a version shows the inline compare; side by side and characters switch', async () => {
    const snap = qa(tid('version-row')).find((r) => r.dataset.kind === 'snapshot')!;
    await fireEvent.click(snap);
    await settle();
    const view = q(tid('compare-view'))!;
    expect(view.dataset.layout).toBe('inline');
    expect(view.dataset.granularity).toBe('word');
    expect(view.querySelectorAll('ins, del').length).toBe(0);
    await fireEvent.click(q(tid('compare-layout'))!);
    expect(q(tid('compare-view'))!.dataset.layout).toBe('side');
    expect(q(tid('compare-layout'))!.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(q(tid('compare-granularity-word'))!);
    await settle();
    expect(q(tid('compare-view'))!.dataset.granularity).toBe('word');
    await fireEvent.click(q(tid('compare-granularity-char'))!);
    await settle();
    expect(q(tid('compare-view'))!.dataset.granularity).toBe('char');
    expect(q(tid('compare-granularity-char'))!.getAttribute('aria-checked')).toBe('true');
    expect(q(tid('compare-granularity-word'))!.getAttribute('aria-checked')).toBe('false');
    await fireEvent.click(q(tid('compare-granularity-char'))!);
    await settle();
    expect(q(tid('compare-view'))!.dataset.granularity).toBe('char');
    expect(backend.callsOf('history_compare').at(-1)?.granularity).toBe('char');
  });

  it('marks additions as <ins> and deletions as <del>, with "+N −M" from the diff', async () => {
    backend.diff = {
      ops: [
        { kind: 'equal', text: 'The ' },
        { kind: 'delete', text: 'ferry' },
        { kind: 'insert', text: '駅の' },
        { kind: 'equal', text: ' was late.' },
      ],
      inserted: { words: 2, chars: 2 },
      deleted: { words: 1, chars: 5 },
    };
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    const view = q(tid('compare-view'))!;
    expect(view.querySelector('ins')?.textContent).toBe('駅の');
    expect(view.querySelector('del')?.textContent).toBe('ferry');
    expect(view.querySelector('ins')?.getAttribute('data-sr-start')).toBe('[added:');
    expect(q(tid('compare-lead'))?.textContent).toBe('Since then:');
    expect(q(tid('compare-added'))?.textContent).toBe('+2 words');
    expect(q(tid('compare-removed'))?.textContent).toBe('−1 word');
    await fireEvent.click(q(tid('compare-layout'))!);
    const cols = view.parentElement!.querySelectorAll('[data-side]');
    expect([...cols].map((c) => c.textContent)).toEqual(['The ferry was late.', 'The 駅の was late.']);
  });

  it('U4: a side with nothing in it is left out ("+3 words", not "+3 words −0 words")', async () => {
    backend.diff = {
      ops: [
        { kind: 'equal', text: 'The ferry' },
        { kind: 'insert', text: ' was very late' },
      ],
      inserted: { words: 3, chars: 14 },
      deleted: { words: 0, chars: 0 },
    };
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    expect(q(tid('compare-added'))?.textContent).toBe('+3 words');
    expect(q(tid('compare-removed'))).toBeNull();
  });

  it('U4: a change below a word (punctuation) keeps both sides, at 0', async () => {
    backend.diff = { ops: [{ kind: 'equal', text: 'The ferry' }, { kind: 'insert', text: '.' }], inserted: { words: 0, chars: 1 }, deleted: { words: 0, chars: 0 } };
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    expect(q(tid('compare-added'))?.textContent).toBe('+0 words');
    expect(q(tid('compare-removed'))?.textContent).toBe('−0 words');
  });

  it('restore asks first, then restores the scene', async () => {
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    expect(q(tid('restore-confirm'))).toBeNull();
    await fireEvent.click(q(tid('restore-version'))!);
    expect(backend.callsOf('history_restore')).toHaveLength(0);
    await fireEvent.click(q(tid('restore-confirm'))!);
    await vi.waitFor(() => expect(backend.callsOf('history_restore')).toHaveLength(1));
    expect(backend.callsOf('history_restore')[0].id).toBe('s1');
  });

  it('the question takes the keys; Esc cancels and gives them back to "Restore this version"', async () => {
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    await fireEvent.click(q(tid('restore-version'))!);
    await settle();
    expect(document.activeElement).toBe(q(tid('restore-confirm')));
    await fireEvent.keyDown(q(tid('restore-confirm'))!, { key: 'Escape' });
    await settle();
    expect(q(tid('restore-confirm'))).toBeNull();
    expect(document.activeElement).toBe(q(tid('restore-version')));
    expect(backend.callsOf('history_restore')).toHaveLength(0);
  });

  it('the scope toggle is the Versions tab\'s; Writing and Conflicts are the project\'s', async () => {
    await fireEvent.click(q(tid('history-tab-writing'))!);
    await settle();
    expect(q(tid('history-scope'))!.hidden).toBe(true);
    expect(q('h1')?.textContent).toBe(project.info!.title);
    await fireEvent.click(q(tid('history-tab-versions'))!);
    await settle();
    expect(q(tid('history-scope'))!.hidden).toBe(false);
    expect(q('h1')?.textContent).toBe('Platform');
  });

  it('arrow keys move through the list (one tab stop), Enter chooses', async () => {
    const stops = () => qa(`${tid('history-list')} [tabindex="0"]`);
    expect(stops()).toHaveLength(1);
    const start = stops()[0];
    start.focus();
    await fireEvent.keyDown(start, { key: 'ArrowUp' });
    await settle();
    expect(document.activeElement).not.toBe(start);
    expect(stops()).toEqual([document.activeElement]);
    await fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    await settle();
    expect(document.activeElement).toBe(start);
    (document.activeElement as HTMLElement).click();
    await settle();
    expect(history.selectedId).not.toBeNull();
  });

  it('project scope lists the changed scenes with then and now counts', async () => {
    backend.editOnDisk('s2', 'Lanterns on water');
    await backend.addVersion('snapshot');
    backend.editOnDisk('s2', 'Lanterns on the water');
    const radio = qa(`${tid('history-scope')} input`)[1] as HTMLInputElement;
    await fireEvent.click(radio);
    await vi.waitFor(() => expect(backend.callsOf('history_list').at(-1)).toEqual({ id: null }));
    await settle();
    await fireEvent.click(qa(tid('version-row'))[0]);
    await settle();
    const changes = q(tid('version-changes'))!;
    expect(changes.textContent).toContain('Lanterns');
    expect(changes.textContent).toContain('3 words');
    expect(changes.textContent).toContain('4 words');
    expect(q(tid('restore-version'))?.textContent).toContain('whole project');
  });

  it('speaks Indonesian', async () => {
    setLocale('id');
    await settle();
    expect(q(tid('history-tab-writing'))?.textContent?.trim()).toBe('Tulisan');
    expect(q(tid('snapshot-take'))?.textContent?.trim()).toBe('Buat snapshot');
  });
});
