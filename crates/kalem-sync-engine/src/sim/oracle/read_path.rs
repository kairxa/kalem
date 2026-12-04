use std::collections::BTreeMap;

use crate::gov::{BULK_BASE, BULK_PER_OBJECT, DAY_BUDGET, DAY_MS, LIVE_METADATA_MARGIN};
use crate::hosted::account::AccountView;
use crate::model::Stamp;
use crate::state::HistoryState;

pub(in crate::sim) fn cut(
    saved: &HistoryState,
    faulted_page: bool,
    required_floors: impl IntoIterator<Item = ([u8; 16], Stamp)>,
) -> Vec<String> {
    let mut details = Vec::new();
    if faulted_page {
        details.push("cursor came from a fetch with a faulted page".into());
    }
    if !saved.exact_gaps.is_empty() {
        details.push(format!(
            "accepted cursor with {} exact gaps",
            saved.exact_gaps.len()
        ));
    }
    let below = required_floors
        .into_iter()
        .filter(|(id, stamp)| saved.floors.get(id).is_none_or(|floor| floor < stamp))
        .count();
    if below > 0 {
        details.push(format!(
            "accepted cursor with {below} live floors below the cut"
        ));
    }
    details
}

pub(in crate::sim) fn durable(
    current: &HistoryState,
    saved: &HistoryState,
    own_acked: &BTreeMap<[u8; 16], Stamp>,
) -> Option<String> {
    if current == saved {
        return None;
    }
    let mismatched_floors = current
        .floors
        .iter()
        .filter(|(id, stamp)| {
            saved.floors.get(*id) != Some(*stamp)
                && !(own_acked.get(*id) == Some(*stamp)
                    && saved.floors.get(*id).is_none_or(|old| old < *stamp))
        })
        .count()
        + saved
            .floors
            .keys()
            .filter(|id| !current.floors.contains_key(*id))
            .count();
    let mut progress = current.clone();
    progress.floors.clone_from(&saved.floors);
    let progress_changed = progress != *saved;
    (mismatched_floors > 0 || progress_changed).then(|| {
        format!(
            "PUT with {mismatched_floors} unsaved floors, other history changed={progress_changed}"
        )
    })
}

pub(in crate::sim) fn stall(converged: bool, held: bool, wake: bool) -> bool {
    !converged && !held && !wake
}

pub(in crate::sim) fn stale_condition(condition: Option<u64>, pending: Option<u64>) -> bool {
    matches!(condition.zip(pending), Some((sent, seen)) if sent < seen)
}

#[derive(Default)]
pub(in crate::sim) struct Budget {
    days: BTreeMap<u64, RequestDay>,
    monotonic_day: u64,
    monotonic_sent: u64,
    monotonic_burn: u64,
    relist_at: Option<u64>,
}

#[derive(Default)]
struct RequestDay {
    sent: u64,
    checked_sent: u64,
    checked_burn: u64,
    extra: u64,
}

pub(in crate::sim) enum BudgetEvent {
    Request {
        retry_credit: bool,
    },
    InjectedAccount,
    FirstSync(u64),
    Relist,
    Retry {
        paused: bool,
        before: u64,
    },
    ClockStep {
        before_at: u64,
        before_used: u64,
        after_used: u64,
    },
}

impl Budget {
    pub(in crate::sim) fn burn(&mut self, at: u64, request_day: u64, used: u64) {
        self.day(at);
        let checked = self.days.entry(request_day).or_default();
        checked.checked_burn = used.saturating_sub(checked.checked_sent);
        if at / DAY_MS == self.monotonic_day {
            self.monotonic_burn = used.saturating_sub(self.monotonic_sent);
        }
    }

    pub(in crate::sim) fn clear_burn(&mut self, at: u64) -> u64 {
        for day in self.days.values_mut() {
            day.checked_burn = 0;
        }
        self.monotonic_burn = 0;
        self.day(at).sent
    }

    fn day(&mut self, at: u64) -> &mut RequestDay {
        let day = at / DAY_MS;
        if day > self.monotonic_day {
            self.monotonic_day = day;
            self.monotonic_sent = 0;
            self.monotonic_burn = 0;
        }
        self.days.entry(day).or_default()
    }

