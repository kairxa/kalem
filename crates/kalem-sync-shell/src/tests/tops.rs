use super::*;

const JOIN_B: usize = 8;
const JOIN_C: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Top {
    Write { dev: u8, file: u8, stale: bool },
    Create { dev: u8, file: u8 },
    Move { dev: u8, file: u8, to: u8 },
    MoveFolder { dev: u8, folder: u8, to: u8 },
    RenameFile { dev: u8, file: u8 },
    Trash { dev: u8, file: u8 },
    Restore { dev: u8, file: u8 },
    DeleteGood { dev: u8, file: u8 },
    ExtIdless { dev: u8, file: u8 },
    ExtStrip { dev: u8, file: u8 },
    ExtCopyScene { dev: u8, file: u8 },
    ExtEditId { dev: u8, file: u8 },
    ExtTemplates { dev: u8, file: u8 },
    ExtMdToTxt { dev: u8, file: u8 },
    ExtBreak { dev: u8, file: u8 },
    ExtNonUtf8 { dev: u8, file: u8 },
    ExtNewDir { dev: u8, file: u8 },
    ExtLock { dev: u8 },
    ExtUnlock { dev: u8 },
    ExtRevisions { dev: u8 },
    ClosedCopy { dev: u8, file: u8 },
    Reopen { dev: u8 },
    HookDead { dev: u8 },
    JoinB,
    JoinC,
}

impl Top {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Write { .. } => "write",
            Self::Create { .. } => "create",
            Self::Move { .. } => "move",
            Self::MoveFolder { .. } => "movefolder",
            Self::RenameFile { .. } => "renamefile",
            Self::Trash { .. } => "trash",
            Self::Restore { .. } => "restore",
            Self::DeleteGood { .. } => "deletegood",
            Self::ExtIdless { .. } => "extidless",
            Self::ExtStrip { .. } => "extstrip",
            Self::ExtCopyScene { .. } => "extcopyscene",
            Self::ExtEditId { .. } => "exteditid",
            Self::ExtTemplates { .. } => "exttemplates",
            Self::ExtMdToTxt { .. } => "extmdtotxt",
            Self::ExtBreak { .. } => "extbreak",
            Self::ExtNonUtf8 { .. } => "extnonutf8",
            Self::ExtNewDir { .. } => "extnewdir",
            Self::ExtLock { .. } => "extlock",
            Self::ExtUnlock { .. } => "extunlock",
            Self::ExtRevisions { .. } => "extrevisions",
            Self::ClosedCopy { .. } => "closedcopy",
            Self::Reopen { .. } => "reopen",
            Self::HookDead { .. } => "hookdead",
            Self::JoinB => "joinb",
            Self::JoinC => "joinc",
        }
    }
}

pub(super) fn gen_tops(seed: u64) -> Vec<Top> {
    let mut rng = SplitMix64::new(seed ^ 0x7c2e_91a4_5bd3_07f1);
    let dev_at = |slot: usize| -> u8 {
        if slot < JOIN_B {
            0
        } else if slot < JOIN_C {
            (slot % 2) as u8
        } else {
            (slot % 3) as u8
        }
    };
    let mut tops = Vec::with_capacity(OPS_PER_SEED);
    for slot in 0..OPS_PER_SEED {
        if slot == 0 {
            tops.push(Top::Create { dev: 0, file: 0 });
            continue;
        }
        if slot == 1 {
            tops.push(Top::Create { dev: 0, file: 1 });
            continue;
        }
        if slot == 2 {
            tops.push(Top::Write {
                dev: 0,
                file: 0,
                stale: false,
            });
            continue;
        }
        if let Some((_, top)) = FORCED.iter().find(|(at, _)| *at == slot) {
            tops.push(*top);
            continue;
        }
        let dev = dev_at(slot);
        let file = rng.below(u64::from(POOL)) as u8;
        tops.push(match rng.below(100) {
            0..=29 => Top::Write {
                dev,
                file,
                stale: rng.below(20) == 0,
            },
            30..=37 => Top::Create { dev, file },
            38..=45 => Top::Move {
                dev,
                file,
                to: rng.below(3) as u8,
            },
            46..=47 => {
                if slot > JOIN_C {
                    Top::MoveFolder {
                        dev,
                        folder: rng.below(2) as u8,
                        to: rng.below(3) as u8,
                    }
                } else {
                    Top::Write {
                        dev,
                        file,
                        stale: false,
                    }
                }
            }
            48..=51 => Top::RenameFile { dev, file },
            52..=55 => Top::Trash { dev, file },
            56..=59 => Top::Restore { dev, file },
            60..=61 => Top::DeleteGood { dev, file },
            62..=65 => Top::ExtIdless { dev, file },
            66..=68 => Top::ExtStrip { dev, file },
            69..=70 => Top::ExtCopyScene { dev, file },
            71..=73 => Top::ExtEditId { dev, file },
            74..=75 => Top::ExtTemplates { dev, file },
            76..=77 => Top::ExtMdToTxt { dev, file },
            78..=80 => Top::ExtBreak { dev, file },
            81..=82 => Top::ExtNonUtf8 { dev, file },
            83 => Top::ExtNewDir { dev, file },
            84..=85 => Top::ExtRevisions { dev },
            86..=87 => Top::ClosedCopy { dev, file },
            88..=90 => Top::Reopen { dev },
            91..=93 => Top::HookDead { dev },
            _ => Top::Write {
                dev,
                file,
                stale: false,
            },
        });
    }
    tops
}

