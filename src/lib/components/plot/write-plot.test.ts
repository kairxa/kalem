import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { setLocale } from '../../i18n';
import { ipc, type BinderNode, type BinderTree, type DocMeta, type PlotStructure, type ProjectInfo } from '../../ipc';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { settings } from '../../stores/settings.svelte';
import { ui } from '../../stores/ui.svelte';
import BeatChip from './BeatChip.svelte';
import ContextStack from './ContextStack.svelte';
import SpineBeats from './SpineBeats.svelte';

const base = { label: null, status: null, trashed_from: null, keywords: [], doc_type: null, compile: true };
const doc = (id: string, words: number, beat?: string): BinderNode => ({
  ...base,
  id,
  kind: 'doc',
  title: `Scene ${id}`,
  path: `${id}.md`,
  synopsis: null,
  counts: { words, chars: words * 5 },
  meta: beat ? { beat } : {},
  children: [],
});
const folder = (id: string, title: string, synopsis: string | null, children: BinderNode[]): BinderNode => ({
  ...base,
  id,
  kind: 'folder',
  title,
  path: id,
  synopsis,
  counts: { words: 0, chars: 0 },
  meta: {},
  children,
});

function tree(): BinderTree {
  return {
    manuscript: folder('root0000', 'Manuscript', null, [
      folder('part0001', 'Part One: Low Tide', 'Mara comes home.', [
        folder('chap0001', 'Chapter 1: The Last Ferry', 'The ferry never comes.', [doc('s1', 1000, 'opening-image'), doc('s2', 1000, ' catalyst ')]),
        folder('chap0002', 'Bab 2', null, [doc('s3', 1000, 'midpoint'), doc('s4', 1000, 'zzz')]),
      ]),
    ]),
    trash: [],
  };
}

const STC: PlotStructure = {
  template: 'save-the-cat',
  beats: [
    { id: 'opening-image', name: null, at: 0, end: 1 },
    { id: 'catalyst', name: null, at: 10, end: null },
    { id: 'midpoint', name: null, at: 50, end: null },
  ],
};

function info(over: Partial<ProjectInfo> = {}): ProjectInfo {
  return {
    id: 'p0000001',
    title: 'Hoshizora',
    format: 1,
    codex_kinds: [],
    root: '/p',
    lang: 'en',
    targets: { project: null, session: null, unit: 'words' },
    labels: [],
    statuses: [],
    fields: [],
    plotlines: [],
    logline: 'A woman waits for a ferry.',
    synopsis: null,
    plot: { structure: STC, columns: [] },
    ...over,
  };
}

const node = (id: string) => binder.find(id)!.node;

const boxes = async (count = 2) => {
  await vi.waitFor(() => {
    expect(screen.getAllByTestId('context-item-text').filter((el): el is HTMLTextAreaElement => el instanceof HTMLTextAreaElement)).toHaveLength(count);
  });
  return screen.getAllByTestId('context-item-text').filter((el): el is HTMLTextAreaElement => el instanceof HTMLTextAreaElement);
};

beforeEach(() => {
  setLocale('en');
  binder.setTree(tree());
  project.info = info();
  settings.contextOpen = false;
});
afterEach(() => {
  cleanup();
  binder.reset();
  project.info = null;
  settings.contextOpen = false;
  vi.restoreAllMocks();
});

