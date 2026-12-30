use std::sync::mpsc::RecvTimeoutError;

use kalem_sync_engine::crypto::secret::Zeroizing;
use kalem_sync_engine::hosted::RequestBody;

use super::*;

#[derive(Clone)]
pub(super) struct ReceiptCapture {
    scope: kalem_sync_engine::gov::ReceiptScope,
    elapsed: Option<crate::worker::Clock>,
    sent: Millis,
    route: &'static str,
    object_get: bool,
}

impl ReceiptCapture {
    pub(super) fn new(http: &Http, gov: &SharedGovernor, sent: Millis, req: &Request) -> Self {
        Self {
            scope: gov.receipts().clone(),
            elapsed: http
                .inner
                .clocks
                .as_ref()
                .map(|(elapsed, _)| elapsed.clone()),
            sent,
            route: route_of(req.path()),
            object_get: is_object_get(req),
        }
    }

    fn elapsed(&self) -> Millis {
        self.elapsed
            .as_ref()
            .map_or(self.sent, |elapsed| elapsed().max(self.sent))
    }

    pub(super) fn received(&self, status: u16) -> AccountReceipt {
        match (self.route, status) {
            ("account" | "redeem", 200) => self.scope.account(|| self.elapsed(), false),
            ("auth-sign-up", 201) | ("auth-sign-in" | "auth-recover-finish", 200 | 201) => {
                self.scope.account(|| self.elapsed(), true)
            }
            _ => self.scope.response(|| self.elapsed()),
        }
    }

    fn charge(&self, date: Option<kalem_sync_engine::model::WallMillis>, bytes: u64) {
        if bytes != 0 {
            self.scope.charge(|| self.elapsed(), date, bytes);
        }
    }
}

pub(super) struct Accounting<'a> {
    charged: &'a mut u64,
    capture: Option<ReceiptCapture>,
    pub(super) receipt: Option<AccountReceipt>,
}

impl<'a> Accounting<'a> {
    pub(super) fn new(charged: &'a mut u64, capture: Option<ReceiptCapture>) -> Self {
        Self {
            charged,
            capture,
            receipt: None,
        }
    }
}

fn charged_length(headers: &[(String, String)]) -> Option<u64> {
    Http::header_value(headers, "content-length")
        .and_then(|length| length.parse().ok())
        .or_else(|| {
            Http::header_value(headers, "content-range")
                .and_then(parse_content_range)
                .map(|(start, end, _)| end - start + 1)
        })
}

pub(super) fn build_authorization_header(
    token: &str,
) -> Result<reqwest::header::HeaderValue, reqwest::header::InvalidHeaderValue> {
    let bearer = Zeroizing::new(format!("Bearer {token}"));
    let mut value = reqwest::header::HeaderValue::from_str(bearer.as_str())?;
    value.set_sensitive(true);
    Ok(value)
}

fn map_send_error(error: reqwest::Error) -> (SendError, String) {
    if error.is_timeout() {
        return (SendError::Timeout, "connect".to_owned());
    }
    if error.is_builder() {
        return (SendError::Network, "bad request".to_owned());
    }
    let detail = error.without_url().to_string();
    (SendError::Network, detail)
}

const MAX_ASSERTION_RESPONSE_BYTES: usize = 16 * 1024;

struct ReadLimits {
    browse_cancel: Option<CancelFlag>,
    max_body: Option<usize>,
    prefix_len: usize,
    browse_cap: bool,
}

impl ReadLimits {
    fn for_request(req: &Request, range: Option<u64>) -> Self {
        let browse = crate::hosted::current_browse_opts();
        let assertion =
            (route_of(req.path()) == "publish-assertion").then_some(MAX_ASSERTION_RESPONSE_BYTES);
        let browse_max = browse.as_ref().map(|opts| opts.max_body);
        let (max_body, browse_cap) = match (assertion, browse_max) {
            (Some(a), Some(b)) if b <= a => (Some(b), true),
            (Some(a), _) => (Some(a), false),
            (None, Some(b)) => (Some(b), true),
            (None, None) => (None, false),
        };
        Self {
            browse_cancel: browse.map(|opts| opts.cancel),
            max_body,
            prefix_len: usize::try_from(range.unwrap_or(0)).unwrap_or(usize::MAX),
            browse_cap,
        }
    }

