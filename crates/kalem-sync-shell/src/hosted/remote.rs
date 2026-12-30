use super::*;

#[derive(Clone)]
pub(crate) struct BrowseOpts {
    pub(crate) cancel: crate::http::CancelFlag,
    pub(crate) max_body: usize,
}

thread_local! {
    static HISTORY_REPLY: std::cell::Cell<Option<HistoryReply>> =
        const { std::cell::Cell::new(None) };
    static BROWSE_OPTS: std::cell::RefCell<Option<BrowseOpts>> =
        const { std::cell::RefCell::new(None) };
}

pub(crate) fn current_browse_opts() -> Option<BrowseOpts> {
    BROWSE_OPTS.with(|cell| cell.borrow().clone())
}

struct BrowseOptsGuard(Option<BrowseOpts>);

impl Drop for BrowseOptsGuard {
    fn drop(&mut self) {
        let prev = self.0.take();
        BROWSE_OPTS.with(|cell| *cell.borrow_mut() = prev);
    }
}

pub(crate) fn with_browse_opts<T>(
    cancel: crate::http::CancelFlag,
    max_body: usize,
    exec: impl FnOnce() -> T,
) -> T {
    let prev = BROWSE_OPTS.with(|cell| cell.borrow_mut().replace(BrowseOpts { cancel, max_body }));
    let _guard = BrowseOptsGuard(prev);
    exec()
}

#[derive(Clone, Copy, Default)]
struct HistoryReply {
    status: Option<u16>,
    answered: bool,
}

fn note_history_reply(status: Option<u16>, answered: bool) {
    HISTORY_REPLY.with(|cell| {
        if let Some(mut reply) = cell.get() {
            reply.status = status.or(reply.status);
            reply.answered |= answered;
            cell.set(Some(reply));
        }
    });
}

pub(crate) struct HistoryLog {
    name: &'static str,
    ms: u128,
    reply: HistoryReply,
    log: Box<dyn FnMut(&str)>,
}

impl HistoryLog {
    pub(crate) fn end(mut self, judged: &Result<Reply, Fault>) {
        let line = history_end_line(self.name, self.ms, self.reply, judged);
        (self.log)(&line);
    }

    #[cfg(test)]
    pub(crate) fn answered(name: &'static str, status: u16, log: Box<dyn FnMut(&str)>) -> Self {
        Self {
            name,
            ms: 0,
            reply: HistoryReply {
                status: Some(status),
                answered: true,
            },
            log,
        }
    }
}

pub(crate) fn with_history_log(
    op: &RemoteOp,
    history: bool,
    exec: impl FnOnce() -> RemoteResult,
) -> (RemoteResult, Option<HistoryLog>) {
    with_history_log_into(
        op,
        history,
        exec,
        Box::new(|line| crate::log_timing(format_args!("{line}"))),
    )
}

pub(super) fn with_history_log_into(
    op: &RemoteOp,
    history: bool,
    exec: impl FnOnce() -> RemoteResult,
    mut log: Box<dyn FnMut(&str)>,
) -> (RemoteResult, Option<HistoryLog>) {
    if !history {
        return (exec(), None);
    }
    let name = history_op_name(op);
    log(&format!("history {name} started"));
    let started = std::time::Instant::now();
    HISTORY_REPLY.set(Some(HistoryReply::default()));
    let out = exec();
    let reply = HISTORY_REPLY.take().unwrap_or_default();
    let ms = started.elapsed().as_millis();
    (
        out,
        Some(HistoryLog {
            name,
            ms,
            reply,
            log,
        }),
    )
}

fn history_end_line(
    name: &str,
    ms: u128,
    reply: HistoryReply,
    result: &Result<Reply, Fault>,
) -> String {
    match (reply.status, result) {
        (Some(status), Ok(_)) => format!("history {name} finished status={status} in {ms}ms"),
        (Some(status), Err(fault)) => {
            format!("history {name} finished status={status} fault={fault:?} in {ms}ms")
        }
        (None, Err(fault)) if reply.answered => {
            format!("history {name} finished with the response incomplete ({fault:?}) in {ms}ms")
        }
        (None, Err(fault)) => {
            format!("history {name} finished with no reply ({fault:?}) in {ms}ms")
        }
        (None, Ok(_)) => format!("history {name} finished in {ms}ms"),
    }
}

