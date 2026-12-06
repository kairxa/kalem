import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { ipc, type ProjectInfo } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { stats } from './stats.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;

beforeEach(async () => {
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
  await vi.waitFor(() => expect(stats.status).not.toBeNull());
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  stats.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

it('a non-discarding open retries securing buffers before sending project_open', async () => {
  const old = project.info;
  const secure = vi.spyOn(editorSession, 'secure').mockResolvedValue(['unsafe-scene']);
  backend.calls.length = 0;
  const reopen = () => project.open('/home/me/lantern', { quiet: true, allowDiscard: false });

  expect(await reopen()).toBe(false);
  expect(await reopen()).toBe(false);
  expect(secure).toHaveBeenCalledTimes(2);
  expect(project.info).toBe(old);
  expect(backend.callsOf('project_open')).toHaveLength(0);

  secure.mockResolvedValue([]);
  expect(await reopen()).toBe(true);
  expect(backend.callsOf('project_open')).toEqual([{ path: '/home/me/lantern' }]);
});

describe('project store: targets', () => {
  it('setTargets writes targets_set and replaces the info, with no other IPC', async () => {
    backend.calls.length = 0;
    const targets = { project: 120000, session: null, unit: 'chars' as const };
    expect(await project.setTargets(targets)).toBe(true);
    expect(backend.callsOf('targets_set')).toEqual([{ targets }]);
    expect(project.info?.targets).toEqual(targets);
    expect(stats.unit).toBe('chars');
    expect(backend.calls.map((c) => c.cmd)).toEqual(['targets_set']);
  });

  it('overlapping edits queue and merge: a slow write never loses the other field', async () => {
    let release!: () => void;
    backend.targetsGate = new Promise((r) => (release = r));
    const first = project.setTargets({ project: 50000 });
    const second = project.setTargets({ unit: 'chars' });
    await Promise.resolve();
    expect(backend.callsOf('targets_set')).toHaveLength(1);
    release();
    expect(await first).toBe(true);
    expect(await second).toBe(true);
    expect(backend.callsOf('targets_set')).toEqual([
      { targets: { project: 50000, session: 1000, unit: 'words' } },
      { targets: { project: 50000, session: 1000, unit: 'chars' } },
    ]);
    expect(project.info?.targets).toEqual({ project: 50000, session: 1000, unit: 'chars' });
  });

  it('a failed edit does not leak into the next one', async () => {
    expect(await project.setTargets({ project: 0 })).toBe(false);
    expect(await project.setTargets({ unit: 'chars' })).toBe(true);
    expect(backend.callsOf('targets_set').at(-1)).toEqual({ targets: { project: 90000, session: 1000, unit: 'chars' } });
    ui.reset();
  });

  it('a rejected target toasts and keeps the old info', async () => {
    const before = project.info;
    expect(await project.setTargets({ project: 0, session: null, unit: 'words' })).toBe(false);
    expect(project.info).toBe(before);
    expect(ui.toasts.at(-1)?.kind).toBe('error');
  });

  it('closing resets the stats; nothing to set without a project', async () => {
    await project.close();
    expect(stats.status).toBeNull();
    expect(await project.setTargets({ project: 1, session: 1, unit: 'words' })).toBe(false);
  });
});

describe('project store: plot settings (M7a)', () => {
  function stubPlot(fail?: (n: number) => boolean) {
    const seen: unknown[] = [];
    let gate: Promise<void> = Promise.resolve();
    const answer = async <T>(apply: (info: ProjectInfo) => ProjectInfo, arg: T) => {
      seen.push(structuredClone(arg));
      await gate;
      if (fail?.(seen.length)) throw { kind: 'invalid', message: 'nope' };
      return apply(project.info!);
    };
    vi.spyOn(ipc, 'plotlinesSet').mockImplementation((plotlines) => answer((i) => ({ ...i, plotlines }), plotlines));
    vi.spyOn(ipc, 'plotSet').mockImplementation((plot) => answer((i) => ({ ...i, plot }), plot));
    return {
      seen,
      hold(): () => void {
        let release!: () => void;
        gate = new Promise((r) => (release = r));
        return release;
      },
    };
  }

  it('two quick plotline edits both land: the second edits what the first returned', async () => {
    const s = stubPlot();
    const release = s.hold();
    const first = project.setPlotlines((list) => [...list, { id: 'main', name: 'Main plot' }]);
    const second = project.setPlotlines((list) => list.map((p) => (p.id === 'main' ? { ...p, name: 'The main plot' } : p)));
    await Promise.resolve();
    expect(s.seen).toHaveLength(1);
    release();
    expect(await first).toBe(true);
    expect(await second).toBe(true);
    expect(s.seen).toEqual([[{ id: 'main', name: 'Main plot' }], [{ id: 'main', name: 'The main plot' }]]);
    expect(project.info?.plotlines).toEqual([{ id: 'main', name: 'The main plot' }]);
  });

  it('plot edits queue with plotline edits, in order', async () => {
    const s = stubPlot();
    const release = s.hold();
    const a = project.setPlot((p) => ({ ...p, structure: { template: 'three-act', beats: [] } }));
    const b = project.setPlotlines(() => [{ id: 'x', name: null }]);
    const c = project.setPlot((p) => ({ ...p, columns: [...p.columns, { id: '', title: 'Chapter 1', parent: 'root', after: null }] }));
    release();
    expect(await Promise.all([a, b, c])).toEqual([true, true, true]);
    expect(s.seen).toEqual([
      { structure: { template: 'three-act', beats: [] }, columns: [] },
      [{ id: 'x', name: null }],
      { structure: { template: 'three-act', beats: [] }, columns: [{ id: '', title: 'Chapter 1', parent: 'root', after: null }] },
    ]);
  });

  it('a failure toasts, returns false and does not stop the next edit', async () => {
    const s = stubPlot((n) => n === 1);
    const before = project.info;
    expect(await project.setPlot((p) => ({ ...p, structure: { template: 'snowflake', beats: [] } }))).toBe(false);
    expect(project.info).toBe(before);
    expect(ui.toasts.at(-1)?.kind).toBe('error');
    expect(await project.setPlotlines(() => [{ id: 'main', name: null }])).toBe(true);
    expect(s.seen).toHaveLength(2);
    expect(project.info?.plotlines).toEqual([{ id: 'main', name: null }]);
    ui.reset();
  });

  it('nothing to set without a project', async () => {
    stubPlot();
    await project.close();
    expect(await project.setPlot((p) => p)).toBe(false);
    expect(await project.setPlotlines((l) => l)).toBe(false);
  });
});

describe('project store: reopen the last project at start (alpha.2)', () => {
  const cmds = () => backend.calls.map((c) => c.cmd);
  beforeEach(() => {
    project.info = null;
    ui.view = 'welcome';
    project.starting = true;
    backend.calls.length = 0;
  });

  it('opens what project_startup names, quietly, then says it is done; Welcome waits until then', async () => {
    vi.spyOn(ipc, 'projectStartup').mockResolvedValue({ path: '/home/me/lantern', title: 'The Lantern Ferry', outcome: 'open' });
    const done = vi.spyOn(ipc, 'projectStartupDone');
    const run = project.startup(true);
    expect(project.starting).toBe(true);
    await run;
    expect(project.starting).toBe(false);
    expect(project.info?.root).toBeTruthy();
    expect(ui.view).toBe('write');
    expect(done).toHaveBeenCalledWith(true);
    expect(cmds()).toContain('project_open');
    expect(cmds().indexOf('project_open')).toBeLessThan(cmds().indexOf('project_startup_done'));
  });

  it('nothing to reopen, or turned off in Settings: Welcome, and no open', async () => {
    await project.startup(true);
    expect(project.info).toBeNull();
    expect(project.starting).toBe(false);
    expect(cmds()).toEqual(['project_startup']);
    project.starting = true;
    backend.calls.length = 0;
    await project.startup(false);
    expect(cmds()).toEqual([]);
    expect(project.starting).toBe(false);
  });

  it('skipped when a project is already open (an update restart reopened it)', async () => {
    await project.open('/home/me/lantern');
    backend.calls.length = 0;
    await project.startup(true);
    expect(cmds()).toEqual([]);
    expect(project.starting).toBe(false);
  });

  it.each([
    ['missing', '“The Lantern Ferry” wasn\'t reopened: its folder wasn\'t found.'],
    ['crashed', 'Kalem closed while reopening “The Lantern Ferry” last time, so it started here instead.'],
  ] as const)('%s: Welcome, with a note (a warning, not an error), and no open', async (outcome, text) => {
    vi.spyOn(ipc, 'projectStartup').mockResolvedValue({ path: '/home/me/lantern', title: 'The Lantern Ferry', outcome });
    await project.startup(true);
    expect(project.info).toBeNull();
    expect(cmds()).not.toContain('project_open');
    expect(ui.toasts.map((x) => [x.kind, x.text])).toEqual([['warn', text]]);
  });

  it('an open that fails: Welcome with a note, and done(false) so the next start forgets it', async () => {
    vi.spyOn(ipc, 'projectStartup').mockResolvedValue({ path: '/home/me/lantern', title: 'The Lantern Ferry', outcome: 'open' });
    vi.spyOn(ipc, 'projectOpen').mockRejectedValue(new Error('not a project'));
    const done = vi.spyOn(ipc, 'projectStartupDone');
    await project.startup(true);
    expect(project.info).toBeNull();
    expect(done).toHaveBeenCalledWith(false);
    expect(ui.toasts.map((x) => [x.kind, x.text])).toEqual([['warn', '“The Lantern Ferry” couldn\'t be reopened. Open it from Recent.']]);
  });

  it('a failing project_startup still lets Welcome show', async () => {
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    vi.spyOn(ipc, 'projectStartup').mockRejectedValue(new Error('store'));
    await project.startup(true);
    expect(project.starting).toBe(false);
    expect(project.info).toBeNull();
  });
});

describe('project store: close is single-flight and leaves no project UI behind', () => {
  it('two close() calls in a row close the project once', async () => {
    let release!: () => void;
    backend.holds.set('project_close', new Promise((r) => (release = r)));
    backend.calls.length = 0;
    const first = project.close();
    const second = project.close();
    await vi.waitFor(() => expect(backend.callsOf('project_close')).toHaveLength(1));
    expect(project.busy).toBe(true);
    release();
    await Promise.all([first, second]);
    expect(backend.callsOf('project_close')).toHaveLength(1);
    expect(project.info).toBeNull();
    expect(project.busy).toBe(false);
    expect(ui.view).toBe('welcome');
  });

  it('a close refused by unsafe buffers releases the busy flag', async () => {
    vi.spyOn(editorSession, 'closeAll').mockResolvedValue(false);
    await project.close();
    expect(project.info).not.toBeNull();
    expect(project.busy).toBe(false);
  });

  function dirtyProjectUi() {
    ui.codexReturn = true;
    ui.thesaurusPopover = { word: 'late' } as unknown as typeof ui.thesaurusPopover;
    ui.grammarPopover = { message: 'x' } as unknown as typeof ui.grammarPopover;
  }

  it('close clears the codex return and the writing popovers', async () => {
    dirtyProjectUi();
    await project.close();
    expect(ui.codexReturn).toBe(false);
    expect(ui.thesaurusPopover).toBeNull();
    expect(ui.grammarPopover).toBeNull();
  });

  it('opening another project clears the codex return and the writing popovers', async () => {
    dirtyProjectUi();
    expect(await project.open('/home/me/lantern')).toBe(true);
    expect(ui.codexReturn).toBe(false);
    expect(ui.thesaurusPopover).toBeNull();
    expect(ui.grammarPopover).toBeNull();
  });
});