    fn is_cancelled(&self, door: &CancelFlag) -> bool {
        door.is_cancelled()
            || self
                .browse_cancel
                .as_ref()
                .is_some_and(CancelFlag::is_cancelled)
    }
}

fn read_reply(
    built: reqwest::blocking::RequestBuilder,
    cancel: CancelFlag,
    tx: std::sync::mpsc::SyncSender<Msg>,
    capture: Option<ReceiptCapture>,
    limits: ReadLimits,
) {
    if limits.is_cancelled(&cancel) {
        let _ = tx.send(Msg::Fail(SendError::Cancelled, String::new()));
        return;
    }
    let mut resp = match built.send() {
        Ok(resp) => resp,
        Err(error) => {
            let (error, detail) = map_send_error(error);
            let _ = tx.send(Msg::Fail(error, detail));
            return;
        }
    };
    let status = resp.status().as_u16();
    let headers: Vec<(String, String)> = resp
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_owned(),
                String::from_utf8_lossy(value.as_bytes()).into_owned(),
            )
        })
        .collect();
    let mut metered_chunk = None;
    if let Some(capture) = capture
        .as_ref()
        .filter(|capture| capture.object_get && matches!(status, 200 | 206))
    {
        let date = Http::header_value(&headers, "date").and_then(response::parse_date_header);
        if let Some(bytes) = charged_length(&headers) {
            capture.charge(date, bytes);
        } else {
            metered_chunk = Some((capture, date));
        }
    }
    if tx.send(Msg::Head(status, headers)).is_err() {
        return;
    }
    let effective_prefix = if status == 206 { limits.prefix_len } else { 0 };
    let mut buf = Zeroizing::new(vec![0u8; 65536]);
    let mut total_read: usize = 0;
    loop {
        if limits.is_cancelled(&cancel) {
            let _ = tx.send(Msg::Fail(SendError::Cancelled, String::new()));
            return;
        }
        match std::io::Read::read(&mut resp, &mut buf) {
            Ok(0) => {
                let receipt = capture.as_ref().map(|capture| capture.received(status));
                let _ = tx.send(Msg::End(receipt));
                return;
            }
            Ok(n) => {
                total_read = total_read.saturating_add(n);
                let assembled = effective_prefix.saturating_add(total_read);
                if limits.max_body.is_some_and(|limit| assembled > limit) {
                    let error = if limits.browse_cap {
                        SendError::TooLarge
                    } else {
                        SendError::Network
                    };
                    let _ = tx.send(Msg::Fail(error, "response too large".to_owned()));
                    return;
                }
                if let Some((capture, date)) = metered_chunk {
                    capture.charge(date, n as u64);
                }
                if tx
                    .send(Msg::Data(Zeroizing::new(buf[..n].to_vec())))
                    .is_err()
                {
                    return;
                }
            }
            Err(error) => {
                let _ = tx.send(Msg::Fail(SendError::Network, format!("{:?}", error.kind())));
                return;
            }
        }
    }
}

impl Http {
    pub(crate) fn send_received(
        &self,
        gov: &SharedGovernor,
        now: Millis,
        req: &Request,
        token: Option<&str>,
        charged: &mut u64,
    ) -> (Result<Response, Fail>, AccountReceipt) {
        let capture = ReceiptCapture::new(self, gov, now, req);
        let mut accounting = Accounting::new(charged, Some(capture.clone()));
        let result = self.send_kind(req, token, false, &mut accounting);
        let receipt = accounting.receipt.unwrap_or_else(|| capture.received(0));
        if let Err(fail) = &result {
            self.log_fail(req, fail);
        }
        (result, receipt)
    }

