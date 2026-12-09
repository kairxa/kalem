use serde::{Deserialize, Serialize};

use super::ast::{BlockKind, StoryboardDoc};
use crate::core::model::{ComicFormat, PageSide};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GhostKind {
    OpeningBlank,
    StraddleEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RevealStatus {
    Pass,
    Warn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpreadSlot {
    Ghost {
        ghost: GhostKind,
        side: PageSide,
    },
    Block {
        block_index: usize,
        block_kind: BlockKind,
        folio_start: u32,
        folio_end: u32,
        side: PageSide,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reveal: Option<RevealStatus>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpreadRowKind {
    Pair,
    Span,
    Diag,
    Linear,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpreadRow {
    pub index: usize,
    pub kind: SpreadRowKind,
    pub slots: Vec<SpreadSlot>,
    pub turn_after: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterEndNext {
    pub side: PageSide,
    pub folio: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpreadLayout {
    pub format: ComicFormat,
    pub lead_side: PageSide,
    pub trail_side: PageSide,
    pub first_page_side: PageSide,
    pub first_folio: u32,
    pub page_count: u32,
    pub page_target: Option<u32>,
    pub script_only: bool,
    pub rows: Vec<SpreadRow>,
    pub straddle_blocks: Vec<usize>,
    pub reveal_passes: u32,
    pub reveal_warns: u32,
    pub next_chapter: ChapterEndNext,
}

pub fn lead_and_trail(format: ComicFormat) -> (PageSide, PageSide) {
    match format {
        ComicFormat::Manga => (PageSide::Right, PageSide::Left),
        ComicFormat::Comic | ComicFormat::Webtoon => (PageSide::Left, PageSide::Right),
    }
}

pub const MAX_FIRST_FOLIO: u32 = 9_999;

pub fn layout(
    doc: &StoryboardDoc,
    format: ComicFormat,
    first_page_side: PageSide,
    first_folio: u32,
    page_target: Option<u32>,
) -> SpreadLayout {
    let first_folio = first_folio.clamp(1, MAX_FIRST_FOLIO);
    let page_target = page_target.filter(|&t| (1..=500).contains(&t));
    let (lead_side, trail_side) = lead_and_trail(format);

    if format == ComicFormat::Webtoon {
        let mut folio = first_folio;
        let mut rows = Vec::with_capacity(doc.blocks.len());
        for (i, block) in doc.blocks.iter().enumerate() {
            let span = if block.kind == BlockKind::Spread {
                2
            } else {
                1
            };
            let f0 = folio;
            let f1 = folio.saturating_add(span - 1);
            folio = folio.saturating_add(span);
            rows.push(SpreadRow {
                index: i,
                kind: SpreadRowKind::Linear,
                slots: vec![SpreadSlot::Block {
                    block_index: block.index,
                    block_kind: block.kind,
                    folio_start: f0,
                    folio_end: f1,
                    side: lead_side,
                    reveal: None,
                }],
                turn_after: false,
            });
        }
        let page_count = folio - first_folio;
        return SpreadLayout {
            format,
            lead_side,
            trail_side,
            first_page_side,
            first_folio,
            page_count,
            page_target,
            script_only: true,
            rows,
            straddle_blocks: Vec::new(),
            reveal_passes: 0,
            reveal_warns: 0,
            next_chapter: ChapterEndNext {
                side: lead_side,
                folio,
            },
        };
    }

    let mut rows: Vec<SpreadRow> = Vec::new();
    let mut straddle_blocks: Vec<usize> = Vec::new();
    let mut reveal_passes = 0u32;
    let mut reveal_warns = 0u32;

    let mut slot: u8 = if first_page_side == lead_side { 0 } else { 1 };
    let mut pending_ghost: Option<GhostKind> = if slot == 1 {
        Some(GhostKind::OpeningBlank)
    } else {
        None
    };
    let mut open_lead: Option<SpreadSlot> = None;
    let mut folio = first_folio;

    for block in &doc.blocks {
        match block.kind {
            BlockKind::Page | BlockKind::Blank => {
                let f = folio;
                folio = folio.saturating_add(1);
                if slot == 0 {
                    let row_idx = rows.len();
                    let reveal = block.has_reveal.then(|| {
                        if row_idx > 0 {
                            reveal_passes += 1;
                            RevealStatus::Pass
                        } else {
                            reveal_warns += 1;
                            RevealStatus::Warn
                        }
                    });
                    open_lead = Some(SpreadSlot::Block {
                        block_index: block.index,
                        block_kind: block.kind,
                        folio_start: f,
                        folio_end: f,
                        side: lead_side,
                        reveal,
                    });
                    slot = 1;
                } else {
                    let reveal = block.has_reveal.then(|| {
                        reveal_warns += 1;
                        RevealStatus::Warn
                    });
                    let lead = open_lead.take().unwrap_or(SpreadSlot::Ghost {
                        ghost: pending_ghost.take().unwrap_or(GhostKind::OpeningBlank),
                        side: lead_side,
                    });
                    let trail = SpreadSlot::Block {
                        block_index: block.index,
                        block_kind: block.kind,
                        folio_start: f,
                        folio_end: f,
                        side: trail_side,
                        reveal,
                    };
                    let row_idx = rows.len();
                    rows.push(SpreadRow {
                        index: row_idx,
                        kind: SpreadRowKind::Pair,
                        slots: vec![lead, trail],
                        turn_after: false,
                    });
                    slot = 0;
                }
            }
            BlockKind::Spread => {
                let f0 = folio;
                let f1 = folio.saturating_add(1);
                folio = folio.saturating_add(2);
                if slot == 0 {
                    let row_idx = rows.len();
                    let reveal = block.has_reveal.then(|| {
                        if row_idx > 0 {
                            reveal_passes += 1;
                            RevealStatus::Pass
                        } else {
                            reveal_warns += 1;
                            RevealStatus::Warn
                        }
                    });
                    rows.push(SpreadRow {
                        index: row_idx,
                        kind: SpreadRowKind::Span,
                        slots: vec![SpreadSlot::Block {
                            block_index: block.index,
                            block_kind: BlockKind::Spread,
                            folio_start: f0,
                            folio_end: f1,
                            side: lead_side,
                            reveal,
                        }],
                        turn_after: false,
                    });
                } else {
                    if let Some(lead) = open_lead.take() {
                        let row_idx = rows.len();
                        rows.push(SpreadRow {
                            index: row_idx,
                            kind: SpreadRowKind::Pair,
                            slots: vec![lead],
                            turn_after: false,
                        });
                    }
                    let reveal = block.has_reveal.then(|| {
                        reveal_warns += 1;
                        RevealStatus::Warn
                    });
                    straddle_blocks.push(block.index);
                    let row_idx = rows.len();
                    rows.push(SpreadRow {
                        index: row_idx,
                        kind: SpreadRowKind::Diag,
                        slots: vec![SpreadSlot::Block {
                            block_index: block.index,
                            block_kind: BlockKind::Spread,
                            folio_start: f0,
                            folio_end: f1,
                            side: trail_side,
                            reveal,
                        }],
                        turn_after: false,
                    });
                    pending_ghost = Some(GhostKind::StraddleEnd);
                }
            }
        }
    }

    if let Some(lead) = open_lead.take() {
        let row_idx = rows.len();
        rows.push(SpreadRow {
            index: row_idx,
            kind: SpreadRowKind::Pair,
            slots: vec![lead],
            turn_after: false,
        });
    }

    let row_count = rows.len();
    for (i, row) in rows.iter_mut().enumerate() {
        if i + 1 < row_count && row.kind != SpreadRowKind::Diag {
            let has_trail = match row.kind {
                SpreadRowKind::Span => true,
                SpreadRowKind::Pair => row.slots.len() == 2,
                SpreadRowKind::Diag | SpreadRowKind::Linear => false,
            };
            row.turn_after = has_trail;
        }
    }

    let page_count = folio - first_folio;
    let next_side = if slot == 0 { lead_side } else { trail_side };

    SpreadLayout {
        format,
        lead_side,
        trail_side,
        first_page_side,
        first_folio,
        page_count,
        page_target,
        script_only: false,
        rows,
        straddle_blocks,
        reveal_passes,
        reveal_warns,
        next_chapter: ChapterEndNext {
            side: next_side,
            folio,
        },
    }
}

pub fn chapter_end_next(
    doc: &StoryboardDoc,
    format: ComicFormat,
    first_page_side: PageSide,
    first_folio: u32,
) -> ChapterEndNext {
    layout(doc, format, first_page_side, first_folio, None).next_chapter
}
