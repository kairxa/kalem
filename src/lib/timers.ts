export const TIMER_NAMES = [
  'update.scheduler',
  'editor.autosave',
  'editor.saveRetry',
  'editor.composingRetry',
  'stats.refresh',
  'codex.mentions',
  'history.blurCheckpoint',
  'search.debounce',
  'ai.prompt',
  'collections.preview',
  'project.openShow',
  'project.openSlow',
  'sync.ago',
  'sync.retryBusy',
  'sync.backoffCountdown',
  'sync.thinningCountdown',
  'sync.trialReminder',
  'sync.syncingDelay',
  'sync.strength',
  'sync.challengePoll',
  'sync.copyStatus',
  'sync.noticeCall',
  'sync.noticeDay',
  'sync.noticeLiveRetry',
  'sync.booksCall',
  'sync.answerFeedback',
  'sync.mostSyncedRollover',
  'grammar.debounce',
  'storyboard.sketchAutosave',
  'sprint.tick',
  'drafting.peekHold',
] as const;
export type TimerName = (typeof TIMER_NAMES)[number];

export const TIMER_DEFAULTS: Record<TimerName, 'hold' | 'run'> = {
  'update.scheduler': 'hold',
  'editor.autosave': 'run',
  'editor.saveRetry': 'run',
  'editor.composingRetry': 'run',
  'stats.refresh': 'hold',
  'codex.mentions': 'hold',
  'history.blurCheckpoint': 'hold',
  'search.debounce': 'run',
  'ai.prompt': 'run',
  'collections.preview': 'run',
  'project.openShow': 'run',
  'project.openSlow': 'run',
  'sync.ago': 'hold',
  'sync.retryBusy': 'hold',
  'sync.backoffCountdown': 'run',
  'sync.thinningCountdown': 'run',
  'sync.trialReminder': 'hold',
  'sync.syncingDelay': 'hold',
  'sync.strength': 'run',
  'sync.challengePoll': 'hold',
  'sync.copyStatus': 'run',
  'sync.noticeCall': 'hold',
  'sync.noticeDay': 'hold',
  'sync.noticeLiveRetry': 'hold',
  'sync.booksCall': 'hold',
  'sync.answerFeedback': 'hold',
  'sync.mostSyncedRollover': 'hold',
  'grammar.debounce': 'run',
  'storyboard.sketchAutosave': 'run',
  'sprint.tick': 'run',
  'drafting.peekHold': 'run',
};

const MOCK = import.meta.env.MODE === 'mock';
const held = new Set<TimerName>();

interface Armed {
  name: TimerName;
  due: boolean;
  fire: () => void;
}
const armed = new Set<Armed>();

export function later(name: TimerName, ms: number, fn: () => void): () => void {
  if (!MOCK) {
    const id = setTimeout(fn, ms);
    return () => clearTimeout(id);
  }
  let id: ReturnType<typeof setTimeout> | undefined;
  const t: Armed = {
    name,
    due: false,
    fire: () => {
      if (!armed.delete(t)) return;
      clearTimeout(id);
      fn();
    },
  };
  armed.add(t);
  id = setTimeout(() => {
    if (held.has(name)) t.due = true;
    else t.fire();
  }, ms);
  return () => {
    armed.delete(t);
    clearTimeout(id);
  };
}

const of = (name: TimerName) => [...armed].filter((t) => t.name === name);

export const timerHolds = {
  hold(name: TimerName): void {
    held.add(name);
  },
  release(name: TimerName): void {
    held.delete(name);
    for (const t of of(name)) if (t.due) t.fire();
  },
  flush(name: TimerName): number {
    const due = of(name);
    for (const t of due) t.fire();
    return due.length;
  },
  pending: (name: TimerName): number => of(name).length,
  held: (): TimerName[] => [...held],
};
