use crate::sim::world::Op;

#[must_use]
pub fn shrink(ops: &[Op], mut failing: impl FnMut(&[Op]) -> bool) -> Vec<Op> {
    let mut kept: Vec<Op> = ops.to_vec();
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

fn format_history_proof_op(op: Op) -> String {
    match op {
        Op::Checkpoint { dev, gap } => format!("Checkpoint {{ dev: {dev}, gap: {gap} }}"),
        Op::TickDays { n } => format!("TickDays {{ n: {n} }}"),
        Op::MisstateHash { file } => format!("MisstateHash {{ file: {file} }}"),
        Op::FeedReplay { file } => format!("FeedReplay {{ file: {file} }}"),
        Op::OmitDelete { file, replay } => {
            format!("OmitDelete {{ file: {file}, replay: {replay} }}")
        }
        Op::SwapBytes { file } => format!("SwapBytes {{ file: {file} }}"),
        Op::FeedTwice { file, wrong_first } => {
            format!("FeedTwice {{ file: {file}, wrong_first: {wrong_first} }}")
        }
        Op::LyingReceipt { kind } => format!("LyingReceipt {{ kind: {kind} }}"),
        Op::Contradict412 { kind } => format!("Contradict412 {{ kind: {kind} }}"),
        Op::LongVersions => "LongVersions".to_owned(),
        Op::DropWithReceipt => "DropWithReceipt".to_owned(),
        Op::SnapshotRemote => "SnapshotRemote".to_owned(),
        Op::RestoreRemote => "RestoreRemote".to_owned(),
        Op::ClockSkew { dev, ms } => format!("ClockSkew {{ dev: {dev}, ms: {ms} }}"),
        Op::DelayReply { ms } => format!("DelayReply {{ ms: {ms} }}"),
        Op::DelayHistoryAppend { lag } => format!("DelayHistoryAppend {{ lag: {lag} }}"),
        Op::AgeTo { dev, offset } => format!("AgeTo {{ dev: {dev}, offset: {offset} }}"),
        Op::WallStep { dev, ms } => format!("WallStep {{ dev: {dev}, ms: {ms} }}"),
        Op::Sleep { dev, ms } => format!("Sleep {{ dev: {dev}, ms: {ms} }}"),
        Op::ServerPause { scope, secs } => {
            format!("ServerPause {{ scope: {scope}, secs: {secs} }}")
        }
        Op::RevertTuple { file, reject } => {
            format!("RevertTuple {{ file: {file}, reject: {reject} }}")
        }
        Op::WrongVersionGet { file } => format!("WrongVersionGet {{ file: {file} }}"),
        _ => unreachable!("only the HistoryProof mix's ops are formatted here"),
    }
}

#[must_use]
pub fn format_ops(ops: &[Op]) -> String {
    let mut out = String::from("vec![\n");
    for op in ops {
        out.push_str("    Op::");
        out.push_str(&format_op(*op));
        out.push_str(",\n");
    }
    out.push(']');
    out
}

fn format_op(op: Op) -> String {
    match op {
        Op::ToMidnight { before_ms } => format!("ToMidnight {{ before_ms: {before_ms} }}"),
        Op::Skew { dev, ms } => format!("Skew {{ dev: {dev}, ms: {ms} }}"),
        Op::BurnDay { dev, used } => format!("BurnDay {{ dev: {dev}, used: {used} }}"),
        Op::BurnDownload(kind) => format!("BurnDownload(DownloadBurn::{kind:?})"),
        Op::Account { dev, ws } => format!("Account {{ dev: {dev}, ws: {ws} }}"),
        Op::PlantHistory { dev, size_class } => {
            format!("PlantHistory {{ dev: {dev}, size_class: {size_class} }}")
        }
        Op::PlantWitnessedHistory { dev, size_class } => {
            format!("PlantWitnessedHistory {{ dev: {dev}, size_class: {size_class} }}")
        }
        Op::DamageHead { dev } => format!("DamageHead {{ dev: {dev} }}"),
        Op::NewerHead { dev } => format!("NewerHead {{ dev: {dev} }}"),
        Op::DeleteHead { dev } => format!("DeleteHead {{ dev: {dev} }}"),
        Op::RepairHead { dev } => format!("RepairHead {{ dev: {dev} }}"),
        Op::JoinGuarded => "JoinGuarded".to_owned(),
        op @ (Op::Checkpoint { .. }
        | Op::TickDays { .. }
        | Op::MisstateHash { .. }
        | Op::FeedReplay { .. }
        | Op::OmitDelete { .. }
        | Op::SwapBytes { .. }
        | Op::FeedTwice { .. }
        | Op::LyingReceipt { .. }
        | Op::Contradict412 { .. }
        | Op::LongVersions
        | Op::DropWithReceipt
        | Op::SnapshotRemote
        | Op::RestoreRemote
        | Op::ClockSkew { .. }
        | Op::DelayReply { .. }
        | Op::DelayHistoryAppend { .. }
        | Op::AgeTo { .. }
        | Op::WallStep { .. }
        | Op::Sleep { .. }
        | Op::ServerPause { .. }
        | Op::RevertTuple { .. }
        | Op::WrongVersionGet { .. }) => format_history_proof_op(op),
        Op::PageFault {
            list,
            page,
            kind,
            n,
        } => format!(
            "PageFault {{ list: {list}, page: {page}, kind: PageFaultKind::{kind:?}, n: {n} }}"
        ),
        Op::GetFault { file, kind } => {
            format!("GetFault {{ file: {file}, kind: GetFaultKind::{kind:?} }}")
        }
        Op::EpochBump => "EpochBump".to_owned(),
        Op::CrashInFetch { dev, after_pages } => {
            format!("CrashInFetch {{ dev: {dev}, after_pages: {after_pages} }}")
        }
        Op::Edit { dev, file } => format!("Edit {{ dev: {dev}, file: {file} }}"),
        Op::Create { dev, file } => format!("Create {{ dev: {dev}, file: {file} }}"),
        Op::Rename { dev, file, to } => {
            format!("Rename {{ dev: {dev}, file: {file}, to: {to} }}")
        }
        Op::CaseRename { dev, file } => format!("CaseRename {{ dev: {dev}, file: {file} }}"),
        Op::FolderRename { dev, folder } => {
            format!("FolderRename {{ dev: {dev}, folder: {folder} }}")
        }
        Op::FolderMove { dev, file, folder } => {
            format!("FolderMove {{ dev: {dev}, file: {file}, folder: {folder} }}")
        }
        Op::Swap { dev, a, b } => format!("Swap {{ dev: {dev}, a: {a}, b: {b} }}"),
        Op::Trash { dev, file } => format!("Trash {{ dev: {dev}, file: {file} }}"),
        Op::Restore { dev, file } => format!("Restore {{ dev: {dev}, file: {file} }}"),
        Op::DeleteForGood { dev, file } => {
            format!("DeleteForGood {{ dev: {dev}, file: {file} }}")
        }
        Op::EditId { dev, file } => format!("EditId {{ dev: {dev}, file: {file} }}"),
        Op::ExtEdit { dev, file } => format!("ExtEdit {{ dev: {dev}, file: {file} }}"),
        Op::ExtStripId { dev, file } => format!("ExtStripId {{ dev: {dev}, file: {file} }}"),
        Op::ExtBreak { dev, file, variant } => {
            format!("ExtBreak {{ dev: {dev}, file: {file}, variant: {variant} }}")
        }
        Op::ExtNew { dev, file, kind } => {
            format!("ExtNew {{ dev: {dev}, file: {file}, kind: {kind} }}")
        }
        Op::ExtLock { dev, file } => format!("ExtLock {{ dev: {dev}, file: {file} }}"),
        Op::ExtUnlock { dev, file } => format!("ExtUnlock {{ dev: {dev}, file: {file} }}"),
        Op::ExtNewLocked { dev, file, kind } => {
            format!("ExtNewLocked {{ dev: {dev}, file: {file}, kind: {kind} }}")
        }
        Op::ExtUnlockNew { dev, file, kind, n } => {
            format!("ExtUnlockNew {{ dev: {dev}, file: {file}, kind: {kind}, n: {n} }}")
        }
        Op::ExtDelete { dev, file } => format!("ExtDelete {{ dev: {dev}, file: {file} }}"),
        Op::ExtRename { dev, file, to } => {
            format!("ExtRename {{ dev: {dev}, file: {file}, to: {to} }}")
        }
        Op::ExtCopy { dev, file, to } => {
            format!("ExtCopy {{ dev: {dev}, file: {file}, to: {to} }}")
        }
        Op::Normalize { dev, file } => format!("Normalize {{ dev: {dev}, file: {file} }}"),
        Op::ExtLoop { dev, file } => format!("ExtLoop {{ dev: {dev}, file: {file} }}"),
        Op::BigFile { dev, file } => format!("BigFile {{ dev: {dev}, file: {file} }}"),
        Op::ConcurrentEdit { file, spare } => {
            format!("ConcurrentEdit {{ file: {file}, spare: {spare} }}")
        }
        Op::Tick { ms } => format!("Tick {{ ms: {ms} }}"),
        Op::Hint { dev, kind } => format!("Hint {{ dev: {dev}, kind: {kind} }}"),
        Op::LoseReply { n } => format!("LoseReply {{ n: {n} }}"),
        Op::DropRequest { n } => format!("DropRequest {{ n: {n} }}"),
        Op::DelayWrite { k } => format!("DelayWrite {{ k: {k} }}"),
        Op::ListLag { on } => format!("ListLag {{ on: {on} }}"),
        Op::Hide { file } => format!("Hide {{ file: {file} }}"),
        Op::Show { file } => format!("Show {{ file: {file} }}"),
        Op::Gone { file } => format!("Gone {{ file: {file} }}"),
        Op::Ungone { file } => format!("Ungone {{ file: {file} }}"),
        Op::ServeOld { file, on } => format!("ServeOld {{ file: {file}, on: {on} }}"),
        Op::Corrupt { file } => format!("Corrupt {{ file: {file} }}"),
        Op::CorruptRest { file } => format!("CorruptRest {{ file: {file} }}"),
        Op::Newer { file } => format!("Newer {{ file: {file} }}"),
        Op::ShortPages { len } => format!("ShortPages {{ len: {len} }}"),
        Op::Busy { n } => format!("Busy {{ n: {n} }}"),
        Op::Refused { code } => format!("Refused {{ code: {code} }}"),
        Op::ExpireCursors => "ExpireCursors".to_owned(),
        Op::Partition { on } => format!("Partition {{ on: {on} }}"),
        Op::ObjectMax { on } => format!("ObjectMax {{ on: {on} }}"),
        Op::RefuseKey { file } => format!("RefuseKey {{ file: {file} }}"),
        Op::ClearKey { file } => format!("ClearKey {{ file: {file} }}"),
        Op::RefuseFeed { list } => format!("RefuseFeed {{ list: {list} }}"),
        Op::ClearFeed => "ClearFeed".to_owned(),
        Op::DropPing { on } => format!("DropPing {{ on: {on} }}"),
        Op::TornScan { dev } => format!("TornScan {{ dev: {dev} }}"),
        Op::HookDead { dev } => format!("HookDead {{ dev: {dev} }}"),
        Op::Crash { dev } => format!("Crash {{ dev: {dev} }}"),
        Op::CrashMid { dev, n } => format!("CrashMid {{ dev: {dev}, n: {n} }}"),
        Op::MidRound { dev, n, feed } => {
            format!("MidRound {{ dev: {dev}, n: {n}, feed: {feed} }}")
        }
        Op::FloorMidRound { file, gate } => {
            format!("FloorMidRound {{ file: {file}, gate: FloorGate::{gate:?} }}")
        }
        Op::FloorHide(file) => format!("FloorHide({file})"),
        Op::FloorRestore(file) => format!("FloorRestore({file})"),
        Op::FloorJump(file) => format!("FloorJump({file})"),
        Op::LoseState { dev } => format!("LoseState {{ dev: {dev} }}"),
        Op::Join => "Join".to_owned(),
        Op::Answer { kind, choice } => format!("Answer {{ kind: {kind}, choice: {choice} }}"),
        Op::Retry { dev } => format!("Retry {{ dev: {dev} }}"),
        Op::Update { dev } => format!("Update {{ dev: {dev} }}"),
        Op::Resolve { dev, file } => format!("Resolve {{ dev: {dev}, file: {file} }}"),
    }
}
