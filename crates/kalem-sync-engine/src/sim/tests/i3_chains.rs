use super::*;

#[test]
fn i3_chain_catches_a_null_base_overwrite() {
    let first = version(0, "f/k", "manuscript/ch1/a.md");
    let mut second = version(1, "f/k", "manuscript/ch1/a.md");
    second.base = None;
    let summary = Summary {
        converged: true,
        log: vec![first, second],
        ..Default::default()
    };
    assert!(names(&check(&summary, &test_keys()), "I3-chain"));
}
