use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub enum Op {
    ToMidnight {
        before_ms: u64,
    },
    Skew {
        dev: u8,
        ms: i64,
    },
    BurnDay {
        dev: u8,
        used: u64,
    },
    BurnDownload(DownloadBurn),
    Account {
        dev: u8,
        ws: bool,
    },
    PlantHistory {
        dev: u8,
        size_class: u8,
    },
    PlantWitnessedHistory {
        dev: u8,
        size_class: u8,
    },
    DamageHead {
        dev: u8,
    },
    NewerHead {
        dev: u8,
    },
    DeleteHead {
        dev: u8,
    },
    RepairHead {
        dev: u8,
    },
    JoinGuarded,
    Checkpoint {
        dev: u8,
        gap: bool,
    },
    TickDays {
        n: u8,
    },
    MisstateHash {
        file: u8,
    },
    FeedReplay {
        file: u8,
    },
    OmitDelete {
        file: u8,
        replay: bool,
    },
    SwapBytes {
        file: u8,
    },
    FeedTwice {
        file: u8,
        wrong_first: bool,
    },
    LyingReceipt {
        kind: u8,
    },
    Contradict412 {
        kind: u8,
    },
    LongVersions,
    DropWithReceipt,
    SnapshotRemote,
    RestoreRemote,
    ClockSkew {
        dev: u8,
        ms: i64,
    },
    DelayReply {
        ms: u64,
    },
    DelayHistoryAppend {
        lag: u8,
    },
    WallStep {
        dev: u8,
        ms: i64,
    },
    Sleep {
        dev: u8,
        ms: u64,
    },
    ServerPause {
        scope: u8,
        secs: u32,
    },
    RevertTuple {
        file: u8,
        reject: bool,
    },
    WrongVersionGet {
        file: u8,
    },
    AgeTo {
        dev: u8,
        offset: i8,
    },
    PageFault {
        list: bool,
        page: u8,
        kind: PageFaultKind,
        n: u8,
    },
    GetFault {
        file: u8,
        kind: GetFaultKind,
    },
    EpochBump,
    CrashInFetch {
        dev: u8,
        after_pages: u8,
    },
    Edit {
        dev: u8,
        file: u8,
    },
    Create {
        dev: u8,
        file: u8,
    },
    Rename {
        dev: u8,
        file: u8,
        to: u8,
    },
    CaseRename {
        dev: u8,
        file: u8,
    },
    FolderRename {
        dev: u8,
        folder: u8,
    },
    FolderMove {
        dev: u8,
        file: u8,
        folder: u8,
    },
    Swap {
        dev: u8,
        a: u8,
        b: u8,
    },
    Trash {
        dev: u8,
        file: u8,
    },
    Restore {
        dev: u8,
        file: u8,
    },
    DeleteForGood {
        dev: u8,
        file: u8,
    },
    EditId {
        dev: u8,
        file: u8,
    },
    ExtEdit {
        dev: u8,
        file: u8,
    },
    ExtStripId {
        dev: u8,
        file: u8,
    },
    ExtBreak {
        dev: u8,
        file: u8,
        variant: u8,
    },
    ExtNew {
        dev: u8,
        file: u8,
        kind: u8,
    },
    ExtLock {
        dev: u8,
        file: u8,
    },
    ExtUnlock {
        dev: u8,
        file: u8,
    },
    ExtNewLocked {
        dev: u8,
        file: u8,
        kind: u8,
    },
    ExtUnlockNew {
        dev: u8,
        file: u8,
        kind: u8,
        n: u8,
    },
    ExtDelete {
        dev: u8,
        file: u8,
    },
    ExtRename {
        dev: u8,
        file: u8,
        to: u8,
    },
    ExtCopy {
        dev: u8,
        file: u8,
        to: u8,
    },
    Normalize {
        dev: u8,
        file: u8,
    },
    ExtLoop {
        dev: u8,
        file: u8,
    },
    BigFile {
        dev: u8,
        file: u8,
    },
    ConcurrentEdit {
        file: u8,
        spare: u8,
    },
    Tick {
        ms: u8,
    },
    Hint {
        dev: u8,
        kind: u8,
    },
    LoseReply {
        n: u8,
    },
    DropRequest {
        n: u8,
    },
    DelayWrite {
        k: u8,
    },
    ListLag {
        on: bool,
    },
    Hide {
        file: u8,
    },
    Show {
        file: u8,
    },
    Gone {
        file: u8,
    },
    Ungone {
        file: u8,
    },
    ServeOld {
        file: u8,
        on: bool,
    },
    Corrupt {
        file: u8,
    },
    CorruptRest {
        file: u8,
    },
    Newer {
        file: u8,
    },
    ShortPages {
        len: u8,
    },
    Busy {
        n: u8,
    },
    Refused {
        code: u8,
    },
    ExpireCursors,
    Partition {
        on: bool,
    },
    ObjectMax {
        on: bool,
    },
    RefuseKey {
        file: u8,
    },
    ClearKey {
        file: u8,
    },
    RefuseFeed {
        list: bool,
    },
    ClearFeed,
    DropPing {
        on: bool,
    },
    TornScan {
        dev: u8,
    },
    HookDead {
        dev: u8,
    },
    Crash {
        dev: u8,
    },
    CrashMid {
        dev: u8,
        n: u8,
    },
    MidRound {
        dev: u8,
        n: u8,
        feed: u8,
    },
    FloorMidRound {
        file: u8,
        gate: FloorGate,
    },
    FloorHide(u8),
    FloorRestore(u8),
    FloorJump(u8),
    LoseState {
        dev: u8,
    },
    Join,
    Answer {
        kind: u8,
        choice: u8,
    },
    Retry {
        dev: u8,
    },
    Update {
        dev: u8,
    },
    Resolve {
        dev: u8,
        file: u8,
    },
}
