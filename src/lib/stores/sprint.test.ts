import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { drafting } from './drafting.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { sprint } from './sprint.svelte';
import { ui } from './ui.svelte';

beforeEach(async () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-12-18T12:00:00Z'));
  new TestBackend().install();
  ui.reset();
  sprint.reset();
  drafting.reset();
  await project.open('/home/me/lantern');
});

afterEach(async () => {
  sprint.reset();
  drafting.reset();
  ui.reset();
  await project.close();
  clearMocks();
  vi.useRealTimers();
});

describe('Quiet Sprint Timer', () => {
  it('counts down in whole minutes, tallies per-save word deltas, and reaches without interrupting', async () => {
    await editorSession.open('s1');
    const started = await sprint.start({ durationMin: 10, enterFocus: false, veilDuringSprint: false });
    expect(started).toBe(true);
    expect(sprint.status).toBe('running');
    expect(sprint.remainingLabel).toBe('10 min');

    await editorSession.edit(
      's1',
      (state) => ({
        changes: {
          from: 0,
          to: state.doc.length,
          insert: 'The ferry was late tonight under amber mist and lanterns.',
        },
      }),
      () => true,
    );
    await editorSession.flush('s1');
    expect(sprint.netWords).toBeGreaterThan(0);

    vi.advanceTimersByTime(9 * 60_000 + 30_000);
    sprint.reconcileNow();
    expect(sprint.remainingLabel).toBe('<1 min');

    vi.advanceTimersByTime(35_000);
    await vi.runAllTimersAsync();
    expect(sprint.status).toBe('reached');
    expect(sprint.overflow).toBe(false);

    sprint.keepGoing();
    expect(sprint.overflow).toBe(true);

    await sprint.finish();
    expect(sprint.status).toBe('idle');
    expect(sprint.overflow).toBe(false);
  });

  it('releases Veil on finish only when Sprint claimed it, not when the writer enabled Veil manually', async () => {
    ui.setFocus(true);
    const started = await sprint.start({ durationMin: 10, enterFocus: true, veilDuringSprint: true });
    expect(started).toBe(true);
    expect(drafting.veilActive).toBe(true);
    expect(drafting.veilOwnedBySprint).toBe(true);

    await sprint.finish();
    expect(drafting.veilActive).toBe(false);

    drafting.setVeil(true);
    expect(drafting.veilOwnedBySprint).toBe(false);
    await sprint.start({ durationMin: 10, enterFocus: true, veilDuringSprint: true });
    expect(drafting.veilOwnedBySprint).toBe(false);

    await sprint.finish();
    expect(drafting.veilActive).toBe(true);
  });

  it('clears an active sprint cleanly on project close', async () => {
    await sprint.start({ durationMin: 15, enterFocus: false, veilDuringSprint: false });
    expect(sprint.status).toBe('running');
    await project.close();
    expect(sprint.status).toBe('idle');
  });

  it('routes Focus entry through ui.requestFocus when started from another room', async () => {
    ui.view = 'corkboard';
    let requested: boolean | null = null;
    ui.requestFocus = async (on: boolean) => {
      requested = on;
      ui.view = 'write';
      ui.setFocus(on);
    };
    try {
      await sprint.start({ durationMin: 10, enterFocus: true, veilDuringSprint: true });
      expect(requested).toBe(true);
      expect(ui.view).toBe('write');
      expect(ui.focus).toBe(true);
      expect(drafting.veilActive).toBe(true);
    } finally {
      ui.requestFocus = null;
    }
  });

  it('respects settings.veilScope when Veil is active in Focus mode', () => {
    ui.setFocus(true);
    drafting.setVeil(true);
    drafting.setVeilScope('paragraph');
    expect(settings.veilScope).toBe('paragraph');
    expect(drafting.effectiveVeil).toBe('paragraph');
    drafting.startImmediatePeek();
    expect(drafting.effectiveVeil).toBeNull();
    drafting.stopPeek();
    expect(drafting.effectiveVeil).toBe('paragraph');
  });
});
