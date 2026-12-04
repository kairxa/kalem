import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../i18n';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { STATS_REFRESH_MS, formatCount, formatNumber, stats } from './stats.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;

beforeEach(async () => {
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
  await vi.waitFor(() => expect(stats.status).not.toBeNull());
});

afterEach(() => {
  vi.useRealTimers();
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

describe('stats store', () => {
  it('reads session_status on open, for the device setting', () => {
    expect(backend.callsOf('session_status')).toEqual([{ mode: 'app_opened' }]);
    expect(stats.status?.mode).toBe('app_opened');
  });

  it('derives counts and progress in the project unit, switching with no IPC', async () => {
    backend.session = { words: 640, chars: 3100 };
    await stats.refresh();
    const total = binder.tree!.manuscript.counts;
    expect(stats.unit).toBe('words');
    expect(stats.projectCount).toBe(total.words);
    expect(stats.sessionCount).toBe(640);
    expect(stats.sessionProgress).toBeCloseTo(0.64);
    expect(stats.projectProgress).toBeCloseTo(total.words / 90000);
    expect(stats.sessionText).toBe('640 of 1,000 this session');

    backend.calls.length = 0;
    project.info = { ...project.info!, targets: { project: null, session: null, unit: 'chars' } };
    expect(stats.unit).toBe('chars');
    expect(stats.sessionCount).toBe(3100);
    expect(stats.projectCount).toBe(total.chars);
    expect(stats.sessionProgress).toBeNull();
    expect(stats.projectProgress).toBeNull();
    expect(stats.sessionText).toBe('3,100 this session');
    expect(backend.calls).toEqual([]);
  });

  it('caps progress at 1 and words the mode', async () => {
    backend.session = { words: 5000, chars: 1 };
    settings.sessionMode = 'midnight';
    try {
      await stats.refresh();
      expect(stats.sessionProgress).toBe(1);
      expect(stats.sessionText).toBe('5,000 of 1,000 today');
    } finally {
      settings.sessionMode = 'app_opened';
    }
  });

  it('formats in the UI locale', () => {
    expect(formatNumber(1840)).toBe('1,840');
    expect(formatCount(1840, 'words')).toBe('1,840 words');
    expect(formatCount(1, 'chars')).toBe('1 character');
    expect(formatCount(2, 'chars')).toBe('2 characters');
    setLocale('id');
    expect(formatNumber(1840)).toBe('1.840');
    expect(formatCount(1840, 'words')).toBe('1.840 kata');
  });

  it('refreshSoon debounces a burst into one call', async () => {
    vi.useFakeTimers();
    backend.calls.length = 0;
    stats.refreshSoon();
    stats.refreshSoon();
    stats.refreshSoon();
    expect(backend.callsOf('session_status')).toEqual([]);
    await vi.advanceTimersByTimeAsync(STATS_REFRESH_MS);
    expect(backend.callsOf('session_status').length).toBe(1);
  });

  it('a failed refresh keeps the last status and only logs', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const before = stats.status;
    backend.sessionQueue.push({ error: { kind: 'io', message: 'disk gone' } });
    await stats.refresh();
    expect(stats.status).toBe(before);
    expect(warn).toHaveBeenCalled();
    expect(ui.toasts).toEqual([]);
  });

  it('reset clears, and nothing is fetched without a project', async () => {
    stats.reset();
    expect(stats.status).toBeNull();
    project.info = null;
    backend.calls.length = 0;
    await stats.refresh();
    expect(backend.calls).toEqual([]);
    expect(stats.sessionCount).toBe(0);
  });
});
