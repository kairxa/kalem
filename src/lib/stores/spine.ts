import type { View } from './ui.svelte';

export type ContentsSection = 'manuscript' | 'codex' | 'research' | 'collections' | 'trash';
export type Room = 'write' | 'board' | 'plot' | 'codex' | 'history';

export function activeRoom(s: { view: View; codexDesk: boolean }): Room | null {
  switch (s.view) {
    case 'write':
      return s.codexDesk ? 'codex' : 'write';
    case 'corkboard':
    case 'outliner':
      return 'board';
    case 'plot':
    case 'plan':
    case 'timeline':
      return 'plot';
    case 'codex':
    case 'names':
      return 'codex';
    case 'history':
      return 'history';
    case 'research':
    case 'welcome':
      return null;
  }
}

export function sectionAt(headings: readonly { section: ContentsSection; top: number }[], line: number): ContentsSection {
  let best: { section: ContentsSection; top: number } | null = null;
  for (const h of headings) {
    if (h.top <= line && (!best || h.top >= best.top)) best = h;
  }
  return best?.section ?? 'manuscript';
}

export function readingLine(clientHeight: number, scrollTop: number, scrollHeight: number): number {
  const third = clientHeight / 3;
  const max = Math.max(0, scrollHeight - clientHeight);
  const slide = Math.min(max, clientHeight - third);
  return third + Math.max(0, slide - (max - scrollTop));
}

export interface SpineTick {
  id: string;
  at: number;
}

export function beatTicks(places: readonly { beat: { id: string }; expected: number; actual: number | null }[]): { targets: SpineTick[]; placed: SpineTick[] } {
  const clamp = (x: number) => Math.min(1, Math.max(0, x));
  return {
    targets: places.map((p) => ({ id: p.beat.id, at: clamp(p.expected) })),
    placed: places.filter((p) => p.actual !== null).map((p) => ({ id: p.beat.id, at: clamp(p.actual!) })),
  };
}
