import type { ComicFormat } from '../ipc/types/ComicFormat';
import type { PageSide } from '../ipc/types/PageSide';
import type { BlockKind, StoryboardDoc } from './ast';

type GhostKind = 'opening_blank' | 'straddle_end';
type RevealStatus = 'pass' | 'warn';
type SpreadRowKind = 'pair' | 'span' | 'diag' | 'linear';

export type SpreadSlot =
  | { kind: 'ghost'; ghost: GhostKind; side: PageSide }
  | {
      kind: 'block';
      block_index: number;
      block_kind: BlockKind;
      folio_start: number;
      folio_end: number;
      side: PageSide;
      reveal?: RevealStatus;
    };

export interface SpreadRow {
  index: number;
  kind: SpreadRowKind;
  slots: SpreadSlot[];
  turn_after: boolean;
}

interface ChapterEndNext {
  side: PageSide;
  folio: number;
}

export interface SpreadLayout {
  format: ComicFormat;
  lead_side: PageSide;
  trail_side: PageSide;
  first_page_side: PageSide;
  first_folio: number;
  page_count: number;
  page_target: number | null;
  script_only: boolean;
  rows: SpreadRow[];
  straddle_blocks: number[];
  reveal_passes: number;
  reveal_warns: number;
  next_chapter: ChapterEndNext;
}

interface LayoutState {
  leadSide: PageSide;
  trailSide: PageSide;
  rows: SpreadRow[];
  straddleBlocks: number[];
  revealPasses: number;
  revealWarns: number;
  slot: 0 | 1;
  pendingGhost: GhostKind | null;
  openLead: SpreadSlot | null;
  folio: number;
}

function leadAndTrail(format: ComicFormat): [PageSide, PageSide] {
  return format === 'manga' ? ['right', 'left'] : ['left', 'right'];
}

function layoutWebtoon(
  doc: StoryboardDoc,
  firstPageSide: PageSide,
  startFolio: number,
  target: number | null,
  leadSide: PageSide,
  trailSide: PageSide,
): SpreadLayout {
  let folio = startFolio;
  const rows: SpreadRow[] = doc.blocks.map((block, i) => {
    const span = block.kind === 'spread' ? 2 : 1;
    const f0 = folio;
    const f1 = folio + span - 1;
    folio += span;
    return {
      index: i,
      kind: 'linear',
      slots: [
        {
          kind: 'block',
          block_index: block.index,
          block_kind: block.kind,
          folio_start: f0,
          folio_end: f1,
          side: leadSide,
        },
      ],
      turn_after: false,
    };
  });
  return {
    format: 'webtoon',
    lead_side: leadSide,
    trail_side: trailSide,
    first_page_side: firstPageSide,
    first_folio: startFolio,
    page_count: folio - startFolio,
    page_target: target,
    script_only: true,
    rows,
    straddle_blocks: [],
    reveal_passes: 0,
    reveal_warns: 0,
    next_chapter: { side: leadSide, folio },
  };
}

function recordReveal(state: LayoutState, hasReveal: boolean, passes: boolean): RevealStatus | undefined {
  if (!hasReveal) return undefined;
  if (passes) {
    state.revealPasses += 1;
    return 'pass';
  }
  state.revealWarns += 1;
  return 'warn';
}

function placeSingle(state: LayoutState, blockIndex: number, kind: BlockKind, hasReveal: boolean): void {
  const f = state.folio;
  state.folio += 1;
  if (state.slot === 0) {
    const reveal = recordReveal(state, hasReveal, state.rows.length > 0);
    state.openLead = {
      kind: 'block',
      block_index: blockIndex,
      block_kind: kind,
      folio_start: f,
      folio_end: f,
      side: state.leadSide,
      ...(reveal ? { reveal } : {}),
    };
    state.slot = 1;
    return;
  }
  const reveal = recordReveal(state, hasReveal, false);
  const lead: SpreadSlot = state.openLead ?? {
    kind: 'ghost',
    ghost: state.pendingGhost ?? 'opening_blank',
    side: state.leadSide,
  };
  state.openLead = null;
  state.pendingGhost = null;
  const trail: SpreadSlot = {
    kind: 'block',
    block_index: blockIndex,
    block_kind: kind,
    folio_start: f,
    folio_end: f,
    side: state.trailSide,
    ...(reveal ? { reveal } : {}),
  };
  state.rows.push({ index: state.rows.length, kind: 'pair', slots: [lead, trail], turn_after: false });
  state.slot = 0;
}

