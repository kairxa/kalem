export interface MobileCommentComposerState {
  draftId: string;
  kind: 'comment' | 'footnote';
  docId: string;
  quote: string;
  from: number;
  to: number;
  lo?: number;
  hi?: number;
  prefix?: string;
  suffix?: string;
}

export interface MobileCommentDraft extends MobileCommentComposerState {
  text: string;
}

function storageKey(projectId: string): string {
  return `kalem.mobileDrafts.${projectId}`;
}

function finiteOr(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

function optString(v: unknown): string | undefined {
  return typeof v === 'string' ? v : undefined;
}

export function parseStoredDraft(item: unknown): MobileCommentDraft | null {
  if (!item || typeof item !== 'object') return null;
  const d = item as Partial<MobileCommentDraft>;
  if (typeof d.draftId !== 'string' || typeof d.docId !== 'string' || typeof d.text !== 'string') return null;
  if (d.text.trim().length === 0) return null;
  const from = finiteOr(d.from, 0);
  const to = finiteOr(d.to, 0);
  return {
    draftId: d.draftId,
    kind: d.kind === 'footnote' ? 'footnote' : 'comment',
    docId: d.docId,
    quote: typeof d.quote === 'string' ? d.quote : '',
    from,
    to,
    lo: finiteOr(d.lo, from),
    hi: finiteOr(d.hi, to),
    prefix: optString(d.prefix),
    suffix: optString(d.suffix),
    text: d.text,
  };
}

export function loadProjectDrafts(projectId: string | null): Map<string, MobileCommentDraft> {
  const drafts = new Map<string, MobileCommentDraft>();
  if (!projectId || typeof localStorage === 'undefined') return drafts;
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    if (!raw) return drafts;
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) return drafts;
    for (const item of parsed) {
      const draft = parseStoredDraft(item);
      if (draft) drafts.set(draft.draftId, draft);
    }
    return drafts;
  } catch {
    return new Map();
  }
}

export function saveProjectDrafts(projectId: string | null, drafts: ReadonlyMap<string, MobileCommentDraft>): void {
  if (!projectId || typeof localStorage === 'undefined') return;
  try {
    const list = Array.from(drafts.values()).filter((d) => d.text.trim().length > 0);
    if (list.length > 0) {
      localStorage.setItem(storageKey(projectId), JSON.stringify(list));
    } else {
      localStorage.removeItem(storageKey(projectId));
    }
  } catch {
    return;
  }
}

export function remapAnchorRange<T extends { from: number; to: number; lo?: number; hi?: number }>(
  item: T,
  mapPos: (pos: number, assoc?: number) => number,
): T | null {
  const from = mapPos(item.from, 1);
  const to = Math.max(from, mapPos(item.to, -1));
  const lo = mapPos(item.lo ?? item.from, -1);
  const hi = Math.max(lo, mapPos(item.hi ?? item.to, 1));
  if (from === item.from && to === item.to && lo === item.lo && hi === item.hi) return null;
  return { ...item, from, to, lo, hi };
}

export function anchorChanged(
  prev: { from: number; to: number; lo?: number; hi?: number; quote: string },
  from: number,
  to: number,
  quote: string,
): boolean {
  return prev.from !== from || prev.to !== to || prev.lo !== from || prev.hi !== to || prev.quote !== quote;
}