describe('ContextStack', () => {
  it('folded: one line of crumbs; unfolded: the three levels with their labels', async () => {
    vi.spyOn(settings, 'set').mockImplementation((k, v) => void ((settings as unknown as Record<string, unknown>)[k] = v));
    render(ContextStack, { id: 's1' });
    flushSync();
    const toggle = screen.getByTestId('context-stack-toggle');
    expect(toggle.textContent?.trim()).toBe('Book › Part One: Low Tide › Chapter 1: The Last Ferry');
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByTestId('context-stack-list')).toBeNull();
    await fireEvent.click(toggle);
    await tick();
    await vi.waitFor(() => expect(document.querySelectorAll('textarea[data-testid="context-item-text"]')).toHaveLength(2));
    expect(settings.set).toHaveBeenCalledWith('contextOpen', true);
    const list = screen.getByTestId('context-stack-list');
    expect(toggle.getAttribute('aria-controls')).toBe(list.id);
    const items = screen.getAllByTestId('context-item');
    expect(items.map((i) => [i.dataset.level, i.dataset.id])).toEqual([
      ['book', ''],
      ['part', 'part0001'],
      ['chapter', 'chap0001'],
    ]);
    expect(screen.getAllByTestId('context-item-label').map((l) => l.textContent)).toEqual(['Book', 'Part', 'Chapter']);
    const texts = screen.getAllByTestId('context-item-text');
    expect(texts[0].tagName).toBe('DD');
    expect(texts[0].textContent).toBe('A woman waits for a ferry.');
    expect((await boxes()).map((el) => el.value)).toEqual(['Mara comes home.', 'The ferry never comes.']);
    expect(document.querySelectorAll('dd[data-testid="context-item-text"]')).toHaveLength(1);
    expect(document.querySelectorAll('textarea[data-testid="context-item-text"]')).toHaveLength(2);
    expect((await boxes()).map((el) => el.getAttribute('aria-label'))).toEqual(['Part synopsis: Part One: Low Tide', 'Chapter synopsis: Chapter 1: The Last Ferry']);
  });

  it('a chapter with no synopsis: Book › Part only; no text anywhere: no stack', () => {
    render(ContextStack, { id: 's3' });
    flushSync();
    expect(screen.getByTestId('context-stack-toggle').textContent?.trim()).toBe('Book › Part One: Low Tide');
    cleanup();
    project.info = info({ logline: null });
    const t = tree();
    t.manuscript.children[0].synopsis = null;
    binder.setTree(t);
    render(ContextStack, { id: 's3' });
    flushSync();
    expect(screen.queryByTestId('context-stack')).toBeNull();
  });

  it('a chapter synopsis written in the app (doc_set_meta on the folder, patched into the tree) shows at once', async () => {
    const tree = vi.spyOn(ipc, 'binderTree');
    vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    expect((await boxes())[1].value).toBe('The ferry never comes.');
    expect(await binder.setMeta('chap0001', { synopsis: 'The ferry comes late.' })).toBe(true);
    await tick();
    expect((await boxes())[1].value).toBe('The ferry comes late.');
    expect(tree).not.toHaveBeenCalled();
  });

  it('typing sends nothing; Enter sends one doc_set_meta for that folder and the box keeps its value and the focus', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    const tree = vi.spyOn(ipc, 'binderTree');
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    const box = (await boxes())[0];
    box.focus();
    expect(document.activeElement).toBe(box);
    await fireEvent.input(box, { target: { value: 'Mara comes home for Obon.' } });
    expect(set).not.toHaveBeenCalled();
    await fireEvent.keyDown(box, { key: 'Enter' });
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith('part0001', { synopsis: 'Mara comes home for Obon.' }));
    expect(set).toHaveBeenCalledTimes(1);
    await tick();
    expect(box.value).toBe('Mara comes home for Obon.');
    expect(document.activeElement).toBe(box);
    expect(screen.getByTestId('context-stack-toggle').textContent?.trim()).toBe('Book › Part One: Low Tide › Chapter 1: The Last Ferry');
    expect(tree).not.toHaveBeenCalled();
  });

  it('Escape puts the saved text back and sends nothing', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta');
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    const box = (await boxes())[1];
    box.focus();
    await fireEvent.input(box, { target: { value: 'Something else entirely.' } });
    expect(box.value).toBe('Something else entirely.');
    await fireEvent.keyDown(box, { key: 'Escape' });
    expect(box.value).toBe('The ferry never comes.');
    expect(document.activeElement).toBe(box);
    expect(set).not.toHaveBeenCalled();
  });

  it('a failed save keeps the draft and the next blur tries again', async () => {
    vi.spyOn(ui, 'report').mockImplementation(() => {});
    const set = vi
      .spyOn(ipc, 'docSetMeta')
      .mockRejectedValueOnce(new Error('the disk said no'))
      .mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    const box = (await boxes())[0];
    box.focus();
    await fireEvent.input(box, { target: { value: 'Mara stays for the lanterns.' } });
    await fireEvent.keyDown(box, { key: 'Enter' });
    await vi.waitFor(() => expect(set).toHaveBeenCalledTimes(1));
    await tick();
    expect(box.value, 'the typed text survives a failed save').toBe('Mara stays for the lanterns.');
    await fireEvent.blur(box);
    await vi.waitFor(() => expect(set).toHaveBeenCalledTimes(2));
    expect(set).toHaveBeenLastCalledWith('part0001', { synopsis: 'Mara stays for the lanterns.' });
  });

  it('clearing and Enter sends { synopsis: null }, then the level goes and the keys land on the toggle', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    const box = (await boxes())[1];
    box.focus();
    await fireEvent.input(box, { target: { value: '' } });
    expect(screen.getAllByTestId('context-item')).toHaveLength(3);
    expect(document.activeElement).toBe(box);
    await fireEvent.keyDown(box, { key: 'Enter' });
    await vi.waitFor(() => expect(screen.getAllByTestId('context-item')).toHaveLength(2));
    expect(set).toHaveBeenCalledWith('chap0001', { synopsis: null });
    expect(screen.getAllByTestId('context-item').map((i) => i.dataset.level)).toEqual(['book', 'part']);
    expect(screen.getByTestId('context-stack-toggle').textContent?.trim()).toBe('Book › Part One: Low Tide');
    await vi.waitFor(() => expect(document.activeElement).toBe(screen.getByTestId('context-stack-toggle')));
  });

  it('a clear whose keys moved during the reply leaves them where the user put them', async () => {
    let reply!: (meta: DocMeta) => void;
    vi.spyOn(ipc, 'docSetMeta').mockImplementation(() => new Promise<DocMeta>((resolve) => (reply = resolve)));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    const box = (await boxes())[1];
    box.focus();
    await fireEvent.input(box, { target: { value: '' } });
    await fireEvent.keyDown(box, { key: 'Enter' });
    const next = document.createElement('button');
    document.body.append(next);
    next.focus();
    reply({ ...(binder.find('chap0001')!.node as unknown as DocMeta), synopsis: null });
    await vi.waitFor(() => expect(screen.getAllByTestId('context-item')).toHaveLength(2));
    await tick();
    expect(document.activeElement, 'the reply never takes keys the user moved').toBe(next);
    next.remove();
  });

  it('a binder move commits a dirty draft to the folder it was typed for', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    await fireEvent.input((await boxes())[1], { target: { value: 'Typed before the move.' } });
    const moved = tree();
    const part = moved.manuscript.children[0];
    part.children[1].synopsis = 'Bab 2 has its own synopsis.';
    part.children[1].children.push(part.children[0].children.shift()!);
    binder.setTree(moved);
    flushSync();
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith('chap0001', { synopsis: 'Typed before the move.' }));
    expect(set.mock.calls.map((c) => c[0]), 'never the folder the draft moved under').not.toContain('chap0002');
    expect((await boxes()).map((el) => el.value)).toEqual(['Mara comes home.', 'Bab 2 has its own synopsis.']);
  });

  it('unmounting mid-edit commits the draft once, to its own folder', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    await fireEvent.input((await boxes())[0], { target: { value: 'Kept on the way out.' } });
    cleanup();
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith('part0001', { synopsis: 'Kept on the way out.' }));
    expect(set).toHaveBeenCalledTimes(1);
  });

  it('a typed or pasted line break becomes a space and the commit is still one call', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id, patch) => ({ ...(binder.find(id)!.node as unknown as DocMeta), synopsis: patch.synopsis ?? null }));
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    const box = (await boxes())[0];
    box.focus();
    await fireEvent.input(box, { target: { value: 'Mara comes home.\nFor Obon.\r\nAgain.' } });
    expect(box.value).toBe('Mara comes home. For Obon. Again.');
    await fireEvent.keyDown(box, { key: 'Enter' });
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith('part0001', { synopsis: 'Mara comes home. For Obon. Again.' }));
    expect(set).toHaveBeenCalledTimes(1);
    expect(set.mock.calls[0][1].synopsis).not.toMatch(/[\r\n]/);
  });

  it('a level with no synopsis has no box and no empty row; an unknown scene shows no stack and sends nothing', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta');
    settings.contextOpen = true;
    render(ContextStack, { id: 's3' });
    flushSync();
    expect(screen.getAllByTestId('context-item').map((i) => i.dataset.level)).toEqual(['book', 'part']);
    expect(await boxes(1)).toHaveLength(1);
    cleanup();
    render(ContextStack, { id: 'nope0000' });
    flushSync();
    expect(screen.queryByTestId('context-stack')).toBeNull();
    expect(screen.queryByTestId('context-item-text')).toBeNull();
    expect(set).not.toHaveBeenCalled();
  });

  it('Indonesian crumbs and labels', () => {
    setLocale('id');
    settings.contextOpen = true;
    render(ContextStack, { id: 's1' });
    flushSync();
    expect(screen.getByTestId('context-stack-toggle').textContent?.trim()).toMatch(/^Buku › /);
    expect(screen.getAllByTestId('context-item-label').map((l) => l.textContent)).toEqual(['Buku', 'Bagian', 'Bab']);
  });
});

