import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import { RESERVED, TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { settings } from '../../stores/settings.svelte';
import { ui } from '../../stores/ui.svelte';
import Colophon from './Colophon.svelte';
import Inspector from './Inspector.svelte';

let backend: TestBackend;
let inspector: { focusField: (key: string) => Promise<boolean> };

const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};
const field = (key: string) => document.querySelector<HTMLElement>(`[data-testid="inspector-field"][data-key="${key}"]`)!;
const input = <T extends HTMLElement = HTMLInputElement>(key: string) => field(key).querySelector<T>('[data-testid="inspector-input"]')!;
const patches = () => backend.callsOf('doc_set_meta').map((a) => a.patch);
const toggle = () => screen.getByTestId('margin-details-toggle');
const optionTexts = async (trigger: HTMLElement) => {
  await fireEvent.click(trigger);
  const list = document.getElementById(trigger.getAttribute('aria-controls')!)!;
  const texts = [...list.querySelectorAll('[role="option"]')].map((o) => o.textContent?.trim());
  await fireEvent.keyDown(trigger, { key: 'Escape' });
  return texts;
};
const pick = async (trigger: HTMLElement, value: string) => {
  await fireEvent.click(trigger);
  const list = document.getElementById(trigger.getAttribute('aria-controls')!)!;
  await fireEvent.click(list.querySelector(`[role="option"][data-value="${value}"]`)!);
};
const unfoldDetails = async (every = true) => {
  if (toggle().getAttribute('aria-expanded') !== 'true') await fireEvent.click(toggle());
  await settle();
  while (every && screen.queryByTestId('inspector-add-field')) {
    await fireEvent.click(screen.getByTestId('inspector-add-field'));
    await settle();
    await fireEvent.click(screen.getAllByTestId('inspector-add-field-choice')[0]);
    await settle();
  }
};

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend();
  backend.fields = [
    ...RESERVED.map((f) => ({ ...f })),
    { key: 'mood', name: 'Mood', type: 'choice', options: ['Tenang', 'Tegang'], reserved: false },
    { key: 'tension', name: 'Tension', type: 'number', options: [], reserved: false },
    { key: 'revised_on', name: 'Revised on', type: 'date', options: [], reserved: false },
  ];
  backend.editMetaOnDisk('s1', {
    synopsis: 'Mara waits.',
    keywords: ['night', 'rain'],
    meta: { pov: 'Mara', mood: 'Sendu', tension: 3, plotlines: ['main'], weather: 'hujan' },
  });
  backend.editMetaOnDisk('s3', { meta: { pov: 'Kai' } });
  backend.install();
  ui.reset();
  await project.open('/home/me/lantern');
  project.info = await backend.seedPlot({
    plotlines: [
      { id: 'main', name: 'Main plot' },
      { id: 'kai', name: null },
    ],
  });
  ({ component: inspector } = render(Inspector, {
    props: {
      get node() {
        return binder.find('s1')!.node;
      },
    },
  }));
  await settle();
});

