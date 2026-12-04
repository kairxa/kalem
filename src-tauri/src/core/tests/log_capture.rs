use crate::core::{captured_log, log};

#[test]
fn the_log_capture_keeps_lines_from_every_thread() {
    let here = "log-capture-here-6f1c";
    let there = "log-capture-there-6f1c";
    log(here);
    std::thread::spawn(move || log(there)).join().unwrap();
    let lines = captured_log();
    assert!(lines.iter().any(|l| l == here), "{lines:?}");
    assert!(lines.iter().any(|l| l == there), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("log-capture-never-6f1c")));
}