function placeSpread(state: LayoutState, blockIndex: number, hasReveal: boolean): void {
  const f0 = state.folio;
  const f1 = f0 + 1;
  state.folio += 2;
  if (state.slot === 0) {
    const rowIdx = state.rows.length;
    const reveal = recordReveal(state, hasReveal, rowIdx > 0);
    state.rows.push({
      index: rowIdx,
      kind: 'span',
      slots: [
        {
          kind: 'block',
          block_index: blockIndex,
          block_kind: 'spread',
          folio_start: f0,
          folio_end: f1,
          side: state.leadSide,
          ...(reveal ? { reveal } : {}),
        },
      ],
      turn_after: false,
    });
    return;
  }
  if (state.openLead) {
    state.rows.push({ index: state.rows.length, kind: 'pair', slots: [state.openLead], turn_after: false });
    state.openLead = null;
  }
  const reveal = recordReveal(state, hasReveal, false);
  state.straddleBlocks.push(blockIndex);
  state.rows.push({
    index: state.rows.length,
    kind: 'diag',
    slots: [
      {
        kind: 'block',
        block_index: blockIndex,
        block_kind: 'spread',
        folio_start: f0,
        folio_end: f1,
        side: state.trailSide,
        ...(reveal ? { reveal } : {}),
      },
    ],
    turn_after: false,
  });
  state.pendingGhost = 'straddle_end';
}

export function layoutStoryboard(
  doc: StoryboardDoc,
  format: ComicFormat,
  firstPageSide: PageSide,
  firstFolio = 1,
  pageTarget: number | null = null,
): SpreadLayout {
  const startFolio = Math.min(9999, Math.max(1, Math.floor(firstFolio)));
  const target = pageTarget !== null && pageTarget >= 1 && pageTarget <= 500 ? pageTarget : null;
  const [leadSide, trailSide] = leadAndTrail(format);

  if (format === 'webtoon') {
    return layoutWebtoon(doc, firstPageSide, startFolio, target, leadSide, trailSide);
  }

  const slot: 0 | 1 = firstPageSide === leadSide ? 0 : 1;
  const state: LayoutState = {
    leadSide,
    trailSide,
    rows: [],
    straddleBlocks: [],
    revealPasses: 0,
    revealWarns: 0,
    slot,
    pendingGhost: slot === 1 ? 'opening_blank' : null,
    openLead: null,
    folio: startFolio,
  };

  for (const block of doc.blocks) {
    if (block.kind === 'spread') placeSpread(state, block.index, block.has_reveal);
    else placeSingle(state, block.index, block.kind, block.has_reveal);
  }
  if (state.openLead) {
    state.rows.push({ index: state.rows.length, kind: 'pair', slots: [state.openLead], turn_after: false });
  }
  for (let i = 0; i + 1 < state.rows.length; i++) {
    const row = state.rows[i];
    if (row.kind !== 'diag') {
      row.turn_after = row.kind === 'span' || (row.kind === 'pair' && row.slots.length === 2);
    }
  }

  return {
    format,
    lead_side: leadSide,
    trail_side: trailSide,
    first_page_side: firstPageSide,
    first_folio: startFolio,
    page_count: state.folio - startFolio,
    page_target: target,
    script_only: false,
    rows: state.rows,
    straddle_blocks: state.straddleBlocks,
    reveal_passes: state.revealPasses,
    reveal_warns: state.revealWarns,
    next_chapter: { side: state.slot === 0 ? leadSide : trailSide, folio: state.folio },
  };
}
