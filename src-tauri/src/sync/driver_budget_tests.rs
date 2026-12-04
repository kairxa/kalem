use super::*;
use crate::sync::hosted::HostedRemote;
use crate::sync::http::{Http, Timeouts};
use crate::sync::stub::{Answer, Stub};
use kalem_sync_engine::gov::LARGE_UPLOAD_BYTES;
use kalem_sync_engine::model::Lane;
use kalem_sync_engine::remote::BudgetWait;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const START: u64 = 1_799_146_800_000;
const DATE: &str = "Tue, 05 Jan 2027 11:00:00 GMT";
const WIRE_MS: u64 = 2_000;
const DONE: u64 = START + WIRE_MS;
const STEP_MS: u64 = 3 * 3_600_000;

#[derive(Clone)]
struct Clocks {
    wall: Arc<AtomicU64>,
    elapsed: Arc<AtomicU64>,
    step_on_wire: Arc<std::sync::atomic::AtomicI64>,
}

impl Clocks {
    fn at(ms: u64) -> Self {
        Self {
            wall: Arc::new(AtomicU64::new(ms)),
            elapsed: Arc::new(AtomicU64::new(ms)),
            step_on_wire: Arc::new(std::sync::atomic::AtomicI64::new(0)),
        }
    }

    fn elapsed(&self) -> u64 {
        self.elapsed.load(Ordering::SeqCst)
    }

    fn sample(&self, gov: &SharedGovernor) {
        gov.lock().sync_wall(
            Millis::from_u64(self.elapsed()),
            kalem_sync_engine::model::WallMillis::from_unix_ms(self.wall.load(Ordering::SeqCst)),
        );
    }

    fn pass(&self, ms: u64) {
        self.wall.fetch_add(ms, Ordering::SeqCst);
        self.elapsed.fetch_add(ms, Ordering::SeqCst);
    }

    fn step_back(&self, ms: u64) {
        self.wall.fetch_sub(ms, Ordering::SeqCst);
    }

    fn step_forward(&self, ms: u64) {
        self.wall.fetch_add(ms, Ordering::SeqCst);
    }

    fn step_wire(&self) {
        let step = self.step_on_wire.swap(0, Ordering::SeqCst);
        if step < 0 {
            self.step_back(step.unsigned_abs());
        } else if step > 0 {
            self.step_forward(step.unsigned_abs());
        }
    }
}

fn door(stub: &Stub) -> Http {
    Http::for_test(
        stub.base(),
        Timeouts {
            connect: Duration::from_secs(5),
            first_byte_base: Duration::from_secs(5),
            first_byte_per_mb: Duration::ZERO,
            stall: Duration::from_secs(5),
            poll: Duration::from_millis(5),
        },
    )
}

type Persist = Box<dyn FnMut(&[u8], u64) -> Result<(), PersistFailed>>;

struct Sends {
    inner: DirRemote,
    sent: Rc<RefCell<Vec<(&'static str, u64)>>>,
}

impl RemoteExec for Sends {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        let declared = match op {
            RemoteOp::Put { body, .. } => body.bytes().len() as u64,
            _ => 0,
        };
        self.sent.borrow_mut().push((op_name(op), declared));
        self.inner.exec(op)
    }
}

struct Book {
    _dir: tempfile::TempDir,
    _remote_dir: tempfile::TempDir,
    driver: Driver<Persist>,
    remote: Sends,
    sent: Rc<RefCell<Vec<(&'static str, u64)>>>,
}

fn incompressible(len: usize) -> String {
    let mut seed: u32 = 0x2545_f491;
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            char::from(b'!' + u8::try_from(seed % 94).unwrap())
        })
        .collect()
}

impl Book {
    fn open(gov: &SharedGovernor, device: &str) -> Self {
        Self::open_with(gov, device, None)
    }

