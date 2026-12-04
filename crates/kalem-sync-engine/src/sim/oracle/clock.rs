use super::*;
use crate::gov::LARGE_UPLOAD_BYTES;
use crate::hosted::BudgetScope;
use crate::model::Lane;
use crate::sim::world::{ClockEvidence, PauseServed, SendSeen};

pub const STORM_MAX: usize = 3;

fn covers(pause: &PauseServed, send: &SendSeen) -> bool {
    match pause.scope {
        BudgetScope::Reads | BudgetScope::Download => send.lane == Lane::Reads,
        BudgetScope::Writes => send.lane == Lane::Writes,
        BudgetScope::Large => send.lane == Lane::Writes && send.declared > LARGE_UPLOAD_BYTES,
        BudgetScope::File => send.key.is_some() && send.key == pause.key,
    }
}

pub(super) fn check_clock(summary: &Summary) -> Vec<Finding> {
    let Some(evidence) = &summary.clock else {
        return Vec::new();
    };
    let mut findings = pauses(evidence);
    findings.extend(quiet(summary));
    findings.extend(storms(evidence));
    for wrong in &evidence.dates {
        findings.push(Finding {
            check: "HC-date",
            detail: format!(
                "d{} op {}: a saved {} of {} where the wall says {}",
                wrong.dev, wrong.op, wrong.what, wrong.saved, wrong.wall
            ),
        });
    }
    findings
}

fn pauses(evidence: &ClockEvidence) -> Vec<Finding> {
    let mut findings = Vec::new();
    for pause in &evidence.pauses {
        let early = evidence.sends.iter().find(|send| {
            send.dev == pause.dev
                && send.life == pause.life
                && send.at > pause.at
                && send.at < pause.end()
                && covers(pause, send)
        });
        if let Some(send) = early {
            findings.push(Finding {
                check: "HC-pause",
                detail: format!(
                    "d{} op {}: a covered request {} ms before its {:?} pause's end",
                    pause.dev,
                    send.op,
                    pause.end() - send.at,
                    pause.scope
                ),
            });
        }
    }
    for over in &evidence.overheld {
        let pause = &evidence.pauses[over.pause];
        findings.push(Finding {
            check: "HC-pause",
            detail: format!(
                "d{} op {}: its {:?} pause ended {} ms before a turn that still held for {} ms",
                pause.dev,
                pause.op,
                pause.scope,
                over.at - pause.end(),
                over.until - over.at
            ),
        });
    }
    findings
}

fn quiet(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    if !summary.converged {
        findings.push(Finding {
            check: "HC-quiet",
            detail: "no convergence after the clock faults".to_owned(),
        });
    }
    for (dev, pending) in summary.pending.iter().enumerate() {
        if !summary.joined.get(dev).copied().unwrap_or(true) || pending.is_empty() {
            continue;
        }
        if excused_history_hold(summary, dev) {
            continue;
        }
        findings.push(Finding {
            check: "HC-quiet",
            detail: format!("d{dev} keeps {} pending past quiescence", pending.len()),
        });
    }
    findings
}

fn storms(evidence: &ClockEvidence) -> Vec<Finding> {
    let mut findings = Vec::new();
    for pause in &evidence.pauses {
        let refused = evidence
            .sends
            .iter()
            .filter(|send| {
                send.dev == pause.dev
                    && send.life == pause.life
                    && send.refused
                    && send.at > pause.at
                    && send.at < pause.end()
                    && covers(pause, send)
            })
            .count();
        if refused > STORM_MAX {
            findings.push(Finding {
                check: "HC-storm",
                detail: format!(
                    "d{} op {}: {refused} requests refused inside its {:?} pause",
                    pause.dev, pause.op, pause.scope
                ),
            });
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Key;
    use crate::remote::RemoteOp;
    use crate::sim::world::{DateWrong, Overheld};

    fn key() -> Key {
        Key::parse_remote("f/aaaaaaaaaaaaaaaaaaaaaaaaaa").expect("a key")
    }

    fn pause() -> PauseServed {
        PauseServed {
            dev: 0,
            op: 4,
            scope: BudgetScope::Writes,
            lane: Lane::Writes,
            key: Some(key()),
            at: 1_000,
            wait: 30_000,
            life: 0,
        }
    }

    fn send(at: u64, lane: Lane, refused: bool) -> SendSeen {
        SendSeen {
            dev: 0,
            op: 5,
            life: 0,
            at,
            lane,
            request: RemoteOp::Get { key: key() },
            key: Some(key()),
            declared: 0,
            refused,
        }
    }

    fn findings(evidence: ClockEvidence) -> Vec<&'static str> {
        let summary = Summary {
            clock: Some(evidence),
            converged: true,
            ..Default::default()
        };
        check_clock(&summary).iter().map(|f| f.check).collect()
    }

    #[test]
    fn hc_pause_catches_a_covered_send_inside_the_pause_and_nothing_else() {
        let quiet = ClockEvidence {
            pauses: vec![pause()],
            sends: vec![
                send(31_000, Lane::Writes, false),
                send(5_000, Lane::Reads, false),
            ],
            ..Default::default()
        };
        assert!(findings(quiet).is_empty(), "at its end, or another lane");
        let early = ClockEvidence {
            pauses: vec![pause()],
            sends: vec![send(30_999, Lane::Writes, false)],
            ..Default::default()
        };
        assert_eq!(findings(early), ["HC-pause"]);
        let other_life = ClockEvidence {
            pauses: vec![pause()],
            sends: vec![SendSeen {
                life: 1,
                ..send(2_000, Lane::Writes, false)
            }],
            ..Default::default()
        };
        assert!(findings(other_life).is_empty(), "a restart forgets it");
    }

    #[test]
    fn hc_pause_catches_a_hold_past_the_stated_end() {
        let over = ClockEvidence {
            pauses: vec![pause()],
            overheld: vec![Overheld {
                pause: 0,
                at: 31_000,
                until: 61_000,
            }],
            ..Default::default()
        };
        assert_eq!(findings(over), ["HC-pause"]);
    }

    #[test]
    fn hc_storm_counts_refused_sends_into_the_pause() {
        let sends = |n: usize| ClockEvidence {
            pauses: vec![pause()],
            sends: (0..n).map(|_| send(2_000, Lane::Writes, true)).collect(),
            ..Default::default()
        };
        assert_eq!(findings(sends(STORM_MAX)), ["HC-pause"]);
        assert_eq!(findings(sends(STORM_MAX + 1)), ["HC-pause", "HC-storm"]);
    }

    #[test]
    fn hc_date_and_hc_quiet_report_their_evidence() {
        let dated = ClockEvidence {
            dates: vec![DateWrong {
                dev: 1,
                op: 9,
                what: "copy",
                saved: 7,
                wall: 8,
            }],
            ..Default::default()
        };
        assert_eq!(findings(dated), ["HC-date"]);
        let summary = Summary {
            clock: Some(ClockEvidence::default()),
            converged: false,
            pending: vec![BTreeMap::from([("f/x".to_owned(), None)])],
            joined: vec![true],
            ..Default::default()
        };
        let checks: Vec<_> = check_clock(&summary).iter().map(|f| f.check).collect();
        assert_eq!(checks, ["HC-quiet", "HC-quiet"]);
    }
}
