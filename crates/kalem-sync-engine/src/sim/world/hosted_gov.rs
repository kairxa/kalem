use super::{DEVICE_COUNT, Op, World};
use crate::crypto::envelope::{self, Context};
use crate::engine::Event;
use crate::gov::{AccountOutcome, LIVE_METADATA_MARGIN};
use crate::gov::{DAY_MS, Governor, Policy};
use crate::hist::{ArchiveRow, Coverage, HistoryKey, ManifestMeta, ManifestPayload};
use crate::hosted::BudgetScope;
use crate::model::Key;
use crate::model::Millis;
use crate::remote::Reply;
use crate::remote::{Fault, RemoteOp, RemoteResult};
use crate::sim::oracle::Finding;
use crate::sim::oracle::read_path::{Budget, BudgetEvent, Reserve};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DownloadBurn {
    NearMargin { slack: u64 },
    BelowMargin { deficit: u64 },
    NearExhaustion { left: u64 },
}

pub(super) struct HostedGov {
    governors: [Governor; DEVICE_COUNT],
    skew_ms: [i64; DEVICE_COUNT],
    first_sync_rows: [Option<u64>; DEVICE_COUNT],
    history_counter: [u64; DEVICE_COUNT],
    budget: [Budget; DEVICE_COUNT],
    reserve: [Reserve; DEVICE_COUNT],
    findings: Vec<Finding>,
    commit_times: Vec<(usize, u64)>,
}

impl World {
    pub fn enable_hosted_governor(&mut self) {
        assert!(self.hosted && self.now == 0 && self.op == 0 && self.requests.is_empty());
        self.now = 2 * DAY_MS;
        self.remote.enable_account_budget(self.now);
        self.hosted_gov = Some(HostedGov {
            governors: std::array::from_fn(|_| Governor::with_policy(Policy::Hosted)),
            skew_ms: [0; DEVICE_COUNT],
            first_sync_rows: [None; DEVICE_COUNT],
            history_counter: [0; DEVICE_COUNT],
            budget: std::array::from_fn(|_| Budget::default()),
            reserve: std::array::from_fn(|_| Reserve::new(self.now)),
            findings: Vec::new(),
            commit_times: Vec::new(),
        });
    }

    pub(super) fn hosted_gov_skew(&self, dev: usize) -> i64 {
        self.hosted_gov
            .as_ref()
            .map_or(0, |state| state.skew_ms[dev])
    }

    pub fn dev_at(&self, dev: usize) -> Millis {
        let skew = self.hosted_gov_skew(dev)
            + self.history_proof_skew(dev)
            + self.clock_elapsed_offset(dev);
        Millis::from_u64(self.now.saturating_add_signed(skew))
    }

    pub fn gov_for(&self, dev: usize) -> &Governor {
        Self::device_governor(&self.hosted_gov, &self.clock, &self.gov, dev)
    }

