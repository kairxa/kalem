use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionId(u64);

impl SessionId {
    pub(super) fn next() -> Self {
        Self(NEXT_SESSION.fetch_add(1, Ordering::Relaxed))
    }
}

impl SharedGovernor {
    pub fn session(&self) -> SessionId {
        self.session
    }

    pub fn lock_current(&self) -> Option<MutexGuard<'_, Governor>> {
        let gov = self.lock();
        (gov.session == self.session).then_some(gov)
    }

    pub fn report_for_session(
        &self,
        now: Millis,
        lane: Option<Lane>,
        report: impl FnOnce(&mut Governor),
    ) {
        let mut gov = self.lock();
        if gov.session == self.session {
            report(&mut gov);
        } else if gov.policy == Policy::Hosted {
            gov.spend(now.as_u64(), lane);
        }
    }

    pub fn retire(&self) {
        if let Some(mut gov) = self.lock_current() {
            gov.session = SessionId::next();
        }
    }

    pub fn authenticate(
        &self,
        lobby: &Self,
        now: Millis,
        receipt: &AccountReceipt,
        view: &AccountView,
        server_now: Option<WallMillis>,
    ) -> Self {
        let admissions = (!self.ptr_eq(lobby)).then(|| lobby.lock().admissions_at(now));
        let mut gov = self.lock();
        if let Some(admissions) = admissions {
            gov.merge_admissions(now, admissions);
        }
        gov.note_account_grant(receipt, view, server_now);
        gov.clear_stop(StopKind::Unauthorized);
        gov.session = SessionId::next();
        Self {
            session: gov.session,
            ..self.clone()
        }
    }
}

struct Admissions {
    day: u64,
    today: u64,
    pace: [u64; 2],
}

impl Governor {
    fn admissions_at(&self, now: Millis) -> Admissions {
        Admissions {
            day: self.request_day(now),
            today: self.day_count(now.as_u64()).0,
            pace: self.pace_refilled(now.as_u64()),
        }
    }

    fn merge_admissions(&mut self, now: Millis, lobby: Admissions) {
        self.roll_request_day(now);
        if self.day == Some(lobby.day) {
            self.day_used = self.day_used.saturating_add(lobby.today);
        }
        self.pace_milli = self.pace_refilled(now.as_u64());
        self.pace_at = Some(self.pace_at.map_or(now.as_u64(), |at| at.max(now.as_u64())));
        for (available, lobby) in self.pace_milli.iter_mut().zip(lobby.pace) {
            *available = available.saturating_sub((PACE_BURST * 1_000).saturating_sub(lobby));
        }
    }
}