    pub(in crate::sim) fn monotonic_used(&mut self, at: u64) -> u64 {
        self.day(at);
        self.monotonic_sent + self.monotonic_burn
    }

    pub(in crate::sim) fn crash(&mut self) {
        self.relist_at = None;
    }

    pub(in crate::sim) fn budget(
        &mut self,
        at: u64,
        request_day: u64,
        allowance: u64,
        event: BudgetEvent,
    ) -> Vec<String> {
        let mut findings = Vec::new();
        let mut grant = 0;
        match event {
            BudgetEvent::Request { retry_credit } => {
                self.day(at).sent += 1;
                self.monotonic_sent += 1;
                let day = self.days.entry(request_day).or_default();
                day.checked_sent += 1;
                let used = day.checked_sent + day.checked_burn;
                if used > allowance && !retry_credit {
                    findings.push(format!(
                        "day-cap day={request_day} requests={used} allowance={allowance}"
                    ));
                }
            }
            BudgetEvent::InjectedAccount => {
                self.day(at).sent += 1;
                self.monotonic_sent += 1;
            }
            BudgetEvent::FirstSync(rows) => grant = BULK_BASE + BULK_PER_OBJECT * rows,
            BudgetEvent::Relist => {
                if let Some(last) = self.relist_at
                    && at.saturating_sub(last) < 3_600_000
                {
                    findings.push(format!("relist-rate previous={last} now={at}"));
                } else {
                    grant = BULK_BASE;
                }
                self.relist_at = Some(at);
            }
            BudgetEvent::Retry { paused, before } => {
                if paused {
                    grant = DAY_BUDGET;
                } else if allowance > before {
                    findings.push(format!("retry-allowance before={before} after={allowance}"));
                }
            }
            BudgetEvent::ClockStep {
                before_at,
                before_used,
                after_used,
            } => {
                if at / DAY_MS < before_at / DAY_MS && before_used > 0 && after_used == 0 {
                    findings.push(format!(
                        "backward-day-reset previous={before_at} now={at} used={before_used}->{after_used}"
                    ));
                }
            }
        }
        self.day(at);
        let day = self.days.entry(request_day).or_default();
        day.extra += grant;
        let authorised = DAY_BUDGET + day.extra;
        if allowance > authorised
            && !matches!(
                event,
                BudgetEvent::Request { .. } | BudgetEvent::InjectedAccount
            )
        {
            findings.push(format!(
                "allowance actual={allowance} authorised={authorised}"
            ));
        }
        findings
    }

    pub(in crate::sim) fn observe_allowance(
        &mut self,
        request_day: u64,
        before: u64,
        actual: u64,
    ) -> Option<String> {
        let authorised = DAY_BUDGET + self.days.entry(request_day).or_default().extra;
        (actual > before && actual > authorised)
            .then(|| format!("allowance actual={actual} authorised={authorised}"))
    }
}

pub(in crate::sim) struct Reserve {
    day: u64,
    floor: u64,
    remaining: u64,
    margin: u64,
    refused: bool,
}

impl Reserve {
    pub(in crate::sim) fn new(server_now: u64) -> Self {
        Self {
            day: server_now / DAY_MS,
            floor: 300_000_000,
            remaining: 300_000_000,
            margin: 200_114_413 + LIVE_METADATA_MARGIN,
            refused: false,
        }
    }

    fn roll(&mut self, server_now: u64) {
        let day = server_now / DAY_MS;
        if day > self.day {
            self.day = day;
            self.remaining = self.floor;
            self.refused = false;
        }
    }

    pub(in crate::sim) fn account(&mut self, server_now: u64, view: &AccountView) {
        self.roll(server_now);
        self.floor = view.limits.download_floor;
        self.margin = view.limits.object_max + LIVE_METADATA_MARGIN;
        if !self.refused {
            self.remaining = view
                .usage
                .download_budget
                .saturating_sub(view.usage.downloaded_today);
        }
    }

    pub(in crate::sim) fn report(&mut self, server_now: u64, charged: u64, refused: bool) {
        self.roll(server_now);
        self.refused |= refused;
        self.remaining = if self.refused {
            0
        } else {
            self.remaining.saturating_sub(charged)
        };
    }