    fn open_with(gov: &SharedGovernor, device: &str, big: Option<usize>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let remote_dir = tempfile::tempdir().unwrap();
        let mut project = Project::create(dir.path(), "Kitab").unwrap();
        if let Some(len) = big {
            let parent = project.binder_tree().unwrap().manuscript.id.clone();
            let scene = project
                .node_create(&parent, NodeKind::Doc, "Big", None, None)
                .unwrap();
            let read = project.doc_read(&scene.id).unwrap();
            project
                .doc_write(&scene.id, &incompressible(len), &read.hash)
                .unwrap();
        }
        project.close().unwrap();
        let sent = Rc::new(RefCell::new(Vec::new()));
        let remote = Sends {
            inner: DirRemote::open(remote_dir.path(), TEST_RPID, Dialect::Hosted),
            sent: Rc::clone(&sent),
        };
        let persist: Persist = Box::new(|_, _| Ok(()));
        let driver = Driver::open_split_at(
            dir.path(),
            fresh_state(device),
            0,
            test_keys(),
            Binding {
                remote_project_id: None,
                first_sync: true,
            },
            test_config(),
            remote.caps(),
            gov.clone(),
            persist,
            0x7b,
        )
        .expect("a synced book opens");
        Self {
            _dir: dir,
            _remote_dir: remote_dir,
            driver,
            remote,
            sent,
        }
    }

    fn puts(&self) -> usize {
        self.sent
            .borrow()
            .iter()
            .filter(|(name, _)| *name == "Put")
            .count()
    }

    fn large_puts(&self) -> usize {
        self.sent
            .borrow()
            .iter()
            .filter(|(name, declared)| *name == "Put" && *declared > LARGE_UPLOAD_BYTES)
            .count()
    }

    fn put_over(&mut self, now: u64, over: u64) -> RemoteOp {
        let now = Millis::from_u64(now);
        for _ in 0..1_000 {
            match self.driver.next(now) {
                Next::Remote(op @ RemoteOp::Put { .. }) if matches!(&op, RemoteOp::Put { body, .. } if body.bytes().len() as u64 > over) =>
                {
                    return op;
                }
                Next::Remote(op) => {
                    let result = self.remote.exec(&op);
                    self.driver.finish(now, result);
                }
                Next::Ask(Ask::FirstSync { .. }) => {
                    self.driver
                        .engine_mut()
                        .event(now, Event::Answer(AskId::FirstSync, Choice::KeepBoth));
                }
                Next::Ask(_) => panic!("the driver asks"),
                Next::Wait(until) => panic!("the book waits ({until:?}) before its PUT"),
            }
        }
        panic!("the book never sent the PUT");
    }

    fn first_put(&mut self, now: u64) -> RemoteOp {
        self.put_over(now, 0)
    }

    fn until_wait(&mut self, now: u64) -> Option<u64> {
        split_until_wait(&mut self.driver, &mut self.remote, now)
    }
}

fn translated(
    op: &RemoteOp,
    clocks: &Clocks,
    body: &str,
    retry_after: Option<&str>,
) -> RemoteResult {
    let on_wire = clocks.clone();
    let body = body.to_owned();
    let retry_after = retry_after.map(str::to_owned);
    let stub = Stub::start(move |_| {
        on_wire.pass(WIRE_MS);
        on_wire.step_wire();
        let answer = Answer::json(429, &body).header("Date", DATE);
        match &retry_after {
            Some(secs) => answer.header("Retry-After", secs),
            None => answer,
        }
    });
    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let mut remote = HostedRemote::bind(
        &door(&stub),
        &gov,
        TEST_RPID.to_owned(),
        "token",
        Millis::from_u64(clocks.elapsed()),
    );
    kalem_sync_engine::remote::RemoteExec::exec(&mut remote, op).into()
}

fn fault(reply: &RemoteResult) -> &Fault {
    match &reply.result {
        Err(fault) => fault,
        Ok(_) => panic!("the budget refuses"),
    }
}

fn budget(scope: &str, op: &RemoteOp, until: u64) -> String {
    let RemoteOp::Put { key, .. } = op else {
        unreachable!("a PUT")
    };
    format!(
        r#"{{"error":"budget","scope":"{scope}","until":{until},"key":"{}"}}"#,
        key.as_str()
    )
}

