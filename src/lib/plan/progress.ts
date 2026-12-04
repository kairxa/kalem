import type { BinderTree, CodexEntry, ProjectInfo } from '../ipc';
import { characterEntries, chartDone, filled, planFolders, planScenes, STEPS, type StepNo } from './steps';

export type StepState = 'empty' | 'partial' | 'done';

export interface StepProgress {
  step: StepNo;
  state: StepState;
  done: number;
  total: number;
}

export function stateOf(done: number, total: number): StepState {
  if (total === 0 || done === 0) return 'empty';
  return done >= total ? 'done' : 'partial';
}

const of = (step: StepNo, done: number, total: number): StepProgress => ({ step, state: stateOf(done, total), done, total });

export function planProgress(tree: BinderTree | null, info: Pick<ProjectInfo, 'logline' | 'synopsis'> | null, entries: readonly CodexEntry[]): StepProgress[] {
  const chars = characterEntries(entries);
  const folders = planFolders(tree);
  const scenes = planScenes(tree);
  const count = <T>(list: readonly T[], ok: (x: T) => boolean) => list.reduce((n, x) => (ok(x) ? n + 1 : n), 0);
  const out: Record<StepNo, StepProgress> = {
    1: of(1, filled(info?.logline) ? 1 : 0, 1),
    2: of(2, filled(info?.synopsis) ? 1 : 0, 1),
    3: of(3, count(chars, (e) => filled(e.summary)), chars.length),
    4: of(4, count(folders, (f) => filled(f.node.synopsis)), folders.length),
    5: of(5, count(chars, chartDone), chars.length),
    6: of(6, scenes.length, scenes.length),
    7: of(7, count(scenes, (s) => filled(s.synopsis)), scenes.length),
  };
  return STEPS.map((s) => out[s]);
}

export function firstOpenStep(progress: readonly StepProgress[]): StepNo {
  return progress.find((p) => p.state !== 'done')?.step ?? 1;
}
