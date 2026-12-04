use super::*;
use crate::gov::{LARGE_UPLOAD_BYTES, Policy};
use crate::hosted::BudgetScope;
use crate::remote::{BudgetWait, RemoteResult};

pub const CLOCK_EPOCH_MS: u64 = 1_767_225_600_000;

const PAUSE_SCOPES: [BudgetScope; 4] = [
    BudgetScope::Reads,
    BudgetScope::Writes,
    BudgetScope::File,
    BudgetScope::Large,
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ClockCounts {
    pub back: u64,
    pub forward: u64,
    pub sleeps: u64,
    pub armed: u64,
    pub served: u64,
    pub reanchored: u64,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct PauseServed {
    pub dev: usize,
    pub op: usize,
    pub scope: BudgetScope,
    pub lane: Lane,
    pub key: Option<Key>,
    pub at: u64,
    pub wait: u64,
    pub life: u64,
}

impl PauseServed {
    #[must_use]
    pub fn end(&self) -> u64 {
        self.at.saturating_add(self.wait)
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct ClockEvidence {
    pub pauses: Vec<PauseServed>,
    pub counts: ClockCounts,
    pub sends: Vec<SendSeen>,
    pub overheld: Vec<Overheld>,
    pub dates: Vec<DateWrong>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct SendSeen {
    pub dev: usize,
    pub op: usize,
    pub life: u64,
    pub at: u64,
    pub lane: Lane,
    pub request: RemoteOp,
    pub key: Option<Key>,
    pub declared: u64,
    pub refused: bool,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct Overheld {
    pub pause: usize,
    pub at: u64,
    pub until: u64,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub struct DateWrong {
    pub dev: usize,
    pub op: usize,
    pub what: &'static str,
    pub saved: u64,
    pub wall: u64,
}

#[derive(Clone)]
struct Standing {
    scope: BudgetScope,
    key: Option<Key>,
    until: u64,
}

pub(super) struct ClockFaults {
    pub(super) governors: [Governor; DEVICE_COUNT],
    elapsed_off: [i64; DEVICE_COUNT],
    wall_off: [i64; DEVICE_COUNT],
    asleep: [bool; DEVICE_COUNT],
    lives: [u64; DEVICE_COUNT],
    armed: Option<(BudgetScope, u64)>,
    standing: Option<Standing>,
    days: [BTreeSet<u64>; DEVICE_COUNT],
    last_day: [Option<u64>; DEVICE_COUNT],
    walls: [BTreeSet<u64>; DEVICE_COUNT],
    evidence: ClockEvidence,
}

fn request_key(op: &RemoteOp) -> Option<Key> {
    Key::parse_remote(&op.sim_request_key()?)
}

fn declared(op: &RemoteOp) -> Option<u64> {
    match op {
        RemoteOp::Put { body, .. }
        | RemoteOp::HistoryBlobCreate { body, .. }
        | RemoteOp::HistoryAppend { body, .. } => Some(body.bytes().len() as u64),
        RemoteOp::UploadCreate { size, .. } => Some(*size),
        _ => None,
    }
}

pub(in crate::sim) fn scope_covers(scope: BudgetScope, op: &RemoteOp) -> bool {
    match scope {
        BudgetScope::Reads | BudgetScope::Download => op.lane() == Lane::Reads,
        BudgetScope::Writes => op.lane() == Lane::Writes,
        BudgetScope::Large => {
            op.lane() == Lane::Writes && declared(op).is_some_and(|n| n > LARGE_UPLOAD_BYTES)
        }
        BudgetScope::File => request_key(op).is_some(),
    }
}

impl World {
    pub fn enable_clock_faults(&mut self) {
        assert!(
            self.hosted && self.op == 0 && self.requests.is_empty(),
            "the clock faults start with a fresh hosted world"
        );
        let start = i64::try_from(CLOCK_EPOCH_MS).expect("the epoch fits");
        self.clock = Some(ClockFaults {
            governors: std::array::from_fn(|_| Governor::with_policy(Policy::Hosted)),
            elapsed_off: [start; DEVICE_COUNT],
            wall_off: [start; DEVICE_COUNT],
            asleep: [false; DEVICE_COUNT],
            lives: [0; DEVICE_COUNT],
            armed: None,
            standing: None,
            days: std::array::from_fn(|_| BTreeSet::new()),
            last_day: [None; DEVICE_COUNT],
            walls: std::array::from_fn(|_| BTreeSet::new()),
            evidence: ClockEvidence::default(),
        });
    }

    #[must_use]
    pub fn clock_evidence(&self) -> Option<&ClockEvidence> {
        self.clock.as_ref().map(|state| &state.evidence)
    }

    pub(super) fn clock_elapsed_offset(&self, dev: usize) -> i64 {
        self.clock
            .as_ref()
            .map_or(0, |state| state.elapsed_off[dev])
    }

    pub(super) fn clock_wall_skew(&self, dev: usize) -> i64 {
        self.clock.as_ref().map_or(0, |state| {
            state.wall_off[dev] - i64::try_from(CLOCK_EPOCH_MS).expect("the epoch fits")
        })
    }

    #[must_use]
    pub fn dev_wall(&self, dev: usize) -> WallMillis {
        match &self.clock {
            Some(state) => {
                WallMillis::from_unix_ms(self.now.saturating_add_signed(state.wall_off[dev]))
            }
            None => WallMillis::from_unix_ms(self.dev_at(dev).as_u64()),
        }
    }

    #[must_use]
    pub fn awake(&self, dev: usize) -> bool {
        self.clock.as_ref().is_none_or(|state| !state.asleep[dev])
    }

    pub(super) fn clock_turn(&mut self, dev: usize) {
        let (at, wall) = (self.dev_at(dev), self.dev_wall(dev));
        if self.clock.is_none() {
            return;
        }
        self.clock_days(dev, wall);
        self.clock_overheld(dev, at);
        if let Some(state) = self.clock.as_mut() {
            state.governors[dev].sync_wall(at, wall);
            state.walls[dev].insert(wall.unix_secs());
        }
    }

    fn clock_days(&mut self, dev: usize, wall: WallMillis) {
        let held: Vec<u64> = self.devices[dev]
            .engine
            .state()
            .activity
            .days()
            .map(|(day, _)| day)
            .collect();
        let op = self.op;
        let today = wall.utc_day();
        let Some(state) = self.clock.as_mut() else {
            return;
        };
        let allowed = [state.last_day[dev], Some(today)];
        for day in held {
            if state.days[dev].insert(day) && !allowed.contains(&Some(day)) {
                state.evidence.dates.push(DateWrong {
                    dev,
                    op,
                    what: "activity",
                    saved: day,
                    wall: today,
                });
            }
        }
        state.last_day[dev] = Some(today);
    }

    fn clock_overheld(&mut self, dev: usize, at: Millis) {
        let Some(state) = self.clock.as_ref() else {
            return;
        };
        let life = state.lives[dev];
        let judged: BTreeSet<usize> = state.evidence.overheld.iter().map(|o| o.pause).collect();
        let mut found = Vec::new();
        for (i, pause) in state.evidence.pauses.iter().enumerate() {
            if pause.dev != dev || pause.life != life || judged.contains(&i) {
                continue;
            }
            if at.as_u64() < pause.end() {
                continue;
            }
            let declared = if pause.scope == BudgetScope::Large {
                LARGE_UPLOAD_BYTES + 1
            } else {
                0
            };
            let gov = &state.governors[dev];
            let hold = match &pause.key {
                Some(key) => self.devices[dev]
                    .engine
                    .sim_budget_hold(at, gov, pause.lane, declared, key),
                None => gov.budget_hold(at, pause.lane, declared),
            };
            let Some(until) = hold.filter(|until| *until > at) else {
                continue;
            };
            let explained = state.evidence.pauses.iter().any(|other| {
                other.dev == dev && other.life == life && other.end() >= until.as_u64()
            });
            if !explained {
                found.push(Overheld {
                    pause: i,
                    at: at.as_u64(),
                    until: until.as_u64(),
                });
            }
        }
        if let Some(state) = self.clock.as_mut() {
            state.evidence.overheld.extend(found);
        }
    }

    pub(super) fn clock_copy(&mut self, dev: usize, secs: u64) {
        let wall = self.dev_wall(dev).unix_secs();
        let op = self.op;
        let Some(state) = self.clock.as_mut() else {
            return;
        };
        if !state.walls[dev].contains(&secs) {
            state.evidence.dates.push(DateWrong {
                dev,
                op,
                what: "copy",
                saved: secs,
                wall,
            });
        }
    }

    pub(super) fn clock_restart(&mut self, dev: usize) {
        let Some(state) = self.clock.as_mut() else {
            return;
        };
        if state.elapsed_off[dev] != state.wall_off[dev] {
            state.evidence.counts.reanchored += 1;
        }
        state.elapsed_off[dev] = state.wall_off[dev];
        state.governors[dev] = Governor::with_policy(Policy::Hosted);
        state.lives[dev] += 1;
    }

    pub(super) fn apply_clock_op(&mut self, op: Op) {
        if self.clock.is_none() {
            return;
        }
        match op {
            Op::WallStep { dev, ms } => {
                let dev = usize::from(dev) % DEVICE_COUNT;
                let state = self.clock.as_mut().expect("checked above");
                state.wall_off[dev] = state.wall_off[dev].saturating_add(ms);
                if ms < 0 {
                    state.evidence.counts.back += 1;
                } else {
                    state.evidence.counts.forward += 1;
                }
            }
            Op::Sleep { dev, ms } => {
                let dev = usize::from(dev) % DEVICE_COUNT;
                if !self.devices[dev].joined {
                    return;
                }
                let state = self.clock.as_mut().expect("checked above");
                state.asleep[dev] = true;
                state.evidence.counts.sleeps += 1;
                self.advance(ms);
                self.settle();
                self.clock.as_mut().expect("checked above").asleep[dev] = false;
            }
            Op::ServerPause { scope, secs } => {
                let scope = PAUSE_SCOPES[usize::from(scope) % PAUSE_SCOPES.len()];
                let state = self.clock.as_mut().expect("checked above");
                state.armed = Some((scope, u64::from(secs.max(1)) * 1_000));
                state.evidence.counts.armed += 1;
            }
            _ => unreachable!("only the clock ops reach this dispatcher"),
        }
    }

    pub(super) fn clock_pause_reply(&mut self, op: &RemoteOp) -> Option<RemoteResult> {
        let now = self.now;
        let state = self.clock.as_mut()?;
        if state
            .standing
            .as_ref()
            .is_some_and(|pause| now >= pause.until)
        {
            state.standing = None;
        }
        let key = request_key(op);
        let (scope, wait) = if let Some(pause) = state.standing.as_ref().filter(|pause| {
            scope_covers(pause.scope, op) && (pause.scope != BudgetScope::File || pause.key == key)
        }) {
            (pause.scope, pause.until - now)
        } else {
            let (scope, wait) = state.armed.filter(|(scope, _)| scope_covers(*scope, op))?;
            state.armed = None;
            state.standing = Some(Standing {
                scope,
                key,
                until: now + wait,
            });
            (scope, wait)
        };
        state.evidence.counts.served += 1;
        Some(self.remote.read_fault(Fault::Budget {
            scope,
            wait: BudgetWait::For(wait),
        }))
    }

    pub(super) fn clock_reply(
        &mut self,
        dev: usize,
        op: &RemoteOp,
        at: Millis,
        reply: &RemoteResult,
    ) {
        let Some(state) = self.clock.as_mut() else {
            return;
        };
        let refused = matches!(reply.result, Err(Fault::Budget { .. }));
        state.evidence.sends.push(SendSeen {
            dev,
            op: self.op,
            life: state.lives[dev],
            at: at.as_u64(),
            lane: op.lane(),
            request: op.clone(),
            key: request_key(op),
            declared: declared(op).unwrap_or(0),
            refused,
        });
        let Err(Fault::Budget {
            scope,
            wait: BudgetWait::For(wait),
        }) = &reply.result
        else {
            return;
        };
        state.evidence.pauses.push(PauseServed {
            dev,
            op: self.op,
            scope: *scope,
            lane: op.lane(),
            key: request_key(op),
            at: at.as_u64(),
            wait: *wait,
            life: state.lives[dev],
        });
    }

    pub(super) fn heal_clock(&mut self) {
        let ats: Vec<u64> = (0..DEVICE_COUNT)
            .map(|dev| self.dev_at(dev).as_u64())
            .collect();
        let Some(state) = self.clock.as_mut() else {
            return;
        };
        state.armed = None;
        state.standing = None;
        let lives = state.lives;
        let left = state
            .evidence
            .pauses
            .iter()
            .filter(|pause| pause.life == lives[pause.dev])
            .map(|pause| pause.end().saturating_sub(ats[pause.dev]))
            .max()
            .unwrap_or(0);
        if left > 0 {
            self.advance(left + 1_000);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut world = World::new_history_proof(3, true);
        world.enable_clock_faults();
        world.run(&crate::sim::gen_ops_mix(
            3,
            8,
            crate::sim::Mix::HistoryProof,
        ));
        world
    }

    #[test]
    fn s_c1_a_wall_step_moves_the_wall_alone() {
        let mut world = world();
        world.apply(Op::Tick { ms: 7 });
        let (at, from) = (world.dev_at(0).as_u64(), world.now);
        assert_eq!(
            at,
            world.dev_wall(0).unix_ms(),
            "both clocks start together"
        );
        for ms in [-3 * DAY_MS_I, 9 * HOUR_MS_I] {
            world.apply(Op::WallStep { dev: 0, ms });
            let now = world.dev_at(0);
            assert_eq!(
                now.as_u64() - at,
                world.now - from,
                "elapsed runs with the world"
            );
            assert_eq!(
                world.gov_for(0).wall_at(now),
                world.dev_wall(0),
                "the governor's sample is the wall"
            );
        }
        assert_eq!(
            i128::from(world.dev_wall(0).unix_ms()) - i128::from(world.dev_at(0).as_u64()),
            i128::from(-3 * DAY_MS_I + 9 * HOUR_MS_I),
            "the steps moved the wall from the elapsed clock"
        );
        assert_eq!(
            world.dev_at(1).as_u64(),
            world.dev_wall(1).unix_ms(),
            "only d0 stepped"
        );
    }

    #[test]
    fn s_c1_a_sleeping_device_sends_nothing_and_its_clocks_run_on() {
        let mut world = world();
        world.apply(Op::Tick { ms: 7 });
        let (at, wall) = (world.dev_at(1).as_u64(), world.dev_wall(1).unix_ms());
        world.clock.as_mut().unwrap().asleep[1] = true;
        let start = world.requests.len();
        world.apply(Op::Edit { dev: 1, file: 1 });
        world.advance(3_600_000);
        world.settle();
        assert!(
            world.requests[start..].iter().all(|seen| seen.dev != 1),
            "no request from the sleeping device"
        );
        world.clock.as_mut().unwrap().asleep[1] = false;
        let slept = world.dev_at(1).as_u64() - at;
        assert!(slept >= 3_600_000, "the elapsed clock counts the sleep");
        assert_eq!(
            world.dev_wall(1).unix_ms() - wall,
            slept,
            "and so does the wall"
        );
        world.settle();
        world.advance(15_000);
        world.settle();
        assert!(
            world.requests[start..].iter().any(|seen| seen.dev == 1),
            "awake, it sends again"
        );
    }

    #[test]
    fn s_c1_a_restart_anchors_the_elapsed_clock_at_the_wall() {
        let mut world = world();
        world.apply(Op::Tick { ms: 7 });
        world.apply(Op::WallStep {
            dev: 2,
            ms: -HOUR_MS_I,
        });
        world.apply(Op::WallStep {
            dev: 0,
            ms: -HOUR_MS_I,
        });
        assert_ne!(world.dev_at(0).as_u64(), world.dev_wall(0).unix_ms());
        world.apply(Op::Crash { dev: 0 });
        assert_eq!(world.dev_at(0).as_u64(), world.dev_wall(0).unix_ms());
        assert_eq!(world.clock_evidence().unwrap().counts.reanchored, 1);
    }

    #[test]
    fn s_c1_a_server_pause_is_served_once_and_held_for_its_wait() {
        let mut world = world();
        world.apply(Op::Tick { ms: 7 });
        world.apply(Op::ServerPause { scope: 1, secs: 30 });
        world.apply(Op::Edit { dev: 0, file: 0 });
        world.apply(Op::Tick { ms: 7 });
        let evidence = world.clock_evidence().unwrap();
        assert_eq!(evidence.counts.served, 1);
        let pause = evidence.pauses[0].clone();
        assert_eq!(
            (pause.scope, pause.lane, pause.wait),
            (BudgetScope::Writes, Lane::Writes, 30_000)
        );
        let gov = world.gov_for(pause.dev);
        assert_eq!(
            gov.budget_hold(Millis::from_u64(pause.at), Lane::Writes, 0),
            Some(Millis::from_u64(pause.end()))
        );
        world.advance(31_000);
        let start = world.requests.len();
        world.apply(Op::Edit { dev: 0, file: 0 });
        world.settle();
        assert!(
            world.requests[start..]
                .iter()
                .any(|seen| seen.dev == pause.dev && seen.lane == Lane::Writes),
            "the writes lane sends again after the wait"
        );
        assert_eq!(
            world.clock_evidence().unwrap().counts.served,
            1,
            "served once"
        );
    }

    #[test]
    fn s727_a_listing_a_budget_pause_refused_is_no_listing() {
        let ops = crate::sim::gen_ops_mix(20, 80, crate::sim::Mix::HistoryClock);
        let mut world = World::new_history_proof(20, true);
        world.enable_clock_faults();
        world.enable_read_path_checks();
        world.run(&ops);
        let converged = world.quiesce();
        assert!(
            world.clock_evidence().unwrap().pauses.iter().any(|pause| {
                (pause.dev, pause.op, pause.scope, pause.wait) == (0, 61, BudgetScope::Reads, 5_000)
            }),
            "the pause refused d0's listing"
        );
        let listings: Vec<usize> = world
            .history_proof_evidence()
            .unwrap()
            .listings
            .iter()
            .filter(|seen| (seen.dev, seen.session) == (0, 1))
            .map(|seen| seen.op)
            .collect();
        assert_eq!(listings, [69], "only the listing that ran");
        let summary = crate::sim::Summary::gather(&mut world, converged);
        let findings = crate::sim::check(&summary, &world.keys);
        assert!(findings.is_empty(), "{findings:?}");
    }

    const HOUR_MS_I: i64 = 3_600_000;
    const DAY_MS_I: i64 = 86_400_000;
}
