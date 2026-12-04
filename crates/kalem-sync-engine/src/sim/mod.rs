pub mod contract;
pub mod local;
pub mod oracle;
pub mod projection;
pub mod scenarios;
pub mod shrink;
#[cfg(test)]
mod tests;
pub mod world;

pub use contract::{
    ContractControl, remote_contract, remote_contract_faults, remote_contract_uploads,
};
pub use local::{MemLocal, MemLocalConfig, sim_id_line, sim_scope};
pub use oracle::{Finding, LiveOutcome, Summary, check, hp_live_twins, hp_live_twins_with, redact};
pub use projection::{BatchView, view_batch};
pub use scenarios::{
    Mix, OPS_PER_SEED, churn_minutes, gen_ops, gen_ops_mix, hostile_round, hostile_setup,
    idle_deferred_setup, idle_hour, idle_setup, loop_hours, loop_setup, puts_touching, run_seed,
    strip_checkpoints, strip_clock_faults, strip_lies, strip_proof_faults,
};
pub use shrink::{format_ops, shrink};
pub use world::{
    AnswerSeen, AskKind, BatchSeen, CrashSeen, DEVICE_COUNT, DeferralSeen, DropCause, ExemptDrop,
    FILE_POOL, GetFaultKind, Marker, Op, OpCounts, PageFaultKind, PutOpened, PutSeen, RefusalSeen,
    RequestSeen, ScanSeen, World, WriterAct, markers_of,
};

use crate::model::Millis;
pub use crate::shared::SplitMix64;

pub struct PingGate {
    last: Option<Millis>,
}

impl PingGate {
    #[must_use]
    pub fn new() -> Self {
        Self { last: None }
    }

    pub fn on_commit(&mut self, now: Millis) -> bool {
        let send = self
            .last
            .is_none_or(|last| now.as_u64().saturating_sub(last.as_u64()) >= 1000);
        if send {
            self.last = Some(now);
        }
        send
    }
}

impl Default for PingGate {
    fn default() -> Self {
        Self::new()
    }
}

fn fixture_history_key(
    device: &crate::model::DeviceId,
    counter: u64,
) -> Option<crate::hist::HistoryKey> {
    crate::hist::HistoryKey::parse(&format!("h/{}/{counter:013}", device.as_str()))
}

#[cfg(test)]
mod ping_tests {
    use super::*;

    #[test]
    fn pings_go_out_at_most_once_a_second() {
        let mut gate = PingGate::new();
        assert!(gate.on_commit(Millis::from_u64(0)));
        assert!(!gate.on_commit(Millis::from_u64(999)));
        assert!(gate.on_commit(Millis::from_u64(1000)));
        assert!(gate.on_commit(Millis::from_u64(2050)));
        assert!(!gate.on_commit(Millis::from_u64(2500)));
        assert!(gate.on_commit(Millis::from_u64(3050)));
        assert!(!gate.on_commit(Millis::from_u64(100)));
    }
}