    pub(in crate::sim) fn reserve(
        &mut self,
        server_now: u64,
        bytes: u64,
        used: u64,
    ) -> Vec<String> {
        self.roll(server_now);
        let mut findings = Vec::new();
        if let Some(detail) = self.byte_reserve(bytes) {
            findings.push(detail);
        }
        if used >= DAY_BUDGET - BULK_BASE {
            findings.push(format!(
                "request-reserve used={used} limit={}",
                DAY_BUDGET - BULK_BASE
            ));
        }
        findings
    }

    fn byte_reserve(&self, bytes: u64) -> Option<String> {
        (bytes.saturating_add(self.margin) > self.remaining).then(|| {
            format!(
                "byte-reserve row={bytes} margin={} remaining={}",
                self.margin, self.remaining
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DeviceId, Key};

    fn observe(check: &mut Budget, at: u64, allowance: u64, event: BudgetEvent) -> Vec<String> {
        check.budget(at, at / DAY_MS, allowance, event)
    }

    #[test]
    fn budget_paces_relist_starts_until_the_hour_or_crash() {
        let mut check = Budget::default();
        let at = 2 * DAY_MS;
        assert!(observe(&mut check, at, DAY_BUDGET + BULK_BASE, BudgetEvent::Relist).is_empty());
        let caught = observe(
            &mut check,
            at + 1,
            DAY_BUDGET + BULK_BASE,
            BudgetEvent::Relist,
        );
        assert!(caught[0].starts_with("relist-rate"));
        assert!(
            observe(
                &mut check,
                at + 3_600_001,
                DAY_BUDGET + 2 * BULK_BASE,
                BudgetEvent::Relist
            )
            .is_empty()
        );
        check.crash();
        assert!(
            observe(
                &mut check,
                at + 3_600_002,
                DAY_BUDGET + 3 * BULK_BASE,
                BudgetEvent::Relist
            )
            .is_empty()
        );
    }

    #[test]
    fn budget_bounds_bulk_allowance_and_only_credits_paused_retry() {
        let mut check = Budget::default();
        let at = 2 * DAY_MS;
        let first_sync = DAY_BUDGET + BULK_BASE + 3 * BULK_PER_OBJECT;
        assert!(observe(&mut check, at, first_sync, BudgetEvent::FirstSync(3)).is_empty());
        assert!(
            check
                .observe_allowance(at / DAY_MS, first_sync, first_sync + 1)
                .unwrap()
                .starts_with("allowance")
        );
        let caught = observe(
            &mut check,
            at,
            first_sync + 1,
            BudgetEvent::Retry {
                paused: false,
                before: first_sync,
            },
        );
        assert!(
            caught
                .iter()
                .any(|detail| detail.starts_with("retry-allowance"))
        );
        assert!(
            observe(
                &mut check,
                at,
                first_sync + DAY_BUDGET,
                BudgetEvent::Retry {
                    paused: true,
                    before: first_sync
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn budget_counts_the_last_admitted_request_and_catches_the_next() {
        let mut check = Budget::default();
        let at = 2 * DAY_MS;
        check.burn(at, at / DAY_MS, DAY_BUDGET - 1);
        assert!(
            observe(
                &mut check,
                at,
                DAY_BUDGET,
                BudgetEvent::Request {
                    retry_credit: false
                }
            )
            .is_empty()
        );
        let caught = observe(
            &mut check,
            at,
            DAY_BUDGET,
            BudgetEvent::Request {
                retry_credit: false,
            },
        );
        assert!(caught[0].starts_with("day-cap"));
        assert!(
            observe(
                &mut check,
                at + DAY_MS,
                DAY_BUDGET,
                BudgetEvent::Request {
                    retry_credit: false
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn budget_detects_backward_day_reset_and_allows_forward_rollover() {
        let mut check = Budget::default();
        let step = |before_at, after_used| BudgetEvent::ClockStep {
            before_at,
            before_used: 1,
            after_used,
        };
        let at = 2 * DAY_MS;
        let caught = observe(&mut check, at - 1, DAY_BUDGET, step(at, 0));
        assert!(caught[0].starts_with("backward-day-reset"));
        assert!(observe(&mut check, at, DAY_BUDGET, step(at - 1, 0)).is_empty());
        assert!(observe(&mut check, at - 1, DAY_BUDGET, step(at, 1)).is_empty());
    }

    #[test]
    fn reserve_catches_cutoff_debit_with_an_exact_boundary_control() {
        let mut check = Reserve::new(0);
        let room = check.floor - check.margin;
        check.report(1, 123, false);
        assert!(check.reserve(1, room - 123, 0).is_empty());
        assert!(check.reserve(1, room - 122, 0)[0].starts_with("byte-reserve"));
    }

    #[test]
    fn reserve_catches_a_refusal_until_server_midnight() {
        let mut check = Reserve::new(0);
        assert!(check.reserve(0, 100, 0).is_empty());
        check.report(1, 0, true);
        assert!(check.reserve(DAY_MS - 1, 100, 0)[0].starts_with("byte-reserve"));
        assert!(check.reserve(DAY_MS, 100, 0).is_empty());
    }

    #[test]
    fn reserve_catches_the_request_limit_after_a_backward_clock_step() {
        let mut budget = Budget::default();
        let mut check = Reserve::new(DAY_MS);
        let limit = DAY_BUDGET - BULK_BASE;
        budget.burn(2 * DAY_MS, 2, limit - 1);
        assert!(
            check
                .reserve(DAY_MS, 100, budget.monotonic_used(2 * DAY_MS - 1))
                .is_empty()
        );
        budget.budget(
            2 * DAY_MS - 1,
            2,
            DAY_BUDGET,
            BudgetEvent::Request {
                retry_credit: false,
            },
        );
        assert!(
            check.reserve(DAY_MS, 100, budget.monotonic_used(2 * DAY_MS - 1))[0]
                .starts_with("request-reserve")
        );
        assert!(
            check
                .reserve(DAY_MS, 100, budget.monotonic_used(3 * DAY_MS))
                .is_empty()
        );
    }

    fn stamp(counter: u64) -> Stamp {
        Stamp {
            counter,
            device: DeviceId::parse("aaaaaaaa").expect("valid device id"),
        }
    }

    #[test]
    fn cut_requires_floors_no_gaps_and_a_clean_fetch() {
        let id = [0; 16];
        let mut saved = HistoryState::default();
        assert_eq!(cut(&saved, false, [(id, stamp(2))]).len(), 1);
        saved.floors.insert(id, stamp(2));
        assert!(cut(&saved, false, [(id, stamp(2))]).is_empty());
        assert_eq!(cut(&saved, true, [(id, stamp(2))]).len(), 1);
        saved.exact_gaps.insert(
            Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
            crate::state::GapReason::Mismatch,
        );
        assert_eq!(cut(&saved, false, [(id, stamp(2))]).len(), 1);
    }

    #[test]
    fn durable_exempts_only_exact_acknowledged_floor_advances() {
        let id = [0; 16];
        let mut saved = HistoryState::default();
        saved.floors.insert(id, stamp(1));
        let mut current = saved.clone();
        assert!(durable(&current, &saved, &BTreeMap::new()).is_none());
        current.floors.insert(id, stamp(2));
        assert!(durable(&current, &saved, &BTreeMap::new()).is_some());
        let ack = BTreeMap::from([(id, stamp(2))]);
        assert!(durable(&current, &saved, &ack).is_none());
        current.floors.insert(id, stamp(3));
        assert!(durable(&current, &saved, &ack).is_some());
        current.floors.insert(id, stamp(2));
        current.inventory_overflow = true;
        assert!(durable(&current, &saved, &ack).is_some());
        current = saved.clone();
        current.floors.clear();
        assert!(durable(&current, &saved, &ack).is_some());
    }

    #[test]
    fn stall_requires_all_three_recovery_signals_to_be_absent() {
        assert!(stall(false, false, false));
        assert!(!stall(true, false, false));
        assert!(!stall(false, true, false));
        assert!(!stall(false, false, true));
    }

    #[test]
    fn stale_condition_compares_commit_order() {
        assert!(stale_condition(Some(3), Some(7)));
        assert!(!stale_condition(Some(7), Some(7)));
        assert!(!stale_condition(Some(8), Some(7)));
        assert!(!stale_condition(None, Some(7)));
        assert!(!stale_condition(Some(3), None));
    }
}
