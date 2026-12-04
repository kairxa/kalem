use std::net::ToSocketAddrs;
use std::time::Instant;

use kalem_sync_engine::hosted::{Platform, kalem_client};
use tungstenite::stream::MaybeTlsStream;

use super::*;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum ConnectFail {
    Timeout,
    Cancelled,
    Network,
    Tls,
    Http(u16),
    Unauthorized,
    Handshake,
}

fn upgrade_code(body: &Option<Vec<u8>>) -> Option<String> {
    let body = body.as_ref()?;
    let text = std::str::from_utf8(body).ok()?;
    serde_json::from_str::<serde_json::Value>(text)
        .ok()?
        .get("error")?
        .as_str()
        .map(str::to_owned)
}

impl ConnectFail {
    fn of(error: tungstenite::Error) -> Self {
        match error {
            tungstenite::Error::Io(io) if io.kind() == std::io::ErrorKind::TimedOut => {
                Self::Timeout
            }
            tungstenite::Error::Io(_) => Self::Network,
            tungstenite::Error::Tls(_) => Self::Tls,
            tungstenite::Error::Http(response) => {
                let status = response.status().as_u16();
                if status == 401
                    && upgrade_code(response.body()).is_some_and(|code| code != "ticket")
                {
                    Self::Unauthorized
                } else {
                    Self::Http(status)
                }
            }
            tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed => {
                Self::Network
            }
            _ => Self::Handshake,
        }
    }

    fn word(&self) -> String {
        match self {
            Self::Timeout => "timeout".to_owned(),
            Self::Cancelled => "cancelled".to_owned(),
            Self::Network => "network".to_owned(),
            Self::Tls => "tls".to_owned(),
            Self::Http(status) => format!("http {status}"),
            Self::Unauthorized => "http 401 unauthorized".to_owned(),
            Self::Handshake => "handshake".to_owned(),
        }
    }
}

fn live_tcp(stream: &MaybeTlsStream<TcpStream>) -> Result<&TcpStream, ConnectFail> {
    match stream {
        MaybeTlsStream::Plain(tcp) => Ok(tcp),
        MaybeTlsStream::Rustls(tls) => Ok(tls.get_ref()),
        _ => Err(ConnectFail::Network),
    }
}

