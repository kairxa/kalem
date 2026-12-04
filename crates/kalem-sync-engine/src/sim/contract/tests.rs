use super::*;
use crate::remote::Caps;

#[test]
fn the_suite_passes_on_both_dialects() {
    let mut hosted = MemRemote::hosted();
    remote_contract(&mut hosted);
    remote_contract_faults(&mut hosted);
    let mut list_only = MemRemote::list_only(99);
    remote_contract(&mut list_only);
    remote_contract_faults(&mut list_only);
}

#[test]
fn the_upload_suite_passes_on_both_dialects() {
    let mut hosted = MemRemote::hosted();
    remote_contract_uploads(&mut hosted);
    let mut list_only = MemRemote::list_only(99);
    remote_contract_uploads(&mut list_only);
}

struct FakeStored {
    inner: MemRemote,
}

impl RemoteExec for FakeStored {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        if matches!(op, RemoteOp::Put { .. }) {
            return Ok(Reply::Stored {
                receipt: None,
                version: Some(Version::new("fake".to_owned())),
            });
        }
        self.inner.exec(op)
    }
}

#[test]
#[should_panic(expected = "exactly one write wins")]
fn a_backend_that_ignores_conditions_fails_it() {
    let mut liar = FakeStored {
        inner: MemRemote::hosted(),
    };
    remote_contract(&mut liar);
}

struct DupeFeed {
    inner: MemRemote,
}

impl RemoteExec for DupeFeed {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        match self.inner.exec(op)? {
            Reply::Changes {
                items,
                cursor,
                more,
            } => {
                let mut duped = items.clone();
                duped.extend(items);
                Ok(Reply::Changes {
                    items: duped,
                    cursor,
                    more,
                })
            }
            reply => Ok(reply),
        }
    }
}

#[test]
#[should_panic(expected = "the feed lists each key once")]
fn a_feed_that_lists_every_key_twice_fails_it() {
    let mut dupe = DupeFeed {
        inner: MemRemote::hosted(),
    };
    remote_contract(&mut dupe);
}

struct Blind412 {
    inner: MemRemote,
}

impl RemoteExec for Blind412 {
    fn caps(&self) -> Caps {
        self.inner.caps()
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        match self.inner.exec(op)? {
            Reply::Precondition { .. } => Ok(Reply::Precondition {
                current: Current::Unknown,
            }),
            reply => Ok(reply),
        }
    }
}

#[test]
#[should_panic(expected = "a hosted 412 carries the row")]
fn a_hosted_backend_with_bodyless_412s_fails_it() {
    let mut blind = Blind412 {
        inner: MemRemote::hosted(),
    };
    remote_contract(&mut blind);
}