afterEach(() => {
  cleanup();
  settings.detailsOpen = false;
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('Inspector', () => {
  it('folds Details by default: the synopsis and a quiet toggle; keywords and fields are not in the DOM', async () => {
    expect(screen.getByTestId<HTMLTextAreaElement>('inspector-synopsis').value).toBe('Mara waits.');
    expect(toggle().getAttribute('aria-expanded')).toBe('false');
    expect(toggle().textContent?.trim()).toBe('Details');
    const controls = toggle().getAttribute('aria-controls')!;
    expect(screen.queryByTestId('margin-details')).toBeNull();
    expect(screen.queryByTestId('inspector-keyword-input')).toBeNull();
    expect(document.querySelector('[data-testid="inspector-field"]')).toBeNull();
    await fireEvent.click(toggle());
    await settle();
    expect(toggle().getAttribute('aria-expanded')).toBe('true');
    expect(settings.detailsOpen).toBe(true);
    expect(screen.getByTestId('margin-details').id).toBe(controls);
    expect([...document.querySelectorAll('[data-testid="inspector-field"]')].map((f) => f.getAttribute('data-key'))).toEqual(['pov', 'plotlines', 'mood', 'tension']);
    await fireEvent.click(screen.getByTestId('inspector-add-field'));
    await settle();
    expect(screen.getAllByTestId('inspector-add-field-choice').map((b) => b.textContent?.trim())).toEqual(['Story date', 'Story order', 'Location', 'Revised on']);
    await fireEvent.click(screen.getAllByTestId('inspector-add-field-choice')[2]);
    await settle();
    expect(document.activeElement).toBe(input('location'));
    expect(screen.queryByTestId('inspector-add-field-choice')).toBeNull();
    await fireEvent.click(screen.getByTestId('inspector-add-field'));
    await settle();
    expect(screen.getAllByTestId('inspector-add-field-choice')).toHaveLength(3);
    await fireEvent.click(toggle());
    await settle();
    expect(settings.detailsOpen).toBe(false);
    expect(screen.queryByTestId('margin-details')).toBeNull();
    expect(backend.callsOf('doc_set_meta')).toEqual([]);
  });

  it('focusField unfolds Details and gives the keys to that field', async () => {
    expect(await inspector.focusField('location')).toBe(true);
    await settle();
    expect(settings.detailsOpen).toBe(true);
    expect(document.activeElement).toBe(input('location'));
    expect(await inspector.focusField('story_sort')).toBe(true);
    expect(screen.getByTestId('inspector-advanced-toggle').getAttribute('aria-expanded')).toBe('true');
    expect(document.activeElement).toBe(input('story_sort'));
    expect(await inspector.focusField('keywords')).toBe(true);
    expect(document.activeElement).toBe(screen.getByTestId('inspector-keyword-input'));
    expect(await inspector.focusField('nope')).toBe(false);
  });

  it('shows the synopsis, keywords, one typed control per field and read-only extra keys', async () => {
    await unfoldDetails(false);
    expect(screen.getByTestId('inspector-advanced-toggle').getAttribute('aria-expanded')).toBe('false');
    expect(document.querySelector('[data-testid="inspector-field"][data-key="story_sort"]')).toBeNull();
    await unfoldDetails(true);
    expect(screen.getByTestId('inspector-advanced-toggle').getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByTestId<HTMLTextAreaElement>('inspector-synopsis').value).toBe('Mara waits.');
    expect(screen.getAllByTestId('inspector-keyword').map((c) => c.textContent?.trim())).toEqual(['night', 'rain']);
    const allTypes = [...document.querySelectorAll('[data-testid="inspector-field"]')].map((f) => `${f.getAttribute('data-key')}:${f.getAttribute('data-type')}`);
    expect(allTypes).toEqual(['pov:codex-ref', 'story_date:text', 'location:text', 'plotlines:plotlines', 'mood:choice', 'tension:number', 'revised_on:date', 'story_sort:sort-key']);
    expect(input('pov').value).toBe('Mara');
    expect(input('tension').value).toBe('3');
    expect(input('revised_on').type).toBe('text');
    expect(input('revised_on').dataset.dateIso).toBe('');
    expect(document.querySelector('input[type="date"]')).toBeNull();
    expect(await optionTexts(input('mood'))).toEqual(['—', 'Tenang', 'Tegang', 'Sendu']);
    expect(input('mood').dataset.value).toBe('Sendu');
    expect(input('mood').textContent?.trim()).toBe('Sendu');
    expect(input('mood').getAttribute('role')).toBe('combobox');
    expect(screen.getAllByTestId('inspector-plotline').map((b) => [b.dataset.id, b.getAttribute('aria-pressed')])).toEqual([
      ['main', 'true'],
      ['kai', 'false'],
    ]);
    const extra = screen.getAllByTestId('inspector-extra');
    expect(extra.map((e) => e.dataset.key)).toEqual(['weather']);
    expect(extra[0].querySelector('input, select, textarea')).toBeNull();
    const list = document.getElementById(input('pov').getAttribute('list')!)!;
    expect([...list.querySelectorAll('option')].map((o) => o.value)).toEqual(['Kai', 'Mara']);
  });

  it('saves the synopsis on blur and Ctrl+Enter; Esc reverts', async () => {
    const syn = screen.getByTestId<HTMLTextAreaElement>('inspector-synopsis');
    await fireEvent.focus(syn);
    await fireEvent.input(syn, { target: { value: 'Mara waits at dusk.' } });
    await fireEvent.blur(syn);
    await settle();
    await fireEvent.focus(syn);
    await fireEvent.input(syn, { target: { value: '  ' } });
    await fireEvent.keyDown(syn, { key: 'Enter', ctrlKey: true });
    await settle();
    await fireEvent.input(syn, { target: { value: 'Never mind' } });
    await fireEvent.keyDown(syn, { key: 'Escape' });
    await fireEvent.blur(syn);
    await settle();
    expect(patches()).toEqual([{ synopsis: 'Mara waits at dusk.' }, { synopsis: null }]);
    expect(syn.value).toBe('');
    expect(binder.find('s1')!.node.synopsis).toBeNull();
  });

  it('keywords: Enter and comma add (trimmed, no duplicates), Backspace and × remove', async () => {
    await unfoldDetails();
    const kw = screen.getByTestId<HTMLInputElement>('inspector-keyword-input');
    await fireEvent.input(kw, { target: { value: ' ferry ' } });
    await fireEvent.keyDown(kw, { key: 'Enter' });
    await settle();
    await fireEvent.input(kw, { target: { value: 'RAIN' } });
    await fireEvent.keyDown(kw, { key: ',' });
    await settle();
    await fireEvent.keyDown(kw, { key: 'Backspace' });
    await settle();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove keyword night' }));
    await settle();
    expect(patches()).toEqual([{ keywords: ['night', 'rain', 'ferry'] }, { keywords: ['night', 'rain'] }, { keywords: ['rain'] }]);
  });

  it('each field commits one meta key; number is checked inline; clearing sends null', async () => {
    await unfoldDetails();
    const pov = input('pov');
    await fireEvent.focus(pov);
    await fireEvent.input(pov, { target: { value: 'Kai' } });
    await fireEvent.keyDown(pov, { key: 'Enter' });
    const tension = input('tension');
    await fireEvent.focus(tension);
    await fireEvent.input(tension, { target: { value: 'banyak' } });
    await fireEvent.keyDown(tension, { key: 'Enter' });
    await settle();
    expect(tension.getAttribute('aria-invalid')).toBe('true');
    await fireEvent.input(tension, { target: { value: '5' } });
    await fireEvent.keyDown(tension, { key: 'Enter' });
    await pick(input('mood'), '');
    await fireEvent.click(screen.getAllByTestId('inspector-plotline')[1]);
    const date = input('revised_on');
    await fireEvent.focus(date);
    await fireEvent.input(date, { target: { value: '2026-11-01' } });
    await fireEvent.blur(date);
    await settle();
    expect(patches()).toEqual([
      { meta: { pov: 'Kai' } },
      { meta: { tension: 5 } },
      { meta: { mood: null } },
      { meta: { plotlines: ['main', 'kai'] } },
      { meta: { revised_on: '2026-11-01' } },
    ]);
    expect(backend.callsOf('binder_tree')).toEqual([]);
    expect(binder.find('s1')!.node.meta).toMatchObject({ pov: 'Kai', tension: 5, plotlines: ['main', 'kai'], revised_on: '2026-11-01' });
    expect(field('mood')).not.toBeNull();
    await vi.waitFor(() => expect(date.value).toBe('1 Nov 2026'));
    expect(date.dataset.dateIso).toBe('2026-11-01');
  });

  it('a choice (P2 Select) commits what the keys choose; Esc closes the list with no change', async () => {
    await unfoldDetails();
    const mood = input('mood');
    mood.focus();
    await fireEvent.keyDown(mood, { key: 'Enter' });
    expect(mood.getAttribute('aria-expanded')).toBe('true');
    await fireEvent.keyDown(mood, { key: 'ArrowDown' });
    await fireEvent.keyDown(mood, { key: 'Escape' });
    expect(mood.getAttribute('aria-expanded')).toBe('false');
    await settle();
    expect(patches()).toEqual([]);
    await fireEvent.keyDown(mood, { key: 'Home' });
    await fireEvent.keyDown(mood, { key: 'ArrowDown' });
    await fireEvent.keyDown(mood, { key: 'Enter' });
    await settle();
    expect(patches()).toEqual([{ meta: { mood: 'Tenang' } }]);
    expect(mood.dataset.value).toBe('Tenang');
    expect(document.activeElement).toBe(mood);
    await fireEvent.keyDown(mood, { key: 'Escape' });
    await fireEvent.blur(mood);
    await settle();
    expect(patches()).toHaveLength(1);
  });

  it('a date field reads what a writer types, day first, and refuses a swapped date', async () => {
    await unfoldDetails();
    const date = input('revised_on');
    await fireEvent.focus(date);
    await fireEvent.input(date, { target: { value: '10/20/2026' } });
    await fireEvent.keyDown(date, { key: 'Enter' });
    await settle();
    expect(date.getAttribute('aria-invalid')).toBe('true');
    expect(screen.getByTestId('inspector-error').textContent).toContain('20 Oct 2026');
    await fireEvent.input(date, { target: { value: '20/10/2026' } });
    await fireEvent.keyDown(date, { key: 'Enter' });
    await settle();
    expect(date.getAttribute('aria-invalid')).toBeNull();
    await fireEvent.blur(date);
    await settle();
    expect(date.value).toBe('20 Oct 2026');
    await fireEvent.focus(date);
    await fireEvent.blur(date);
    await fireEvent.focus(date);
    await fireEvent.input(date, { target: { value: '1 Mei 2027' } });
    await fireEvent.keyDown(date, { key: 'Escape' });
    await settle();
    expect(date.value).toBe('20 Oct 2026');
    await fireEvent.input(date, { target: { value: '' } });
    await fireEvent.blur(date);
    await settle();
    expect(patches()).toEqual([{ meta: { revised_on: '2026-10-20' } }, { meta: { revised_on: null } }]);
  });

  it('an external edit refreshes every field except the one being typed in', async () => {
    await unfoldDetails();
    const loc = input('location');
    await fireEvent.focus(loc);
    await fireEvent.input(loc, { target: { value: 'Draf saya' } });
    backend.editMetaOnDisk('s1', { synopsis: 'Diubah di ponsel.', meta: { pov: 'Kai', location: 'Dari ponsel' } });
    await binder.refresh();
    await settle();
    expect(screen.getByTestId<HTMLTextAreaElement>('inspector-synopsis').value).toBe('Diubah di ponsel.');
    expect(input('pov').value).toBe('Kai');
    expect(loc.value).toBe('Draf saya');
    await fireEvent.blur(loc);
    await settle();
    expect(patches()).toEqual([{ meta: { location: 'Draf saya' } }]);
  });
});

describe('Colophon', () => {
  const colophon = () =>
    render(Colophon, {
      props: {
        get node() {
          return binder.find('s1')!.node;
        },
        onedit: (key: string) => void inspector.focusField(key),
      },
    });

  it('is one "Edit details" button: an item unfolds Details at its field; Enter at the first', async () => {
    await binder.setMeta('s1', { meta: { pov: 'Mara', story_date: '1989-08-14', location: 'Shiomi' } });
    colophon();
    await settle();
    const edit = screen.getByTestId('colophon-edit');
    expect(edit.tagName).toBe('BUTTON');
    expect(edit.getAttribute('aria-label')).toBe('Edit details');
    expect(edit.textContent).toBe('');
    const when = document.querySelector<HTMLElement>('[data-testid="colophon-item"][data-key="story_date"]')!;
    expect(when.textContent).toContain('14 Aug 1989');
    expect(settings.detailsOpen).toBe(false);
    await fireEvent.click(when.querySelector('dd')!);
    await settle();
    expect(settings.detailsOpen).toBe(true);
    expect(document.activeElement).toBe(input('story_date'));
    await fireEvent.click(document.querySelector('[data-testid="colophon-item"][data-key="keywords"] dt')!);
    await settle();
    expect(document.activeElement).toBe(screen.getByTestId('inspector-keyword-input'));
    await fireEvent.click(edit);
    await settle();
    expect(document.activeElement).toBe(input('pov'));
    await fireEvent.input(input('pov'), { target: { value: 'Kai' } });
    await fireEvent.keyDown(input('pov'), { key: 'Enter' });
    await settle();
    expect(patches().at(-1)).toEqual({ meta: { pov: 'Kai' } });
  });

  it('shows POV · When · Where · Keywords, only those set', async () => {
    cleanup();
    render(Colophon, {
      props: {
        get node() {
          return binder.find('s1')!.node;
        },
      },
    });
    expect(screen.getAllByTestId('colophon-item').map((i) => i.dataset.key)).toEqual(['pov', 'keywords']);
    await binder.setMeta('s1', { meta: { story_date: '14 Aug 1989', location: 'Shiomi' } });
    await settle();
    expect(screen.getAllByTestId('colophon-item').map((i) => i.dataset.key)).toEqual(['pov', 'story_date', 'location', 'keywords']);
    expect(screen.getByTestId('colophon').textContent).toContain('Shiomi');
  });
});