describe('BeatChip', () => {
  it('shows the beat by name with its places in the title; nothing without a structure or a beat', () => {
    render(BeatChip, { node: node('s2') });
    flushSync();
    const chip = screen.getByTestId('beat-chip');
    expect(chip.textContent?.trim()).toBe('Catalyst');
    expect(chip.dataset.beat).toBe('catalyst');
    expect(chip.getAttribute('aria-haspopup')).toBe('menu');
    expect(chip.title).toBe('Catalyst: at 25% of the manuscript, expected 10%');
    cleanup();
    project.info = info({ plot: { structure: null, columns: [] } });
    render(BeatChip, { node: node('s2') });
    flushSync();
    expect(screen.queryByTestId('beat-chip')).toBeNull();
    cleanup();
    project.info = info();
    const t = tree();
    t.manuscript.children[0].children[0].children[0].meta = {};
    binder.setTree(t);
    render(BeatChip, { node: node('s1') });
    flushSync();
    expect(screen.queryByTestId('beat-chip')).toBeNull();
  });

  it('an id the structure lacks shows as written, dim', () => {
    render(BeatChip, { node: node('s4') });
    flushSync();
    const chip = screen.getByTestId('beat-chip');
    expect(chip.textContent?.trim()).toBe('zzz');
    expect(chip.classList.contains('unknown')).toBe(true);
  });

  it('opens beat-menu on its group: choosing writes one doc_set_meta; Esc puts the focus back', async () => {
    const set = vi.spyOn(ipc, 'docSetMeta').mockImplementation(async (id) => ({ ...(binder.find(id)!.node as unknown as DocMeta) }));
    render(BeatChip, { node: node('s2') });
    flushSync();
    const chip = screen.getByTestId('beat-chip');
    chip.focus();
    await fireEvent.keyDown(chip, { key: 'ArrowDown' });
    await tick();
    expect(chip.getAttribute('aria-expanded')).toBe('true');
    const choices = screen.getAllByRole('menuitemradio');
    expect(choices.map((c) => c.dataset.testid)).toEqual(['beat-menu-beat-opening-image', 'beat-menu-beat-catalyst', 'beat-menu-beat-midpoint', 'beat-menu-beat-none']);
    expect(screen.getByTestId('beat-menu-beat-catalyst').getAttribute('aria-checked')).toBe('true');
    await fireEvent.keyDown(screen.getByTestId('beat-menu'), { key: 'Escape' });
    await tick();
    expect(screen.queryByTestId('beat-menu')).toBeNull();
    expect(document.activeElement).toBe(chip);
    await fireEvent.click(chip);
    await tick();
    await fireEvent.click(screen.getByTestId('beat-menu-beat-midpoint'));
    await vi.waitFor(() => expect(set).toHaveBeenCalledWith('s2', { meta: { beat: 'midpoint' } }));
    expect(set).toHaveBeenCalledTimes(1);
  });

  it('"No beat" takes the chip away: the keys go back to the manuscript, not to <body> (review fix)', async () => {
    const focus = vi.spyOn(editorSession, 'focus').mockImplementation(() => {});
    const r = render(BeatChip, { node: node('s2') });
    vi.spyOn(binder, 'setMeta').mockImplementation(async () => {
      await r.rerender({ node: { ...node('s2'), meta: {} } });
      return true;
    });
    flushSync();
    await fireEvent.click(screen.getByTestId('beat-chip'));
    await tick();
    await fireEvent.click(screen.getByTestId('beat-menu-beat-none'));
    await vi.waitFor(() => expect(focus).toHaveBeenCalled());
    expect(screen.queryByTestId('beat-chip')).toBeNull();
  });
});