    #[allow(
        clippy::too_many_lines,
        reason = "legibility ratchet: existing function with 227 lines"
    )]
    pub(super) fn wire_attempt(
        &self,
        req: &Request,
        token: Option<&str>,
        notices: bool,
        range: Option<u64>,
        tap_body: &[u8],
        accounting: &mut Accounting<'_>,
    ) -> AttemptOut {
        let url = format!("{}{}", self.inner.base, req.path());
        let method = match req.method() {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
            Method::Patch => reqwest::Method::PATCH,
        };
        let client = if self.inner.use_direct {
            &self.inner.direct
        } else {
            &self.inner.client
        };
        let mut built = client.request(method, url);
        let mut sent_headers: Vec<(String, String)> = Vec::new();
        if notices {
            built = built
                .header("Accept", "application/json")
                .header("User-Agent", "kalem");
            sent_headers.push(("Accept".to_owned(), "application/json".to_owned()));
            sent_headers.push(("User-Agent".to_owned(), "kalem".to_owned()));
        } else {
            let id = kalem_client(env!("CARGO_PKG_VERSION"), platform());
            built = built.header("Kalem-Client", &id).header("User-Agent", &id);
            sent_headers.push(("Kalem-Client".to_owned(), id.clone()));
            sent_headers.push(("User-Agent".to_owned(), id));
            if let Some(token) = token {
                match build_authorization_header(token) {
                    Ok(value) => built = built.header("Authorization", value),
                    Err(_) => {
                        let bearer = Zeroizing::new(format!("Bearer {token}"));
                        built = built.header("Authorization", bearer.as_str());
                    }
                }
                sent_headers.push(("Authorization".to_owned(), "(redacted)".to_owned()));
            }
        }
        match req.body() {
            RequestBody::Json(text) => {
                built = built
                    .header("Content-Type", "application/json")
                    .body(text.clone());
                sent_headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
            }
            RequestBody::Bytes(bytes) => {
                built = built
                    .header("Content-Type", "application/octet-stream")
                    .body(bytes.clone());
                sent_headers.push((
                    "Content-Type".to_owned(),
                    "application/octet-stream".to_owned(),
                ));
            }
            RequestBody::None => {}
        }
        for (name, value) in req.headers() {
            if name.eq_ignore_ascii_case("content-length") {
                debug_assert_eq!(
                    value,
                    &tap_body.len().to_string(),
                    "the codec's Content-Length matches its bytes"
                );
                continue;
            }
            built = built.header(name, value);
            sent_headers.push((name.clone(), value.clone()));
        }
        if let Some(from) = range {
            built = built.header("Range", format!("bytes={from}-"));
            sent_headers.push(("Range".to_owned(), format!("bytes={from}-")));
        }
        #[cfg(any(test, kalem_staging))]
        if let Some((name, value)) = self.extra_header() {
            built = built.header(&name, &value);
        }
        #[cfg(test)]
        self.record_tap(req, &built, &sent_headers, tap_body);
        let cancel = self.inner.cancel.clone();
        let timeouts = &self.inner.timeouts;
        let first_limit = timeouts.first_byte_limit(tap_body.len());
        let stall = timeouts.stall;
        let poll = timeouts.poll;
        let (tx, rx) = std::sync::mpsc::sync_channel(8);
        let capture = accounting.capture.clone();
        let limits = ReadLimits::for_request(req, range);
        let browse_cancel = limits.browse_cancel.clone();
        std::thread::spawn(move || read_reply(built, cancel, tx, capture, limits));
        let started = Instant::now();
        let mut last = started;
        let mut head: Option<(u16, Vec<(String, String)>)> = None;
        let mut count_body = false;
        let mut body = Vec::new();
        loop {
            if self.inner.cancel.is_cancelled()
                || browse_cancel.as_ref().is_some_and(CancelFlag::is_cancelled)
            {
                return match head {
                    Some((status, headers)) => AttemptOut::Cut(Cut {
                        status,
                        headers,
                        prefix: body,
                        error: SendError::Cancelled,
                        detail: String::new(),
                    }),
                    None => AttemptOut::Fail(SendError::Cancelled, String::new()),
                };
            }
            if head.is_none() && started.elapsed() >= first_limit {
                return AttemptOut::Fail(SendError::Timeout, "first byte".to_owned());
            }
            if last.elapsed() >= stall
                && let Some((status, headers)) = head
            {
                return AttemptOut::Cut(Cut {
                    status,
                    headers,
                    prefix: body,
                    error: SendError::Timeout,
                    detail: "stalled".to_owned(),
                });
            }
            match rx.recv_timeout(poll) {
                Ok(Msg::Head(status, headers)) => {
                    if matches!(status, 200 | 206) && is_object_get(req) {
                        let length = charged_length(&headers);
                        if let Some(length) = length {
                            *accounting.charged = accounting.charged.saturating_add(length);
                        } else {
                            count_body = true;
                        }
                    }
                    head = Some((status, headers));
                    last = Instant::now();
                }
                Ok(Msg::Data(chunk)) => {
                    if count_body {
                        *accounting.charged = accounting.charged.saturating_add(chunk.len() as u64);
                    }
                    body.extend_from_slice(&chunk);
                    last = Instant::now();
                }
                Ok(Msg::End(receipt)) => {
                    accounting.receipt = receipt;
                    return match head {
                        Some((status, headers)) => AttemptOut::Full(Full {
                            status,
                            headers,
                            body,
                        }),
                        None => AttemptOut::Fail(SendError::Network, "no headers".to_owned()),
                    };
                }
                Ok(Msg::Fail(error, detail)) => match head {
                    Some((status, headers)) => {
                        return AttemptOut::Cut(Cut {
                            status,
                            headers,
                            prefix: body,
                            error,
                            detail,
                        });
                    }
                    None => return AttemptOut::Fail(error, detail),
                },
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => match head {
                    Some((status, headers)) => {
                        return AttemptOut::Cut(Cut {
                            status,
                            headers,
                            prefix: body,
                            error: SendError::Network,
                            detail: "connection lost".to_owned(),
                        });
                    }
                    None => {
                        return AttemptOut::Fail(SendError::Network, "connection lost".to_owned());
                    }
                },
            }
        }
    }

    #[cfg(test)]
    fn record_tap(
        &self,
        req: &Request,
        built: &reqwest::blocking::RequestBuilder,
        headers: &[(String, String)],
        body: &[u8],
    ) {
        let mut tap = self.inner.tap.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(tap) = tap.as_mut() {
            let (url, headers) = if tap.wire_headers {
                let request = built
                    .try_clone()
                    .expect("the synthetic request is cloneable")
                    .build()
                    .expect("the synthetic request builds");
                let headers = request
                    .headers()
                    .iter()
                    .map(|(name, value)| {
                        (
                            name.to_string(),
                            String::from_utf8_lossy(value.as_bytes()).into_owned(),
                        )
                    })
                    .collect();
                (Some(request.url().to_string()), headers)
            } else {
                (None, headers.to_vec())
            };
            tap.records.push(Tapped {
                method: req.method().as_str().to_owned(),
                path: req.path().to_owned(),
                url,
                headers,
                body: body.to_vec(),
            });
        }
    }

    pub(super) fn tap_body(req: &Request) -> &[u8] {
        match req.body() {
            RequestBody::Json(text) => text.as_bytes(),
            RequestBody::Bytes(bytes) => bytes.as_slice(),
            RequestBody::None => &[],
        }
    }
}