fn history_op_name(op: &RemoteOp) -> &'static str {
    match op {
        RemoteOp::HistoryAppend { .. } => "append",
        RemoteOp::HistoryBlobCreate { .. } => "dependency create",
        RemoteOp::Get { key } if key.is_blob() => "dependency read",
        RemoteOp::Get { .. } => "exact read",
        _ => "operation",
    }
}

#[must_use]
pub fn account_request() -> Request {
    Request::new(Method::Get, "/v1/account".to_owned())
}

#[must_use]
pub fn meta_request() -> Request {
    Request::new(Method::Get, "/v1/meta".to_owned())
}

#[must_use]
pub fn notices_request(etag: Option<&str>) -> Request {
    let req = Request::new(Method::Get, "/v1/notices.json".to_owned());
    if let Some(etag) = etag {
        req.header("If-None-Match", etag.to_owned())
    } else {
        req
    }
}

#[must_use]
pub fn ticket_request() -> Request {
    Request::new(Method::Post, "/v1/live/ticket".to_owned())
}

#[must_use]
pub fn publish_assertion_request() -> Request {
    Request::new(Method::Post, "/v1/publish/assertion".to_owned())
        .json(r#"{"use":"desktop"}"#.to_owned())
}

#[must_use]
pub fn object_delete_request(vault: &str, key: &str, version: &Version) -> Request {
    Request::new(Method::Delete, format!("/v1/vaults/{vault}/o/{key}"))
        .header("If-Match", quote_etag(version))
}

pub fn note_fresh_account(
    gov: &SharedGovernor,
    receipt: &kalem_sync_engine::gov::AccountReceipt,
    res: &Response,
    account: &AccountView,
) -> bool {
    let server_now = parse_date(res);
    gov.lock_current()
        .is_some_and(|mut gov| gov.note_account_stamped(receipt, account, server_now))
}

fn checked_range(
    part: kalem_sync_engine::hosted::RangePart,
    start: u64,
    end: u64,
    status: u16,
) -> Result<Reply, Fault> {
    if part.start != start || part.end != end.min(part.total.saturating_sub(1)) {
        return Err(Fault::Refused(status));
    }
    Ok(Reply::Range {
        version: part.version,
        total: part.total,
        parts: part.parts,
        hash: part.hash,
        body: Body::inline(part.body.bytes().to_vec()),
    })
}

#[must_use]
pub fn meta_clears_426(meta: &MetaView, version: &str) -> bool {
    let Ok(version) = semver::Version::parse(version) else {
        return false;
    };
    let Ok(min) = semver::Version::parse(&meta.min_client) else {
        return false;
    };
    if version < min {
        return false;
    }
    !meta
        .blocked_clients
        .iter()
        .any(|blocked| semver::Version::parse(blocked).is_ok_and(|b| b == version))
}

#[must_use]
pub fn meta_sizes_ok(meta: &MetaView) -> bool {
    meta.api == 1 && meta.single_put_max == SINGLE_PUT_MAX && meta.part_size == PART_SIZE
}

fn reserve_wait(
    until: Option<Millis>,
    res: &Response,
    wall: Option<WallMillis>,
    retry_after: Option<u64>,
) -> u64 {
    let wait = || retry_after.unwrap_or(0).saturating_mul(1000);
    match (until, parse_date(res)) {
        (Some(until), Some(server_now))
            if until.as_u64() <= server_now.unix_ms() && retry_after.is_some() =>
        {
            wait()
        }
        (Some(until), Some(server_now)) => until.as_u64().saturating_sub(server_now.unix_ms()),
        (Some(_), None) if retry_after.is_some() => wait(),
        (Some(until), None) => wall.map_or(0, |wall| until.as_u64().saturating_sub(wall.unix_ms())),
        (None, _) => wait(),
    }
}

pub(super) fn own_file_key(error: HostedError, op: &RemoteOp) -> (HostedError, Option<Key>) {
    let HostedError::Budget {
        scope: kalem_sync_engine::hosted::BudgetScope::File,
        until,
        key,
        retry_after,
    } = error
    else {
        return (error, None);
    };
    let Some(named) = key else {
        return (HostedError::Refused(429), None);
    };
    let keep = || HostedError::Budget {
        scope: kalem_sync_engine::hosted::BudgetScope::File,
        until,
        key: None,
        retry_after,
    };
    let unusable = || HostedError::Budget {
        scope: kalem_sync_engine::hosted::BudgetScope::File,
        until: None,
        key: None,
        retry_after: None,
    };
    match op {
        RemoteOp::List { .. } | RemoteOp::Changes { .. } | RemoteOp::UploadAbort { .. } => {
            (HostedError::Refused(429), None)
        }
        RemoteOp::UploadPart { .. } | RemoteOp::UploadComplete { .. } => (keep(), Some(named)),
        RemoteOp::Get { key: sent }
        | RemoteOp::GetRange { key: sent, .. }
        | RemoteOp::Put { key: sent, .. }
        | RemoteOp::HistoryBlobCreate { key: sent, .. }
        | RemoteOp::UploadCreate { key: sent, .. } => {
            if *sent == named {
                (keep(), Some(named))
            } else {
                (unusable(), None)
            }
        }
        RemoteOp::HistoryAppend { key: sent, .. } => {
            if Key::parse_remote(&sent.wire_key()).is_some_and(|sent| sent == named) {
                (keep(), Some(named))
            } else {
                (unusable(), None)
            }
        }
    }
}

pub(super) fn fault_of(error: HostedError, res: &Response, wall: Option<WallMillis>) -> Fault {
    match error {
        HostedError::StaleEpoch => Fault::StaleEpoch,
        HostedError::StaleTip => Fault::StaleTip,
        HostedError::StaleParent => Fault::StaleParent,
        HostedError::ThinningBusy { retry_after } => {
            Fault::ThinningBusy(retry_after.unwrap_or(2).clamp(2, 3_600) * 1_000)
        }
        HostedError::HistoryReserve {
            resource,
            until,
            retry_after,
        } => Fault::HistoryReserve {
            resource,
            wait: (until.is_some() || retry_after.is_some()).then(|| {
                reserve_wait(until, res, wall, retry_after).max(reserve_wait(
                    None,
                    res,
                    wall,
                    retry_after,
                ))
            }),
        },
        HostedError::NotFound => Fault::NotFound,
        HostedError::CursorExpired => Fault::CursorExpired,
        HostedError::Busy { retry_after } => Fault::Busy { retry_after },
        HostedError::NoResend { status, max } => Fault::NoResend { status, max },
        HostedError::HashMismatch => Fault::HashMismatch,
        HostedError::Budget {
            scope,
            until,
            key: _,
            retry_after,
        } => Fault::Budget {
            scope,
            wait: budget_wait(until, res, wall, retry_after),
        },
        HostedError::Stop(kind) => Fault::Stop(kind),
        HostedError::Quota(kind) => Fault::Quota(kind),
        HostedError::UploadExpired => Fault::UploadExpired,
        HostedError::Edge { .. } => Fault::Edge,
        HostedError::Refused(status) => Fault::Refused(status),
        HostedError::Precondition { .. } => Fault::Refused(412),
        HostedError::Flow { status, .. } => Fault::Refused(status),
        HostedError::NoJsonBody { .. } | HostedError::Unusable(_) => Fault::UnusableResponse,
    }
}

pub struct HostedRemote {
    http: Http,
    gov: SharedGovernor,
    vault: String,
    token: Zeroizing<String>,
    now: Millis,
    page_len: u32,
    expire_advance_ms: Option<u64>,
}

impl HostedRemote {
    #[must_use]
    pub fn bind(
        http: &Http,
        gov: &SharedGovernor,
        vault: String,
        token: &str,
        now: Millis,
    ) -> Self {
        Self {
            http: http.for_vault(),
            gov: gov.clone(),
            vault,
            token: Zeroizing::new(token.to_owned()),
            now,
            page_len: PAGE_LIMIT,
            expire_advance_ms: None,
        }
    }

    pub fn set_now(&mut self, now: Millis) {
        self.now = now;
    }

    pub fn set_expire_advance_ms(&mut self, ms: u64) {
        self.expire_advance_ms = Some(ms);
    }

    pub fn write_kproject(
        &self,
        now: Millis,
        account: &AccountKey,
        meta: &ProjectMeta,
        cond: &Cond,
    ) -> Result<KProjectWrite, FlowError> {
        write_kproject(
            &self.http,
            &self.gov,
            now,
            &self.vault,
            &self.token,
            account,
            meta,
            cond,
        )
    }

    pub fn read_kproject(
        &self,
        now: Millis,
        account: &AccountKey,
    ) -> Result<Option<ProjectMeta>, FlowError> {
        read_kproject(
            &self.http,
            &self.gov,
            now,
            &self.vault,
            &self.token,
            account,
        )
    }
}

impl RemoteExec for HostedRemote {
    fn caps(&self) -> Caps {
        Caps {
            needs_write_epoch: true,
            changes: true,
            current_on_412: true,
            hash_in_listing: true,
            conditions: Conditions::Honoured,
            single_put_max: SINGLE_PUT_MAX,
            part_size: PART_SIZE,
        }
    }

    fn exec(&mut self, op: &RemoteOp) -> Result<Reply, Fault> {
        self.exchange(op).result
    }

    fn exec_proven(&mut self, op: &RemoteOp) -> RemoteResult {
        if op.is_fenced_write() && op.write_epoch().is_none() {
            return Err(Fault::MissingWriteEpoch).into();
        }
        let mut answer = self.exchange(op);
        if matches!(op, RemoteOp::List { .. } | RemoteOp::Changes { .. })
            && matches!(answer.result, Err(Fault::NotFound))
        {
            answer.result = Err(Fault::Refused(404));
        }
        if op.write_epoch().is_some()
            && !matches!(op, RemoteOp::HistoryAppend { .. })
            && matches!(answer.result, Err(Fault::StaleTip | Fault::StaleParent))
        {
            answer.result = Err(Fault::Refused(409));
        }
        let needs_proof = answer.result.is_ok()
            || matches!(
                answer.result,
                Err(Fault::CursorExpired | Fault::UploadExpired)
            )
            || (op.is_fenced_write() && matches!(answer.result, Err(Fault::ThinningBusy(_))))
            || matches!(
                (op, &answer.result),
                (
                    RemoteOp::Get { .. } | RemoteOp::GetRange { .. },
                    Err(Fault::NotFound)
                )
            );
        if needs_proof && answer.epoch.is_none() && !matches!(op, RemoteOp::UploadAbort { .. }) {
            answer.result = Err(Fault::UnusableResponse);
        }
        answer
    }
}

impl HostedRemote {
    fn exchange_put(
        &self,
        op: &RemoteOp,
        received: &std::cell::Cell<Option<WallMillis>>,
        budget_key: &mut Option<Key>,
        send: &mut impl FnMut(Request) -> Result<Response, Fault>,
    ) -> Result<Reply, Fault> {
        let (req, history_key) = match op {
            RemoteOp::Put {
                key, cond, body, ..
            } => (put_request(&self.vault, key, cond, body), None),
            RemoteOp::HistoryBlobCreate { key, body, .. } => {
                if !key.is_blob() {
                    return Err(Fault::NoResend {
                        status: 400,
                        max: None,
                    });
                }
                if body.bytes().len() as u64 > SINGLE_PUT_MAX {
                    return Err(Fault::NoResend {
                        status: 413,
                        max: Some(SINGLE_PUT_MAX),
                    });
                }
                let req = put_request(&self.vault, key, &Cond::IfNoneMatchAny, body);
                (crate::http::with_history_write_class(req), None)
            }
            RemoteOp::HistoryAppend {
                key,
                tip,
                parent,
                body,
                ..
            } => {
                let key =
                    Key::parse_remote(&key.wire_key()).expect("a History key is a remote key");
                let req = put_request(&self.vault, &key, &Cond::IfNoneMatchAny, body);
                let req = crate::http::with_history_conditions(req, tip.as_ref(), parent.as_ref());
                (req, Some(key))
            }
            _ => unreachable!("exchange routes only single PUTs here"),
        };
        let res = send(req)?;
        let result = match history_key {
            Some(key) => kalem_sync_engine::hosted::objects::history_append_response(&res, &key),
            None => put_response(&res),
        };
        result.map_err(|error| {
            let (error, key) = own_file_key(error, op);
            *budget_key = key;
            fault_of(error, &res, received.get())
        })
    }

    fn exchange(&self, op: &RemoteOp) -> RemoteResult {
        let mut epoch = None;
        let mut charged = 0;
        let mut account_stamp = None;
        let mut budget_key = None;
        let received = std::cell::Cell::new(None);
        let mut send = |req: Request| {
            let req = with_write_epoch(req, op.write_epoch());
            let (reply, receipt) =
                self.http
                    .send_received(&self.gov, self.now, &req, Some(&self.token), &mut charged);
            account_stamp = Some(receipt.stamp);
            reply
                .inspect(|res| {
                    received.set(self.http.wall_at_receipt());
                    epoch = response_epoch(res);
                    note_history_reply(Some(res.status()), false);
                })
                .map_err(|fail| {
                    epoch = fail.epoch;
                    note_history_reply(None, fail.answered);
                    match (fail.error, fail.answered) {
                        (SendError::Cancelled, _) => Fault::Cancelled,
                        (SendError::TooLarge, _) => Fault::BrowseTooLarge,
                        (_, true) => Fault::UnusableResponse,
                        (_, false) => Fault::Lost,
                    }
                })
        };
        let mut map_err = |error: HostedError, res: &Response| {
            let (error, key) = own_file_key(error, op);
            budget_key = key;
            fault_of(error, res, received.get())
        };
        let result = match op {
            RemoteOp::List { prefix, after } => {
                let req = list_request(&self.vault, *prefix, after.as_ref(), self.page_len);
                match send(req) {
                    Ok(res) => list_response(&res).map_err(|error| map_err(error, &res)),
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::Changes { since, prefix } => {
                let req = changes_request(&self.vault, since.as_ref(), *prefix, self.page_len);
                match send(req) {
                    Ok(res) => match changes_response(&res) {
                        Ok(Reply::Changes { cursor, more, .. }) if self.page_len == 0 => {
                            Ok(Reply::Changes {
                                items: Vec::new(),
                                cursor,
                                more,
                            })
                        }
                        parsed => parsed.map_err(|error| map_err(error, &res)),
                    },
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::Get { key } => {
                let req = get_request(&self.vault, key);
                match send(req) {
                    Ok(res) => get_response(&res).map_err(|error| map_err(error, &res)),
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::Put { .. }
            | RemoteOp::HistoryBlobCreate { .. }
            | RemoteOp::HistoryAppend { .. } => {
                self.exchange_put(op, &received, &mut budget_key, &mut send)
            }
            RemoteOp::UploadCreate {
                key,
                cond,
                size,
                parts,
                hash,
                ..
            } => {
                let req = upload_create_request(&self.vault, key, cond, *size, *parts, hash);
                match send(req) {
                    Ok(res) => match upload_create_response(&res) {
                        Ok(created) => Ok(Reply::UploadCreated {
                            upload: created.upload,
                            part_size: created.part_size,
                        }),
                        Err(HostedError::Precondition { current }) => {
                            Ok(Reply::Precondition { current })
                        }
                        Err(error) => Err(map_err(error, &res)),
                    },
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::UploadPart {
                upload,
                n,
                body,
                hash,
                ..
            } => {
                let req = upload_part_request(&self.vault, upload, *n, body.bytes(), hash);
                match send(req) {
                    Ok(res) => match upload_part_response(&res, *n) {
                        Ok(stored) => Ok(Reply::PartStored { n: stored.n }),
                        Err(error) => Err(map_err(error, &res)),
                    },
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::UploadComplete { upload, .. } => {
                let req = upload_complete_request(&self.vault, upload);
                match send(req) {
                    Ok(res) => upload_complete_response(&res).map_err(|error| map_err(error, &res)),
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::UploadAbort { upload } => {
                let req = upload_abort_request(&self.vault, upload);
                match send(req) {
                    Ok(res) => match upload_abort_response(&res) {
                        Ok(()) => Ok(Reply::Aborted),
                        Err(error) => Err(map_err(error, &res)),
                    },
                    Err(fault) => Err(fault),
                }
            }
            RemoteOp::GetRange { key, start, end } => {
                let req = range_request(&self.vault, key, *start, *end);
                match send(req) {
                    Ok(res) => match range_response(&res) {
                        Ok(part) => checked_range(part, *start, *end, res.status()),
                        Err(error) => Err(map_err(error, &res)),
                    },
                    Err(fault) => Err(fault),
                }
            }
        };
        RemoteResult {
            account_stamp,
            epoch,
            result,
            charged,
            budget_key,
        }
    }
}

impl ContractControl for HostedRemote {
    fn control_page_len(&mut self, len: usize) {
        self.page_len = len.min(PAGE_LIMIT as usize) as u32;
    }

    fn control_expire(&mut self) {
        let advance = self.expire_advance_ms.expect(
            "control_expire needs set_expire_advance_ms (the harness sets it past its goneDays)",
        );
        let scratch = random_array::<16>().expect("the OS gives random bytes");
        let id = to_b32(&scratch[..]);
        let key = format!("x/{id}");
        let body = vec![0u8; 32];
        let put = Request::new(Method::Put, format!("/v1/vaults/{}/o/{key}", self.vault))
            .header("If-None-Match", "*".to_owned())
            .header("Content-Length", body.len().to_string())
            .header("Kalem-Hash", hex256(&part_hash(&body)))
            .bytes(body);
        let res = self
            .http
            .send(&put, Some(&self.token))
            .expect("control_expire: the scratch PUT failed");
        assert_eq!(res.status(), 201, "control_expire: the scratch PUT failed");
        let version = other_key_version(&res).expect("control_expire: missing stored version");
        let delete = object_delete_request(&self.vault, &key, &version);
        let res = self
            .http
            .send(&delete, Some(&self.token))
            .expect("control_expire: the scratch DELETE failed");
        if res.status() != 204 {
            panic!("control_expire: the scratch DELETE misanswered");
        }
        let advance_req = Request::new(Method::Post, "/test/advance".to_owned())
            .json(serde_json::json!({ "ms": advance }).to_string());
        let res = self
            .http
            .send(&advance_req, Some(&self.token))
            .expect("control_expire: the advance failed");
        if res.status() != 204 {
            panic!("control_expire: the advance misanswered");
        }
    }

    fn control_server_delete(&mut self, key: &Key) -> bool {
        let version = match self.exec(&RemoteOp::Get { key: key.clone() }) {
            Ok(Reply::Object { version, .. }) => version,
            Err(Fault::NotFound) => return false,
            Err(fault) => panic!("control_server_delete: the key's GET failed: {fault:?}"),
            Ok(_) => panic!("control_server_delete: the key's GET misanswered"),
        };
        let req = object_delete_request(&self.vault, key.as_str(), &version);
        let res = self
            .http
            .send(&req, Some(&self.token))
            .expect("control_server_delete: the delete failed");
        match res.status() {
            204 => true,
            404 => false,
            403 if matches!(map_error(&res), HostedError::Refused(403)) => false,
            status => panic!("control_server_delete: the delete answered {status}"),
        }
    }
}

pub(super) fn kproject_stored(res: &Response) -> bool {
    other_key_version(res).is_some()
}

pub(crate) fn other_key_version(res: &Response) -> Option<Version> {
    serde_json::from_slice::<serde_json::Value>(res.body())
        .ok()
        .and_then(|body| {
            let version = body.get("object")?.get("version")?.as_str()?;
            Version::from_wire(version)
        })
}

#[cfg(test)]
mod thinning_tests {
    use super::*;

    #[test]
    fn thinning_busy_caps_hosted_retry_after() {
        for (retry_after, seconds) in [
            (None, 2),
            (Some(0), 2),
            (Some(9), 9),
            (Some(u64::MAX), 3_600),
        ] {
            let mut headers = Vec::new();
            if let Some(value) = retry_after {
                headers.push(("Retry-After".to_owned(), value.to_string()));
            }
            let response = Response::new(503, headers, br#"{"error":"thinning_busy"}"#.to_vec());
            assert_eq!(
                fault_of(map_error(&response), &response, None),
                Fault::ThinningBusy(seconds * 1_000)
            );
        }
    }

    #[test]
    fn hosted_remote_wraps_and_redacts_device_token() {
        let secret = "ks1_remote_secret_token_do_not_expose";
        let http = Http::for_test("http://127.0.0.1:9", crate::http::Timeouts::default());
        let gov = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
        let remote = HostedRemote::bind(
            &http,
            &gov,
            "vault-1".to_owned(),
            secret,
            Millis::from_u64(0),
        );
        let token: &Zeroizing<String> = &remote.token;
        assert_eq!(token.as_str(), secret);
        assert!(!format!("{token:?}").contains(secret));
    }
}
