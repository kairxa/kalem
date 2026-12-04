use super::*;

pub(in crate::sim) fn excused_history_hold(summary: &Summary, dev: usize) -> bool {
    summary.injected_head_fault
        && summary.history_held.get(dev).copied().unwrap_or(false)
        && matches!(
            summary.history_wait.get(dev).copied().flatten(),
            Some(crate::engine::HistoryWait::Damaged | crate::engine::HistoryWait::NeedsUpdate)
        )
}

pub(super) fn check_history(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    if summary.quiesce_at.is_some() {
        for (dev, &held) in summary.history_held.iter().enumerate() {
            if !summary.joined.get(dev).copied().unwrap_or(true) {
                continue;
            }
            if held && !excused_history_hold(summary, dev) {
                findings.push(Finding {
                    check: "H-hold",
                    detail: format!("d{dev} still withholds History authority after quiescence"),
                });
            }
        }
    }
    if !summary.history_witnesses.is_empty() {
        for (dev, floors) in summary.history_floors.iter().enumerate() {
            if !summary.joined.get(dev).copied().unwrap_or(true)
                || summary.history_held.get(dev).copied().unwrap_or(false)
            {
                continue;
            }
            let mut missing_or_low = 0usize;
            for (key, witness) in &summary.history_witnesses {
                let ok = floors.get(key).is_some_and(|floor| {
                    floor.0 > witness.0 || (floor.0 == witness.0 && floor.1 >= witness.1)
                });
                if !ok {
                    missing_or_low += 1;
                }
            }
            if missing_or_low > 0 {
                findings.push(Finding {
                    check: "H-floor",
                    detail: format!("d{dev} has {missing_or_low} witnessed keys below floor"),
                });
            }
        }
    }
    for put in &summary.puts {
        if put.key.starts_with("f/")
            && !put.unopenable
            && let Some((counter, device)) = &put.history_witness
            && (put.stamp_c, put.stamp_d.as_str()) <= (*counter, device.as_str())
        {
            findings.push(Finding {
                check: "H-stamp",
                detail: format!(
                    "d{} op {} wrote {} at or below a covered witness",
                    put.dev, put.op, put.key
                ),
            });
        }
    }
    if !summary.held_f_puts.is_empty() {
        findings.push(Finding {
            check: "H-quiet",
            detail: format!(
                "{} f/ writes while History authority held",
                summary.held_f_puts.len()
            ),
        });
    }
    findings
}
