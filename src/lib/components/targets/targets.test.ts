import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { settings } from '../../stores/settings.svelte';
import { stats } from '../../stores/stats.svelte';
import { setLocale } from '../../i18n';
import { manuscriptPosition } from '../../stores/tree';
import FocusProgress from './FocusProgress.svelte';
import SpineProgress from './SpineProgress.svelte';
import TargetMeter from './TargetMeter.svelte';

let backend: TestBackend;

const text = (id: string) => screen.getByTestId(id).textContent?.replace(/\s+/g, ' ').trim();
const bar = (id: string) => screen.getByTestId(id).querySelector('.bar, .sp-fill') as HTMLElement | null;
const renderAll = () => {
  render(TargetMeter);
  render(SpineProgress);
  render(FocusProgress);
};

beforeEach(async () => {
  backend = new TestBackend().install();
  await project.open('/home/me/lantern');
  backend.session = { words: 640, chars: 3200 };
  await stats.refresh();
  expect(stats.status).not.toBeNull();
  await binder.select('s1');
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  settings.showTargets = true;
  settings.sessionMode = 'app_opened';
  setLocale('en');
  clearMocks();
  vi.restoreAllMocks();
});

describe('target meters', () => {
  it('show the scene count, the session against its target, and the project total', () => {
    renderAll();
    const total = binder.tree!.manuscript.counts.words;
    expect(text('meter-scene-count')).toBe('4 words');
    expect(text('meter-session')).toBe('640 of 1,000 this session');
    expect(bar('target-meter')?.style.getPropertyValue('--p')).toBe('0.64');
    expect(text('focus-progress')).toBe('640 of 1,000 this session');
    expect(bar('focus-progress')).not.toBeNull();
    const spine = screen.getByTestId('spine-progress');
    expect(spine.textContent?.trim()).toBe(String(total));
    expect(spine.getAttribute('title')).toBe(`${total} of 90,000 for the project`);
    expect(bar('spine-progress')?.style.getPropertyValue('--p')).toBe(String(total / 90000));
  });

  it('switch words ↔ characters instantly, with no IPC', () => {
    renderAll();
    backend.calls.length = 0;
    project.info = { ...project.info!, targets: { ...project.info!.targets, unit: 'chars' } };
    flushSync();
    expect(text('meter-scene-count')).toBe('16 characters');
    expect(text('meter-session')).toBe('3,200 of 1,000 this session');
    expect(screen.getByTestId('spine-progress').textContent?.trim()).toBe(String(binder.tree!.manuscript.counts.chars));
    expect(backend.calls).toEqual([]);
  });

  it('without targets show counts only, with no progress line', () => {
    project.info = { ...project.info!, targets: { project: null, session: null, unit: 'words' } };
    settings.sessionMode = 'midnight';
    renderAll();
    expect(text('meter-session')).toBe('640 this session');
    expect(bar('target-meter')).toBeNull();
    expect(text('focus-progress')).toBe('640 this session');
    expect(bar('focus-progress')).toBeNull();
    expect(bar('spine-progress')).toBeNull();
    expect(screen.getByTestId('spine-progress').getAttribute('title')).toMatch(/^\d+ words$/);
  });

  it('render nothing when targets are hidden or no project is open', () => {
    settings.showTargets = false;
    renderAll();
    for (const id of ['target-meter', 'spine-progress', 'focus-progress']) expect(screen.queryByTestId(id)).toBeNull();
    settings.showTargets = true;
    flushSync();
    expect(screen.getByTestId('target-meter')).toBeTruthy();
    project.info = null;
    flushSync();
    for (const id of ['target-meter', 'spine-progress', 'focus-progress']) expect(screen.queryByTestId(id)).toBeNull();
  });

  it('follow the UI language (number grouping and words)', () => {
    backend.session = { words: 1840, chars: 1 };
    renderAll();
    return stats.refresh().then(() => {
      setLocale('id');
      flushSync();
      expect(text('meter-session')).toBe('1.840 dari 1.000 sesi ini');
      expect(text('meter-scene-count')).toBe('4 kata');
    });
  });
});

describe('spine bookmark (P1 #11)', () => {
  const mark = () => screen.queryByTestId('spine-bookmark');

  it('sits on the track at the open scene\'s place in the manuscript, named for it', () => {
    render(SpineProgress);
    const track = screen.getByTestId('spine-track');
    expect(track.contains(mark())).toBe(true);
    const at = manuscriptPosition(binder.tree!, 's1', 'words')!;
    expect(mark()!.dataset.at).toBe(at.toFixed(3));
    expect(mark()!.style.getPropertyValue('--at')).toBe(String(at));
    expect(mark()!.getAttribute('aria-label')).toBe(`Platform: ${Math.round(at * 100)} % into the manuscript`);
    expect(mark()!.getAttribute('title')).toBe('Show Platform in Contents');
    expect(mark()!.textContent).toBe('');
  });

  it('moves on a scene switch and after an autosave changes counts, with no binder_tree', async () => {
    render(SpineProgress);
    backend.calls.length = 0;
    const first = mark()!.dataset.at;
    await binder.select('s4');
    flushSync();
    expect(mark()!.dataset.at).toBe(manuscriptPosition(binder.tree!, 's4', 'words')!.toFixed(3));
    expect(mark()!.dataset.at).not.toBe(first);
    const before = mark()!.dataset.at;
    binder.setCounts('s1', { words: 900, chars: 4000 });
    flushSync();
    expect(mark()!.dataset.at).toBe(manuscriptPosition(binder.tree!, 's4', 'words')!.toFixed(3));
    expect(mark()!.dataset.at).not.toBe(before);
    expect(backend.callsOf('binder_tree')).toEqual([]);
  });

  it('without a project target the track is a bare hairline (no --p); hidden targets take it all away', () => {
    project.info = { ...project.info!, targets: { project: null, session: null, unit: 'words' } };
    render(SpineProgress);
    expect(screen.getByTestId('spine-track').querySelector('[style*="--p"]')).toBeNull();
    expect(mark()).not.toBeNull();
    settings.showTargets = false;
    flushSync();
    expect(screen.queryByTestId('spine-track')).toBeNull();
    expect(mark()).toBeNull();
  });

  it('shows no bookmark without an open manuscript scene', () => {
    editorSession.reset();
    render(SpineProgress);
    expect(screen.getByTestId('spine-track')).toBeTruthy();
    expect(mark()).toBeNull();
  });
});