fn governor(_clocks: &Clocks) -> SharedGovernor {
    SharedGovernor::with_policy(Policy::Hosted)
}

#[test]
fn a8_fix2_a_usable_one_second_wait_on_a_slow_reply_holds_its_key_for_it() {
    let clocks = Clocks::at(START);
    let gov = governor(&clocks);
    let mut a = Book::open(&gov, "devaaaaa");
    let mut b = Book::open(&gov, "devbbbbb");
    let op = a.first_put(START);
    let reply = translated(&op, &clocks, &budget("file", &op, START + 1_000), None);
    assert_eq!(
        *fault(&reply),
        Fault::Budget {
            scope: BudgetScope::File,
            wait: BudgetWait::For(1_000),
        },
        "the second left at the server's answer"
    );
    a.driver.finish_proven(Millis::from_u64(DONE), reply);
    let done = Millis::from_u64(DONE);
    assert!(gov.lock().admits(done, Lane::Writes), "writes go on");
    assert_eq!(gov.lock().wait_until(done, Lane::Writes), None);
    assert_eq!(
        a.until_wait(DONE),
        Some(DONE + 1_000),
        "the book wakes when its key's second ends"
    );
    let puts = b.puts();
    b.until_wait(DONE);
    assert!(b.puts() > puts, "the other book's key goes at once");
    let puts = a.puts();
    a.until_wait(DONE + 999);
    assert_eq!(a.puts(), puts, "not before the second ends");
    a.until_wait(DONE + 1_000);
    assert!(a.puts() > puts, "the held key goes once its second ends");
}

#[test]
fn a8_fix2_a_large_budget_holds_a_3_mib_single_put_until_its_end() {
    let clocks = Clocks::at(START);
    let gov = governor(&clocks);
    let mut a = Book::open_with(&gov, "devaaaaa", Some(4 << 20));
    let mut b = Book::open(&gov, "devbbbbb");
    let op = a.put_over(START, LARGE_UPLOAD_BYTES);
    let RemoteOp::Put { body, .. } = &op else {
        unreachable!()
    };
    assert!(
        body.bytes().len() as u64 > 3 << 20,
        "an actual 3 MiB single PUT"
    );
    let reply = translated(&op, &clocks, &budget("large", &op, START + 60_000), None);
    assert_eq!(
        *fault(&reply),
        Fault::Budget {
            scope: BudgetScope::Large,
            wait: BudgetWait::For(60_000),
        }
    );
    a.remote
        .sent
        .borrow_mut()
        .push(("Put", body.bytes().len() as u64));
    a.driver.finish_proven(Millis::from_u64(DONE), reply);
    assert_eq!(a.large_puts(), 1, "the refused send");
    for at in (DONE..DONE + 60_000).step_by(5_000) {
        a.until_wait(at);
        assert_eq!(a.large_puts(), 1, "no big send during the hold, at {at}");
        assert!(
            gov.lock().admits(Millis::from_u64(at), Lane::Writes),
            "the writes lane is free"
        );
    }
    let puts = b.puts();
    b.until_wait(DONE + 5_000);
    assert!(
        b.puts() > puts,
        "the other book's small PUT goes during the hold"
    );
    a.until_wait(DONE + 60_000);
    assert_eq!(
        a.large_puts(),
        2,
        "the big PUT goes once the deadline passes"
    );
}