pub(super) fn format_tops(tops: &[Top]) -> String {
    let mut out = String::from("vec![\n");
    for top in tops {
        out.push_str("    Top::");
        out.push_str(&match *top {
            Top::Write { dev, file, stale } => {
                format!("Write {{ dev: {dev}, file: {file}, stale: {stale} }}")
            }
            Top::Create { dev, file } => format!("Create {{ dev: {dev}, file: {file} }}"),
            Top::Move { dev, file, to } => {
                format!("Move {{ dev: {dev}, file: {file}, to: {to} }}")
            }
            Top::MoveFolder { dev, folder, to } => {
                format!("MoveFolder {{ dev: {dev}, folder: {folder}, to: {to} }}")
            }
            Top::RenameFile { dev, file } => {
                format!("RenameFile {{ dev: {dev}, file: {file} }}")
            }
            Top::Trash { dev, file } => format!("Trash {{ dev: {dev}, file: {file} }}"),
            Top::Restore { dev, file } => format!("Restore {{ dev: {dev}, file: {file} }}"),
            Top::DeleteGood { dev, file } => {
                format!("DeleteGood {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtIdless { dev, file } => {
                format!("ExtIdless {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtStrip { dev, file } => {
                format!("ExtStrip {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtCopyScene { dev, file } => {
                format!("ExtCopyScene {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtEditId { dev, file } => {
                format!("ExtEditId {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtTemplates { dev, file } => {
                format!("ExtTemplates {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtMdToTxt { dev, file } => {
                format!("ExtMdToTxt {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtBreak { dev, file } => {
                format!("ExtBreak {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtNonUtf8 { dev, file } => {
                format!("ExtNonUtf8 {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtNewDir { dev, file } => {
                format!("ExtNewDir {{ dev: {dev}, file: {file} }}")
            }
            Top::ExtLock { dev } => format!("ExtLock {{ dev: {dev} }}"),
            Top::ExtUnlock { dev } => format!("ExtUnlock {{ dev: {dev} }}"),
            Top::ExtRevisions { dev } => format!("ExtRevisions {{ dev: {dev} }}"),
            Top::ClosedCopy { dev, file } => {
                format!("ClosedCopy {{ dev: {dev}, file: {file} }}")
            }
            Top::Reopen { dev } => format!("Reopen {{ dev: {dev} }}"),
            Top::HookDead { dev } => format!("HookDead {{ dev: {dev} }}"),
            Top::JoinB => "JoinB".to_owned(),
            Top::JoinC => "JoinC".to_owned(),
        });
        out.push_str(",\n");
    }
    out.push(']');
    out
}

pub(super) fn shrink_tops(tops: &[Top], mut failing: impl FnMut(&[Top]) -> bool) -> Vec<Top> {
    let mut kept: Vec<Top> = tops.to_vec();
    if !failing(&kept) {
        return kept;
    }
    let mut size = kept.len() / 2;
    while size > 0 {
        let mut i = 0;
        while i < kept.len() {
            let end = (i + size).min(kept.len());
            let mut probe = Vec::with_capacity(kept.len() - (end - i));
            probe.extend_from_slice(&kept[..i]);
            probe.extend_from_slice(&kept[end..]);
            if failing(&probe) {
                kept = probe;
            } else {
                i += size;
            }
        }
        size /= 2;
    }
    kept
}
