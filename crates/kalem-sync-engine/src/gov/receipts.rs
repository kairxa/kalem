use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use super::{Millis, WallMillis, WallSample};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AccountStamp {
    pub at: Millis,
    seq: u64,
}

impl AccountStamp {
    pub fn sequence(self) -> u64 {
        self.seq
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct DayTotals([(u64, u64); 2]);

impl DayTotals {
    fn total(self, day: u64) -> u64 {
        self.0
            .iter()
            .find(|(held, _)| *held == day)
            .map_or(0, |(_, bytes)| *bytes)
    }

    fn charge(&mut self, day: u64, bytes: u64) {
        if day > self.0[0].0 {
            self.0 = [(day, bytes), self.0[0]];
        } else if let Some((_, total)) = self.0.iter_mut().find(|(held, _)| *held == day) {
            *total = total.saturating_add(bytes);
        } else if day > self.0[1].0 {
            self.0[1] = (day, bytes);
        }
    }
}

#[derive(Debug, Default)]
struct Meter {
    totals: DayTotals,
    wall: Option<WallSample>,
    server: Option<WallSample>,
}

#[derive(Default)]
struct ReceiptLedger {
    seq: u64,
    scopes: BTreeMap<u64, Meter>,
}

impl ReceiptLedger {
    fn next(&mut self) -> u64 {
        self.seq = self.seq.checked_add(1).expect("receipt serial exhausted");
        self.seq
    }

    fn stamp(&mut self, elapsed: impl FnOnce() -> Millis) -> AccountStamp {
        AccountStamp {
            seq: self.next(),
            at: elapsed(),
        }
    }
}

fn ledger() -> MutexGuard<'static, ReceiptLedger> {
    static LEDGER: OnceLock<Mutex<ReceiptLedger>> = OnceLock::new();
    LEDGER
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

#[derive(Debug)]
struct ScopeId(u64);

impl Drop for ScopeId {
    fn drop(&mut self) {
        ledger().scopes.remove(&self.0);
    }
}

#[derive(Clone, Debug)]
pub struct ReceiptScope(Arc<ScopeId>);

impl Default for ReceiptScope {
    fn default() -> Self {
        let mut ledger = ledger();
        let id = ledger.next();
        ledger.scopes.insert(id, Meter::default());
        Self(Arc::new(ScopeId(id)))
    }
}

impl ReceiptScope {
    pub fn stamp(&self, elapsed: impl FnOnce() -> Millis) -> AccountStamp {
        ledger().stamp(elapsed)
    }

    pub fn response(&self, elapsed: impl FnOnce() -> Millis) -> AccountReceipt {
        AccountReceipt {
            stamp: self.stamp(elapsed),
            baseline: Vec::new(),
        }
    }

    pub fn account(&self, elapsed: impl FnOnce() -> Millis, auth: bool) -> AccountReceipt {
        let mut ledger = ledger();
        let stamp = ledger.stamp(elapsed);
        let baseline = if auth {
            ledger
                .scopes
                .iter()
                .map(|(&id, meter)| (id, meter.totals))
                .collect()
        } else {
            vec![(self.0.0, ledger.scopes[&self.0.0].totals)]
        };
        AccountReceipt { stamp, baseline }
    }

    pub fn charge(&self, elapsed: impl FnOnce() -> Millis, date: Option<WallMillis>, bytes: u64) {
        let mut ledger = ledger();
        let at = elapsed();
        let meter = ledger
            .scopes
            .get_mut(&self.0.0)
            .expect("live receipt scope");
        let server = date.unwrap_or_else(|| WallSample::wall_at(meter.server.or(meter.wall), at));
        let day = super::calendar::download_day(server);
        meter.totals.charge(day, bytes);
    }

    pub(super) fn total(&self, day: u64) -> u64 {
        ledger().scopes[&self.0.0].totals.total(day)
    }

    pub(super) fn wall(&self, sample: WallSample) {
        ledger()
            .scopes
            .get_mut(&self.0.0)
            .expect("live receipt scope")
            .wall = Some(sample);
    }

    pub(super) fn server(&self, sample: WallSample) {
        ledger()
            .scopes
            .get_mut(&self.0.0)
            .expect("live receipt scope")
            .server = Some(sample);
    }
}

#[derive(Clone, Debug)]
pub struct AccountReceipt {
    pub stamp: AccountStamp,
    baseline: Vec<(u64, DayTotals)>,
}

impl AccountReceipt {
    pub(super) fn total(&self, scope: &ReceiptScope, day: u64) -> u64 {
        self.baseline
            .iter()
            .find(|(id, _)| *id == scope.0.0)
            .map_or(0, |(_, totals)| totals.total(day))
    }
}
