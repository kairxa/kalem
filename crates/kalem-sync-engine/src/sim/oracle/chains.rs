use super::*;

pub(super) fn check_chains(summary: &Summary) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut by_key: BTreeMap<&str, Vec<&LogVersion>> = BTreeMap::new();
    for version in &summary.log {
        by_key
            .entry(version.key.as_str())
            .or_default()
            .push(version);
    }
    let mut bad = 0;
    for chain in by_key.values() {
        for pair in chain.windows(2) {
            let (prev, next) = (pair[0], pair[1]);
            if !prev.tomb && !next.tomb && next.base.is_none() {
                bad += 1;
            }
        }
    }
    if bad > 0 {
        findings.push(Finding {
            check: "I3-chain",
            detail: format!("{bad} null-base overwrites skip the tomb"),
        });
    }
    findings
}
