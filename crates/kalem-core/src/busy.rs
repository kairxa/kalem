use std::sync::atomic::{AtomicUsize, Ordering};

static RUNNING: AtomicUsize = AtomicUsize::new(0);

#[must_use = "the job counts as running only while this is held"]
pub struct Hold(());

pub fn hold() -> Hold {
    RUNNING.fetch_add(1, Ordering::SeqCst);
    Hold(())
}

impl Drop for Hold {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn any() -> bool {
    RUNNING.load(Ordering::SeqCst) > 0
}

#[cfg(test)]
mod tests {
    #[test]
    fn holds_count_until_dropped() {
        let _a = super::hold();
        let b = super::hold();
        assert!(super::any());
        drop(b);
        assert!(super::any(), "one is still held");
    }
}