pub(super) fn platform() -> Platform {
    if cfg!(windows) {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else if cfg!(target_os = "android") {
        Platform::Android
    } else if cfg!(target_os = "ios") {
        Platform::Ios
    } else {
        Platform::Linux
    }
}

impl Live {
    pub(super) fn read_open(&mut self, now: Millis, actions: &mut Vec<Action>) {
        if self.machine.is_up() {
            debug_assert!(self.socket.is_some(), "an open machine holds its socket");
            for _ in 0..MAX_MSGS_PER_STEP {
                let Some(socket) = self.socket.as_mut() else {
                    break;
                };
                let started = Instant::now();
                let frame = socket.read();
                let receipt = matches!(&frame, Ok(tungstenite::Message::Text(_))).then(|| {
                    self.gov
                        .receipts()
                        .account(|| self.http.completion(now), false)
                });
                let elapsed = started.elapsed();
                if elapsed >= Duration::from_secs(1) {
                    super::log_timing(format_args!(
                        "live socket read took {}ms",
                        elapsed.as_millis()
                    ));
                }
                match frame {
                    Ok(tungstenite::Message::Text(text)) => {
                        let receipt = receipt.expect("text has a receipt");
                        let at = receipt.stamp.at;
                        if let Some(wall) = self.http.wall_at_receipt()
                            && let Some(mut gov) = self.gov.lock_current()
                        {
                            gov.sync_wall(at, wall);
                        }
                        let outs = self.machine.event(at, MachineEvent::Message(&text));
                        self.run(at, Some(receipt), outs, &mut *actions);
                        if self.socket.is_none() {
                            break;
                        }
                    }
                    Ok(
                        tungstenite::Message::Binary(_)
                        | tungstenite::Message::Ping(_)
                        | tungstenite::Message::Pong(_)
                        | tungstenite::Message::Frame(_),
                    ) => {
                        let at = self.http.completion(now);
                        let outs = self.machine.event(at, MachineEvent::Other);
                        self.run(at, None, outs, &mut *actions);
                    }
                    Ok(tungstenite::Message::Close(frame)) => {
                        let at = self.http.completion(now);
                        let code = frame.map(|close| u16::from(close.code));
                        self.drop_closed(at, code, &mut *actions);
                        break;
                    }
                    Err(tungstenite::Error::Io(io))
                        if io.kind() == std::io::ErrorKind::WouldBlock
                            || io.kind() == std::io::ErrorKind::TimedOut =>
                    {
                        break;
                    }
                    Err(_) => {
                        let at = self.http.completion(now);
                        self.drop_closed(at, None, &mut *actions);
                        break;
                    }
                }
            }
        }
    }

    pub(super) fn dial(&mut self, now: Millis, pending: &mut VecDeque<Output>) {
        let ticket = self
            .ticket
            .take()
            .expect("a connect follows the ticket that armed it");
        let started = Instant::now();
        super::log_timing(format_args!("live connect started"));
        let connected = self.connect(&ticket);
        super::log_timing(format_args!(
            "live connect finished outcome={} in {}ms",
            connected
                .as_ref()
                .map_or_else(|fail| fail.word(), |_| String::from("connected")),
            started.elapsed().as_millis()
        ));
        match connected {
            Ok(socket) => {
                self.socket = Some(socket);
                pending.extend(self.machine.event(now, MachineEvent::Connected));
            }
            Err(ConnectFail::Cancelled) => {
                pending.extend(
                    self.machine
                        .event(now, MachineEvent::Ticket(TicketOutcome::Cancelled)),
                );
            }
            Err(unauthorized @ ConnectFail::Unauthorized) => {
                crate::core::log(&format!(
                    "sync live: connect failed ({})",
                    unauthorized.word()
                ));
                pending.extend(self.machine.event(now, MachineEvent::ConnectUnauthorized));
            }
            Err(fail) => {
                crate::core::log(&format!("sync live: connect failed ({})", fail.word()));
                pending.extend(self.machine.event(now, MachineEvent::ConnectFailed));
            }
        }
    }

    pub(super) fn ping(&mut self, now: Millis, pending: &mut VecDeque<Output>) {
        let Some(socket) = self.socket.as_mut() else {
            return;
        };
        if socket
            .send(tungstenite::Message::Ping(Vec::new().into()))
            .is_err()
        {
            crate::core::log("sync live: closed (drop)");
            drop(self.socket.take());
            pending.extend(self.machine.event(now, MachineEvent::Closed(None)));
        }
    }

    fn drop_closed(&mut self, now: Millis, code: Option<u16>, actions: &mut Vec<Action>) {
        match code {
            Some(code) => crate::core::log(&format!("sync live: closed ({code})")),
            None => crate::core::log("sync live: closed (drop)"),
        }
        drop(self.socket.take());
        let outs = self.machine.event(now, MachineEvent::Closed(code));
        self.run(now, None, outs, actions);
    }

    pub(super) fn connect(
        &mut self,
        ticket: &kalem_sync_engine::hosted::account::Ticket,
    ) -> Result<tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>, ConnectFail>
    {
        #[cfg(any(test, kalem_staging))]
        if self.http.requires_header() && self.extra.is_none() {
            return Err(ConnectFail::Network);
        }
        crate::core::research::net::install_crypto_provider();
        let cancel = self.http.cancel_flag();
        let addrs = resolve(
            &mut self.dns,
            &self.host,
            self.port,
            self.config.connect,
            &cancel,
        )?;
        let mut stream = None;
        for addr in &addrs {
            if cancel.is_cancelled() {
                return Err(ConnectFail::Cancelled);
            }
            if let Ok(connected) = TcpStream::connect_timeout(addr, self.config.connect) {
                stream = Some(connected);
                break;
            }
        }
        let Some(stream) = stream else {
            return Err(ConnectFail::Network);
        };
        if cancel.is_cancelled() {
            return Err(ConnectFail::Cancelled);
        }
        let _ = stream.set_nodelay(true);
        super::tls::set_keepalive(&stream).map_err(|_| ConnectFail::Network)?;
        stream
            .set_write_timeout(Some(self.config.connect))
            .map_err(|_| ConnectFail::Network)?;
        let first = self.config.connect.min(self.config.connect_deadline);
        stream
            .set_read_timeout(Some(first))
            .map_err(|_| ConnectFail::Network)?;
        let request = self.build_upgrade_request(ticket)?;
        let start = Instant::now();
        let tls = std::sync::Arc::new(super::tls::client_config());
        let socket = match tungstenite::client_tls_with_config(
            request,
            stream,
            None,
            Some(tungstenite::Connector::Rustls(tls)),
        ) {
            Ok((socket, _)) => socket,
            Err(tungstenite::HandshakeError::Interrupted(mid)) => {
                self.finish_handshake(mid, start, &cancel)?
            }
            Err(tungstenite::HandshakeError::Failure(error)) => return Err(ConnectFail::of(error)),
        };
        live_tcp(socket.get_ref())?
            .set_read_timeout(Some(self.config.read))
            .map_err(|_| ConnectFail::Network)?;
        Ok(socket)
    }

    pub(super) fn build_upgrade_request(
        &self,
        ticket: &kalem_sync_engine::hosted::account::Ticket,
    ) -> Result<tungstenite::handshake::client::Request, ConnectFail> {
        use tungstenite::client::IntoClientRequest;
        use tungstenite::http::HeaderValue;
        use tungstenite::http::header::{
            AUTHORIZATION, HeaderName, SEC_WEBSOCKET_PROTOCOL, USER_AGENT,
        };

        let uri: tungstenite::http::Uri = self.url.parse().expect("the live URL parses");
        let mut request = uri.into_client_request().map_err(ConnectFail::of)?;
        let protocols = Zeroizing::new(format!(
            "{LIVE_PROTOCOL}, {TICKET_PROTOCOL}{}",
            ticket.expose()
        ));
        let mut protocols_value =
            HeaderValue::from_str(protocols.as_str()).map_err(|_| ConnectFail::Handshake)?;
        protocols_value.set_sensitive(true);
        let bearer = Zeroizing::new(format!("Bearer {}", self.token.as_str()));
        let mut auth_value =
            HeaderValue::from_str(bearer.as_str()).map_err(|_| ConnectFail::Handshake)?;
        auth_value.set_sensitive(true);
        let id = kalem_client(env!("CARGO_PKG_VERSION"), platform());
        let id_value = HeaderValue::from_str(&id).map_err(|_| ConnectFail::Handshake)?;
        let headers = request.headers_mut();
        headers.insert(SEC_WEBSOCKET_PROTOCOL, protocols_value);
        headers.insert(AUTHORIZATION, auth_value);
        headers.insert(HeaderName::from_static("kalem-client"), id_value.clone());
        headers.insert(USER_AGENT, id_value);
        #[cfg(any(test, kalem_staging))]
        if let Some((name, value)) = &self.extra {
            let name =
                HeaderName::from_bytes(name.as_bytes()).map_err(|_| ConnectFail::Handshake)?;
            let value = HeaderValue::from_str(value).map_err(|_| ConnectFail::Handshake)?;
            headers.insert(name, value);
        }
        Ok(request)
    }

    fn finish_handshake(
        &self,
        mut mid: tungstenite::handshake::MidHandshake<
            tungstenite::ClientHandshake<tungstenite::stream::MaybeTlsStream<TcpStream>>,
        >,
        start: Instant,
        cancel: &super::http::CancelFlag,
    ) -> Result<tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>, ConnectFail>
    {
        loop {
            if cancel.is_cancelled() {
                return Err(ConnectFail::Cancelled);
            }
            if start.elapsed() >= self.config.connect_deadline {
                return Err(ConnectFail::Timeout);
            }
            let remaining = self.config.connect_deadline.saturating_sub(start.elapsed());
            live_tcp(mid.get_ref().get_ref())?
                .set_read_timeout(Some(self.config.connect.min(remaining)))
                .map_err(|_| ConnectFail::Network)?;
            match mid.handshake() {
                Ok((socket, _)) => return Ok(socket),
                Err(tungstenite::HandshakeError::Interrupted(resumed)) => mid = resumed,
                Err(tungstenite::HandshakeError::Failure(error)) => {
                    return Err(ConnectFail::of(error));
                }
            }
        }
    }
}

const RESOLVE_POLL: Duration = Duration::from_millis(20);

pub(super) type Lookup = std::sync::mpsc::Receiver<std::io::Result<Vec<std::net::SocketAddr>>>;

pub(super) fn resolve(
    pending: &mut Option<Lookup>,
    host: &str,
    port: u16,
    bound: Duration,
    cancel: &super::http::CancelFlag,
) -> Result<Vec<std::net::SocketAddr>, ConnectFail> {
    let target = (host.to_owned(), port);
    resolve_with(
        pending,
        move || {
            target
                .to_socket_addrs()
                .map(Iterator::collect::<Vec<std::net::SocketAddr>>)
        },
        bound,
        cancel,
    )
}

pub(super) fn resolve_with(
    pending: &mut Option<Lookup>,
    lookup: impl FnOnce() -> std::io::Result<Vec<std::net::SocketAddr>> + Send + 'static,
    bound: Duration,
    cancel: &super::http::CancelFlag,
) -> Result<Vec<std::net::SocketAddr>, ConnectFail> {
    if pending.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("kalem-sync-dns".into())
            .spawn(move || {
                let _ = tx.send(lookup());
            })
            .map_err(|_| ConnectFail::Network)?;
        *pending = Some(rx);
    }
    let start = Instant::now();
    loop {
        if cancel.is_cancelled() {
            return Err(ConnectFail::Cancelled);
        }
        let left = bound.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Err(ConnectFail::Timeout);
        }
        let Some(rx) = pending.as_ref() else {
            return Err(ConnectFail::Network);
        };
        match rx.recv_timeout(left.min(RESOLVE_POLL)) {
            Ok(answer) => {
                *pending = None;
                return answer.map_err(|_| ConnectFail::Network);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                *pending = None;
                return Err(ConnectFail::Network);
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}