describe('SpineBeats', () => {
  it('a hairline per beat at its expected place and a tick per placed beat at its actual start', () => {
    render(SpineBeats);
    flushSync();
    const targets = screen.getAllByTestId('spine-beat-target');
    expect(targets.map((t) => [t.dataset.beat, t.dataset.at])).toEqual([
      ['opening-image', '0.000'],
      ['catalyst', '0.100'],
      ['midpoint', '0.500'],
    ]);
    const placed = screen.getAllByTestId('spine-beat');
    expect(placed.map((t) => [t.dataset.beat, t.dataset.at])).toEqual([
      ['opening-image', '0.000'],
      ['catalyst', '0.250'],
      ['midpoint', '0.500'],
    ]);
    expect(placed[1].title).toBe('Catalyst: 25% (expected 10%)');
    expect(targets[2].title).toBe('Midpoint: expected at 50%');
    expect(screen.getByTestId('spine-beats').getAttribute('aria-label')).toBe('Beats. Opening Image: 0% (expected 0%). Catalyst: 25% (expected 10%). Midpoint: 50% (expected 50%)');
  });

  it('nothing without a structure', () => {
    project.info = info({ plot: { structure: null, columns: [] } });
    render(SpineBeats);
    flushSync();
    expect(screen.queryByTestId('spine-beats')).toBeNull();
  });
});