    pub(super) fn device_governor<'a>(
        hosted: &'a Option<HostedGov>,
        clock: &'a Option<super::clock::ClockFaults>,
        legacy: &'a Governor,
        dev: usize,
    ) -> &'a Governor {
        match (hosted, clock) {
            (Some(state), _) => &state.governors[dev],
            (None, Some(state)) => &state.governors[dev],
            (None, None) => legacy,
        }
    }

    pub fn gov_mut_for(&mut self, dev: usize) -> &mut Governor {
        match (&mut self.hosted_gov, &mut self.clock) {
            (Some(state), _) => &mut state.governors[dev],
            (None, Some(state)) => &mut state.governors[dev],
            (None, None) => &mut self.gov,
        }
    }

    pub(super) fn start_hosted_first_sync(&mut self, dev: usize) {
        if let Some(hosted) = &mut self.hosted_gov {
            hosted.first_sync_rows[dev] = Some(0);
        }
    }

    pub(super) fn observe_hosted_first_sync(&mut self, dev: usize, reply: &Reply) {
        let at = self.dev_at(dev);
        let Some(hosted) = &mut self.hosted_gov else {
            return;
        };
        let Some(rows) = &mut hosted.first_sync_rows[dev] else {
            return;
        };
        let (count, last) = match reply {
            Reply::Listed { items, next, .. } => (items.len(), next.is_none()),
            Reply::Changes { items, more, .. } => (items.len(), !more),
            _ => return,
        };
        *rows += count as u64;
        if last {
            let grant_rows = *rows;
            hosted.governors[dev].add_day_allowance(at, grant_rows);
            hosted.first_sync_rows[dev] = None;
            self.check_hosted_budget(dev, BudgetEvent::FirstSync(grant_rows));
        }
    }

    pub(super) fn roll_hosted_budget(&mut self, before: u64) {
        if self.remote.roll_account_budget(self.now) {
            for day in before / DAY_MS + 1..=self.now / DAY_MS {
                self.hosted_metric("midnight", format_args!("day={day}"));
            }
        }
    }

    pub(super) fn hosted_metric(&mut self, kind: &str, detail: std::fmt::Arguments<'_>) {
        self.trace
            .push(format!("{} hosted-gov {kind} {detail}", self.op));
    }

    pub(super) fn apply_hosted_gov_op(&mut self, op: Op) {
        if self.hosted_gov.is_none() {
            return;
        }
        let device = |dev| usize::from(dev) % DEVICE_COUNT;
        match op {
            Op::ToMidnight { before_ms } => {
                let midnight = (self.now / DAY_MS + 1) * DAY_MS;
                let target = midnight.saturating_sub(before_ms.min(120_000));
                self.advance(target.saturating_sub(self.now));
            }
            Op::Skew { dev, ms } => {
                let dev = device(dev);
                let before = self.dev_at(dev);
                let before_used = self.gov_for(dev).day_used(before);
                let ms = ms.clamp(-43_200_000, 43_200_000);
                self.hosted_gov.as_mut().unwrap().skew_ms[dev] = ms;
                let after = self.dev_at(dev).as_u64();
                let tag = match ms.cmp(&0) {
                    std::cmp::Ordering::Less => "negative-skew",
                    std::cmp::Ordering::Equal => "zero-skew",
                    std::cmp::Ordering::Greater => "positive-skew",
                };
                let before = before.as_u64();
                self.hosted_metric(
                    tag,
                    format_args!("d{dev} offset={ms} before={before} after={after}"),
                );
                self.check_hosted_budget(
                    dev,
                    BudgetEvent::ClockStep {
                        before_at: before,
                        before_used,
                        after_used: self.gov_for(dev).day_used(self.dev_at(dev)),
                    },
                );
                self.poll(dev);
            }
            Op::BurnDay { dev, used } => {
                let dev = device(dev);
                let at = self.dev_at(dev);
                let gov = self.gov_mut_for(dev);
                gov.set_day_used(at, used);
                let day = gov.request_day(at);
                self.hosted_gov.as_mut().unwrap().budget[dev].burn(at.as_u64(), day, used);
                if self.devices[dev].joined && self.gov_for(dev).day_paused(at) {
                    self.hosted_metric("burn-day-pause", format_args!("d{dev} used={used}"));
                }
            }
            Op::BurnDownload(burn) => {
                let view = self.hosted_account_view();
                let margin = view.limits.object_max + LIVE_METADATA_MARGIN;
                let remaining = match burn {
                    DownloadBurn::NearMargin { slack } => margin.saturating_add(slack),
                    DownloadBurn::BelowMargin { deficit } => margin.saturating_sub(deficit),
                    DownloadBurn::NearExhaustion { left } => left,
                };
                self.remote.burn_download(remaining);
                self.hosted_metric(
                    "burn-download",
                    format_args!("{burn:?} remaining={remaining}"),
                );
            }
            Op::Account { dev, ws } => self.deliver_hosted_account(device(dev), ws),
            Op::PlantHistory { dev, size_class } => {
                self.plant_hosted_history(device(dev), size_class)
            }
            _ => unreachable!("only hosted governor ops reach this dispatcher"),
        }
    }

    fn hosted_account_view(&self) -> crate::hosted::account::AccountView {
        self.remote
            .account_view(self.devices.iter().filter(|dev| dev.joined).count() as u64)
    }

    fn deliver_hosted_account(&mut self, dev: usize, ws: bool) {
        if !self.devices[dev].joined {
            return;
        }
        let view = self.hosted_account_view();
        let at = self.dev_at(dev);
        let server_now = self.at();
        if !ws {
            self.check_hosted_budget(dev, BudgetEvent::InjectedAccount);
            self.count_hosted_server_request(dev);
            self.gov_mut_for(dev)
                .report_account(at, AccountOutcome::Success, &mut || 0);
        }
        self.gov_mut_for(dev).note_account(
            at,
            &view,
            (!ws).then(|| crate::model::WallMillis::from_unix_ms(server_now.as_u64())),
        );
        self.hosted_gov.as_mut().unwrap().reserve[dev].account(self.now, &view);
        self.devices[dev].object_max = Some(view.limits.object_max);
        self.devices[dev].engine.event(at, Event::Account(view));
        let tag = if ws { "account-ws" } else { "account-http" };
        self.hosted_metric(
            tag,
            format_args!(
                "d{dev} server={} local={}",
                server_now.as_u64(),
                at.as_u64()
            ),
        );
    }

    fn plant_hosted_history(&mut self, dev: usize, size_class: u8) {
        if !self.devices[dev].joined {
            return;
        }
        let device = self.devices[dev].engine.state().device.clone();
        let class = size_class % 3;
        let mut parent = None;
        for _ in 0..if class == 2 { 2 } else { 1 } {
            let counter = &mut self.hosted_gov.as_mut().unwrap().history_counter[dev];
            *counter += 1;
            let counter = *counter;
            let key = crate::sim::fixture_history_key(&device, counter).expect("sim History key");
            let meta = ManifestMeta {
                key: key.clone(),
                time: self.now,
                reason: "snapshot".into(),
                title: None,
                full: parent.is_none(),
                parent,
                deflate: false,
                tx_id: u128::from(counter).to_le_bytes(),
                pub_id: None,
            };
            let mut files = std::collections::BTreeMap::new();
            if class == 1 {
                for i in 0..9 {
                    files.insert(
                        format!("notes/Reference {i}.md"),
                        ArchiveRow {
                            blob: Key::parse("b/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
                            size: 64,
                            live_key: None,
                            ident: None,
                        },
                    );
                }
            }
            let payload = ManifestPayload {
                files,
                removed: Default::default(),
                observations: Default::default(),
                coverage: Coverage {
                    file_max: 5_000_000,
                    omitted: Default::default(),
                    unknown: Default::default(),
                },
            };
            let wire = key.wire_key();
            let bytes = envelope::seal(
                self.keys.content.expose(),
                &Context::new("hist", &self.keys.rpid, &wire),
                &meta.canonical_json(),
                &payload.canonical_json(),
            )
            .expect("seal simulator History");
            self.hosted_metric(
                "history-plant",
                format_args!("d{dev} class={class} bytes={}", bytes.len()),
            );
            let key = Key::parse_remote(&wire).expect("canonical History key");
            self.remote.plant_history(&key, bytes);
            parent = Some(counter);
        }
        self.ping_pass();
    }

    pub(super) fn heal_hosted_gov(&mut self) {
        let Some(hosted) = &self.hosted_gov else {
            return;
        };
        let skew = hosted.skew_ms;
        let max_skew = skew
            .iter()
            .map(|offset| offset.unsigned_abs())
            .max()
            .unwrap_or(0);
        let mut until = (self.now / DAY_MS + 1) * DAY_MS;
        let mut paused = false;
        for (dev, device) in self
            .devices
            .iter()
            .enumerate()
            .filter(|(_, device)| device.joined)
        {
            let at = self.dev_at(dev);
            let gov = self.gov_for(dev);
            paused |= gov.day_paused(at);
            if let Some(deadline) = gov.sim_budget_until(at) {
                paused = true;
                until = until.max(deadline.as_u64().saturating_add_signed(-skew[dev]));
            }
            if device.engine.status(gov).relist_paused {
                paused = true;
                until = until.max(self.now + 3_600_000);
            }
        }
        if paused {
            self.advance(
                until
                    .saturating_add(max_skew + 1_000)
                    .saturating_sub(self.now),
            );
        }
        self.remote.clear_download_burn();
        for dev in 0..DEVICE_COUNT {
            let at = self.dev_at(dev);
            let actual = self.hosted_gov.as_mut().unwrap().budget[dev].clear_burn(at.as_u64());
            self.gov_mut_for(dev).set_day_used(at, actual);
            if self.devices[dev].joined {
                self.deliver_hosted_account(dev, true);
            }
        }
    }

    pub(super) fn check_hosted_reserve(&mut self, dev: usize, op: &RemoteOp) {
        let at = self.dev_at(dev);
        let Some(hosted) = &mut self.hosted_gov else {
            return;
        };
        let (RemoteOp::Get { key } | RemoteOp::GetRange { key, .. }) = op else {
            return;
        };
        let Some(key) = HistoryKey::parse(key.as_str()) else {
            return;
        };
        let row = &self.devices[dev].engine.state().history.rows[&key];
        let used = hosted.budget[dev].monotonic_used(at.as_u64());
        let details = hosted.reserve[dev].reserve(self.now, row.size, used);
        self.hosted_findings("F5", dev, details);
    }

    pub(super) fn observe_hosted_response(
        &mut self,
        dev: usize,
        op: &RemoteOp,
        reply: &RemoteResult,
    ) {
        if self.hosted_gov.is_none() {
            return;
        }
        self.record_hosted_commits();
        self.remote.end_budget_request();
        if !matches!(reply.result, Err(Fault::MissingWriteEpoch)) {
            let retry_credit = self.gov_for(dev).sim_retry_credit(op.lane());
            self.check_hosted_budget(dev, BudgetEvent::Request { retry_credit });
            self.count_hosted_server_request(dev);
        }
        let refused = matches!(
            reply.result,
            Err(Fault::Budget {
                scope: BudgetScope::Download,
                ..
            })
        );
        self.hosted_gov.as_mut().unwrap().reserve[dev].report(self.now, reply.charged, refused);
        if refused {
            let server = self.now;
            self.hosted_metric("download-429", format_args!("d{dev} server={server}"));
        }
        if reply.charged != 0 && matches!(reply.result, Err(Fault::UnusableResponse | Fault::Lost))
        {
            let tag = if matches!(reply.result, Err(Fault::Lost)) {
                "lost-debit"
            } else {
                "cutoff-debit"
            };
            self.hosted_metric(tag, format_args!("d{dev} charge={}", reply.charged));
        }
        if let RemoteOp::Get { key } = op
            && key.as_str().starts_with("h/")
        {
            self.hosted_metric(
                "history-get",
                format_args!("d{dev} charged={}", reply.charged),
            );
        }
    }

    fn count_hosted_server_request(&mut self, dev: usize) {
        let count = self.remote.count_budget_request(dev, self.now);
        let at = self.dev_at(dev);
        let allowance = self.gov_for(dev).day_allowance(at);
        if at > self.at() && count > allowance {
            self.hosted_metric(
                "server-day-overage",
                format_args!("d{dev} requests={count} allowance={allowance}"),
            );
        }
    }

    pub(super) fn reset_hosted_relist(&mut self, dev: usize) {
        if let Some(hosted) = &mut self.hosted_gov {
            hosted.budget[dev].crash();
        }
    }

    pub(super) fn check_hosted_budget(&mut self, dev: usize, event: BudgetEvent) {
        let at = self.dev_at(dev);
        let gov = self.gov_for(dev);
        let (day, allowance) = (gov.request_day(at), gov.day_allowance(at));
        if let Some(hosted) = &mut self.hosted_gov {
            let details = hosted.budget[dev].budget(at.as_u64(), day, allowance, event);
            self.hosted_findings("F3", dev, details);
        }
    }

    pub(super) fn observe_hosted_relist(
        &mut self,
        dev: usize,
        expired: bool,
        granted: bool,
        before: u64,
    ) {
        if self.hosted_gov.is_none() {
            return;
        }
        if granted {
            self.check_hosted_budget(dev, BudgetEvent::Relist);
            self.hosted_metric(
                "relist-start",
                format_args!("d{dev} clock={}", self.dev_at(dev).as_u64()),
            );
        } else {
            let at = self.dev_at(dev);
            let gov = self.gov_for(dev);
            let (day, current) = (gov.request_day(at), gov.day_allowance(at));
            let hosted = self.hosted_gov.as_mut().unwrap();
            let detail = hosted.budget[dev].observe_allowance(day, before, current);
            self.hosted_findings("F3", dev, detail);
            if expired
                && self.devices[dev]
                    .engine
                    .status(self.gov_for(dev))
                    .relist_paused
            {
                self.hosted_metric(
                    "relist-pacing-hold",
                    format_args!("d{dev} clock={}", at.as_u64()),
                );
            }
        }
    }

    fn hosted_findings(
        &mut self,
        check: &'static str,
        dev: usize,
        details: impl IntoIterator<Item = String>,
    ) {
        let findings = &mut self
            .hosted_gov
            .as_mut()
            .expect("hosted governor enabled")
            .findings;
        findings.extend(details.into_iter().map(|detail| Finding {
            check,
            detail: format!("op {} d{dev} {detail}", self.op),
        }));
    }

    pub(super) fn record_hosted_commits(&mut self) {
        if let Some(hosted) = &mut self.hosted_gov {
            hosted
                .commit_times
                .resize(self.remote.write_log().len(), (self.op, self.now));
        }
    }

    pub(in crate::sim) fn hosted_commit_time(&self, seq: usize) -> Option<(usize, u64)> {
        self.hosted_gov.as_ref()?.commit_times.get(seq).copied()
    }

    pub(in crate::sim) fn hosted_gov_findings(&self) -> &[Finding] {
        self.hosted_gov
            .as_ref()
            .map_or(&[], |hosted| &hosted.findings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut world = World::new(0, true);
        world.enable_hosted_governor();
        world
    }

    #[test]
    fn hosted_f3_keeps_allowance_on_the_request_day_after_backward_skew() {
        let mut world = world();
        let at = world.dev_at(0);
        world.gov_mut_for(0).add_day_allowance(at, 0);
        world.check_hosted_budget(0, BudgetEvent::Relist);
        world.apply_hosted_gov_op(Op::Skew { dev: 0, ms: -1 });
        assert!(
            world.hosted_gov_findings().is_empty(),
            "{:?}",
            world.hosted_gov_findings()
        );
    }

    #[test]
    fn hosted_f3_excludes_injected_account_calls() {
        let mut world = world();
        world.apply_hosted_gov_op(Op::BurnDay {
            dev: 0,
            used: crate::gov::DAY_BUDGET,
        });
        world.apply_hosted_gov_op(Op::Account { dev: 0, ws: false });
        assert!(
            world.hosted_gov_findings().is_empty(),
            "{:?}",
            world.hosted_gov_findings()
        );
    }

    #[test]
    fn hosted_f3_allows_one_retry_request_per_class_and_catches_the_next() {
        let mut world = world();
        let at = world.dev_at(0);
        assert!(world.gov_mut_for(0).retry(at));
        world.check_hosted_budget(
            0,
            BudgetEvent::Retry {
                paused: false,
                before: crate::gov::DAY_BUDGET,
            },
        );
        world.apply_hosted_gov_op(Op::BurnDay {
            dev: 0,
            used: crate::gov::DAY_BUDGET,
        });

        let op = RemoteOp::Get {
            key: Key::parse("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").unwrap(),
        };
        let result = Err(Fault::NotFound).into();
        world.observe_hosted_response(0, &op, &result);
        world
            .gov_mut_for(0)
            .report_remote_charged(at, &op, &result.result, 0, &mut || 0);
        assert!(
            world.hosted_gov_findings().is_empty(),
            "{:?}",
            world.hosted_gov_findings()
        );

        world.observe_hosted_response(0, &op, &result);
        let findings = world.hosted_gov_findings();
        assert_eq!(findings.len(), 1);
        assert!(findings[0].detail.contains(" day-cap "));
    }
}