#[test]
fn a8_fix2_a_wall_step_neither_stretches_nor_shortens_a_short_hold() {
    for (step, what) in [(true, "back"), (false, "forward")] {
        for (scope, on_wire) in [
            ("file", false),
            ("writes", false),
            ("file", true),
            ("writes", true),
        ] {
            let clocks = Clocks::at(START);
            if on_wire {
                let by = i64::try_from(STEP_MS).unwrap();
                clocks
                    .step_on_wire
                    .store(if step { -by } else { by }, Ordering::SeqCst);
            }
            let gov = governor(&clocks);
            clocks.sample(&gov);
            let mut a = Book::open(&gov, "devaaaaa");
            let op = a.first_put(START);
            let reply = translated(&op, &clocks, &budget(scope, &op, START + 5_000), None);
            assert!(matches!(
                fault(&reply),
                Fault::Budget {
                    wait: BudgetWait::For(5_000),
                    ..
                }
            ));
            a.driver
                .finish_proven(Millis::from_u64(clocks.elapsed()), reply);
            if !on_wire {
                if step {
                    clocks.step_back(STEP_MS);
                } else {
                    clocks.step_forward(STEP_MS);
                }
            }
            let puts = a.puts();
            clocks.sample(&gov);
            a.until_wait(clocks.elapsed());
            clocks.pass(4_999);
            clocks.sample(&gov);
            a.until_wait(clocks.elapsed());
            assert_eq!(a.puts(), puts, "{scope} after a step {what}: not shortened");
            clocks.pass(1);
            clocks.sample(&gov);
            a.until_wait(clocks.elapsed());
            assert!(
                a.puts() > puts,
                "{scope} after a step {what}: not stretched"
            );
        }
    }
}

#[test]
fn a8_fix1_a_file_budget_with_no_usable_until_holds_its_key_alone() {
    let clocks = Clocks::at(START);
    let gov = governor(&clocks);
    let mut a = Book::open(&gov, "devaaaaa");
    let mut b = Book::open(&gov, "devbbbbb");
    let op = a.first_put(START);
    let reply = translated(&op, &clocks, &budget("file", &op, START), None);
    assert_eq!(
        *fault(&reply),
        Fault::Budget {
            scope: BudgetScope::File,
            wait: BudgetWait::Unusable,
        }
    );
    a.driver.finish_proven(Millis::from_u64(DONE), reply);
    let done = Millis::from_u64(DONE);
    assert!(gov.lock().admits(done, Lane::Writes), "writes go on");
    assert!(gov.lock().admits(done, Lane::Reads), "reads go on");
    assert_eq!(
        a.until_wait(DONE),
        Some(DONE + kalem_sync_engine::gov::BACKOFF_MIN_MS),
        "the book wakes when its key's fallback ends"
    );
    let puts = b.puts();
    b.until_wait(DONE);
    assert!(b.puts() > puts, "the other book's key goes at once");
}

#[test]
fn a8_fix1_a_retry_after_answers_an_until_at_the_date() {
    let clocks = Clocks::at(START);
    let gov = governor(&clocks);
    let mut a = Book::open(&gov, "devaaaaa");
    let op = a.first_put(START);
    let reply = translated(&op, &clocks, &budget("file", &op, START), Some("5"));
    assert_eq!(
        *fault(&reply),
        Fault::Budget {
            scope: BudgetScope::File,
            wait: BudgetWait::For(5_000),
        }
    );
}

#[test]
fn a8_fix1_a_large_budget_with_no_usable_until_pauses_big_sends_only() {
    let clocks = Clocks::at(START);
    let gov = governor(&clocks);
    let mut a = Book::open(&gov, "devaaaaa");
    let mut b = Book::open(&gov, "devbbbbb");
    let op = a.first_put(START);
    let reply = translated(&op, &clocks, &budget("large", &op, START), None);
    let done = Millis::from_u64(DONE);
    gov.lock()
        .report_remote(done, &op, &reply.result, &mut || 0);
    let shared = gov.lock();
    assert!(shared.admits(done, Lane::Writes), "writes go on");
    assert_eq!(
        shared.budget_hold(done, Lane::Writes, LARGE_UPLOAD_BYTES),
        None,
        "a small send goes on"
    );
    assert_eq!(
        shared.budget_hold(done, Lane::Writes, LARGE_UPLOAD_BYTES + 1),
        Some(Millis::from_u64(DONE + 1_600)),
        "a big send waits the fallback, jitter at its floor"
    );
    drop(shared);
    let puts = b.puts();
    b.until_wait(DONE);
    assert!(b.puts() > puts, "the other book's small PUT goes at once");
}
