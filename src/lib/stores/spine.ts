export type ContentsSection = 'manuscript' | 'codex' | 'research' | 'collections' | 'trash';
export type SpineSection = ContentsSection | 'search' | 'history';

export interface SpineState {
  history: boolean;
  searching: boolean;
  contentsOpen: boolean;
  contentsSection: ContentsSection;
  collectionBoard: boolean;
  trashedScene: boolean;
  codexDesk: boolean;
  researchDesk?: boolean;
}

export function spineMark(s: SpineState): SpineSection {
  if (s.history) return 'history';
  if (s.searching) return 'search';
  if (s.contentsOpen) return s.contentsSection;
  return deskSection(s);
}

export function deskSection(s: Pick<SpineState, 'collectionBoard' | 'trashedScene' | 'codexDesk' | 'researchDesk'>): ContentsSection {
  if (s.collectionBoard) return 'collections';
  if (s.trashedScene) return 'trash';
  if (s.codexDesk) return 'codex';
  if (s.researchDesk) return 'research';
  return 'manuscript';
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
