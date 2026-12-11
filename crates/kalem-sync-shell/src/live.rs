use std::collections::{BTreeMap, VecDeque};
use std::net::TcpStream;
use std::time::Duration;

use kalem_sync_engine::crypto::secret::Zeroizing;
use kalem_sync_engine::gov::{AccountCall, AccountReceipt, AccountStamp, SharedGovernor};
use kalem_sync_engine::hosted::StopKind;
use kalem_sync_engine::hosted::account::AccountView;
use kalem_sync_engine::model::Millis;
use kalem_sync_engine::shared::SplitMix64;
// adr:sync-runtime-quirks
use log as _;

use super::hosted::{self, FlowError};
#[cfg(test)]
use super::http::STAGING_BASE_URL;
use super::http::{self, Http, SYNC_BASE_URL};
use super::{log_timing, tls};

mod socket;
mod wire;
use self::socket::Lookup;
use self::wire::{Incoming, parse_incoming};

const LIVE_PATH: &str = "/v1/live";
const LIVE_PROTOCOL: &str = "kalem-live.1";
const TICKET_PROTOCOL: &str = "kt.";
const MAX_MSGS_PER_STEP: usize = 64;

#[derive(Debug, Clone)]
pub struct Config {
    pub backoff_base: Duration,
    pub backoff_cap: Duration,
    pub open_reset: Duration,
    pub ping_min: Duration,
    pub ping_max: Duration,
    pub pong_grace: Duration,
    pub replaced_wait: Duration,
    pub connect: Duration,
    pub connect_deadline: Duration,
    pub read: Duration,
    pub foreground_delay: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            backoff_base: Duration::from_secs(1),
            backoff_cap: Duration::from_secs(60),
            open_reset: Duration::from_secs(60),
            ping_min: Duration::from_secs(45),
            ping_max: Duration::from_secs(55),
            pong_grace: Duration::from_secs(150),
            replaced_wait: Duration::from_secs(300),
            connect: Duration::from_secs(10),
            connect_deadline: Duration::from_secs(30),
            read: Duration::from_millis(100),
            foreground_delay: if cfg!(target_os = "android") {
                Duration::from_secs(10)
            } else {
                Duration::ZERO
            },
        }
    }
}

fn ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

fn after(now: Millis, after: Duration) -> Millis {
    Millis::from_u64(now.as_u64().saturating_add(ms(after)))
}

pub enum Action {
    RemoteMoved { vault: String },
    Account(Box<AccountView>, AccountStamp),
    NoticesRev(String),
    Up,
    Down,
    Stopped(StopKind),
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropCause {
    Silent,
    BadHello,
}

impl DropCause {
    fn word(self) -> &'static str {
        match self {
            Self::Silent => "silent",
            Self::BadHello => "bad hello",
        }
    }
}

enum Output {
    GetTicket,
    Connect,
    SendPing,
    CloseSocket,
    DropSocket(DropCause),
    SetStop(StopKind),
    NoteAccount(Box<AccountView>),
    Action(Action),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TicketOutcome {
    Ok,
    RefusedUntil(Millis),
    Stopped(StopKind),
    Failed,
    Cancelled,
}

#[derive(Debug)]
enum MachineEvent<'a> {
    Tick,
    Ticket(TicketOutcome),
    Connected,
    ConnectFailed,
    ConnectUnauthorized,
    Message(&'a str),
    Other,
    Closed(Option<u16>),
    Focus,
    #[cfg(any(test, target_os = "android"))]
    Background,
    #[cfg(any(test, target_os = "android"))]
    Foreground,
}

enum State {
    Down {
        retry_at: Millis,
    },
    TicketWait,
    ConnectWait,
    Open {
        open_at: Millis,
        next_ping: Millis,
        last_rx: Millis,
        revoked: bool,
    },
    Replaced {
        until: Millis,
    },
    #[cfg(any(test, target_os = "android"))]
    Paused,
    Off,
}

struct Machine {
    state: State,
    config: Config,
    rng: SplitMix64,
    failures: u32,
    known: BTreeMap<String, String>,
}

impl Machine {
    fn new(now: Millis, seed: u64, config: Config) -> Self {
        let retry_at = after(now, config.foreground_delay);
        Self {
            state: State::Down { retry_at },
            config,
            rng: SplitMix64::new(seed),
            failures: 0,
            known: BTreeMap::new(),
        }
    }

    #[must_use]
    fn is_up(&self) -> bool {
        matches!(self.state, State::Open { .. })
    }

    #[cfg(any(test, target_os = "android"))]
    #[must_use]
    fn is_paused(&self) -> bool {
        matches!(self.state, State::Paused)
    }

    fn set_vault_cursor(&mut self, vault: &str, cursor: &str) {
        self.known.insert(vault.to_owned(), cursor.to_owned());
    }

    fn remove_vault(&mut self, vault: &str) {
        self.known.remove(vault);
    }

    fn event(&mut self, now: Millis, event: MachineEvent<'_>) -> Vec<Output> {
        match event {
            MachineEvent::Tick => self.tick(now),
            MachineEvent::Ticket(outcome) => self.ticket(now, outcome),
            MachineEvent::Connected => self.connected(now),
            MachineEvent::ConnectFailed => self.failed(now),
            MachineEvent::ConnectUnauthorized => self.connect_unauthorized(),
            MachineEvent::Message(text) => self.message(now, text),
            MachineEvent::Other => self.other(now),
            MachineEvent::Closed(code) => self.closed(now, code),
            MachineEvent::Focus => self.focus(),
            #[cfg(any(test, target_os = "android"))]
            MachineEvent::Background => self.background(),
            #[cfg(any(test, target_os = "android"))]
            MachineEvent::Foreground => self.foreground(now),
        }
    }

    fn tick(&mut self, now: Millis) -> Vec<Output> {
        match &self.state {
            State::Down { retry_at } if now.as_u64() >= retry_at.as_u64() => {
                self.state = State::TicketWait;
                vec![Output::GetTicket]
            }
            State::Open {
                open_at: _,
                next_ping,
                last_rx,
                revoked: _,
            } => {
                let next_ping = *next_ping;
                let last_rx = *last_rx;
                if now.as_u64().saturating_sub(last_rx.as_u64()) >= ms(self.config.pong_grace) {
                    let outs = vec![
                        Output::DropSocket(DropCause::Silent),
                        Output::Action(Action::Down),
                    ];
                    self.down_open(now);
                    outs
                } else if now.as_u64() >= next_ping.as_u64() {
                    let at = self.ping_at(now);
                    if let State::Open { next_ping, .. } = &mut self.state {
                        *next_ping = at;
                    }
                    vec![Output::SendPing]
                } else {
                    Vec::new()
                }
            }
            State::Replaced { until } if now.as_u64() >= until.as_u64() => {
                self.failures = 0;
                self.state = State::TicketWait;
                vec![Output::GetTicket]
            }
            State::Down { .. }
            | State::TicketWait
            | State::ConnectWait
            | State::Replaced { .. }
            | State::Off => Vec::new(),
            #[cfg(any(test, target_os = "android"))]
            State::Paused => Vec::new(),
        }
    }

    fn ticket(&mut self, now: Millis, outcome: TicketOutcome) -> Vec<Output> {
        if outcome == TicketOutcome::Cancelled
            && matches!(self.state, State::TicketWait | State::ConnectWait)
        {
            self.state = State::Off;
            return Vec::new();
        }
        if !matches!(self.state, State::TicketWait) {
            return Vec::new();
        }
        match outcome {
            TicketOutcome::Ok => {
                self.state = State::ConnectWait;
                vec![Output::Connect]
            }
            TicketOutcome::RefusedUntil(retry_at) => {
                self.state = State::Down { retry_at };
                Vec::new()
            }
            TicketOutcome::Stopped(kind) => {
                self.state = State::Off;
                vec![Output::Action(Action::Stopped(kind))]
            }
            TicketOutcome::Failed => self.failed(now),
            TicketOutcome::Cancelled => {
                self.state = State::Off;
                Vec::new()
            }
        }
    }

    fn connected(&mut self, now: Millis) -> Vec<Output> {
        #[cfg(any(test, target_os = "android"))]
        if matches!(self.state, State::Paused) {
            return vec![Output::CloseSocket];
        }
        if !matches!(self.state, State::ConnectWait) {
            return Vec::new();
        }
        let next_ping = self.ping_at(now);
        self.state = State::Open {
            open_at: now,
            next_ping,
            last_rx: now,
            revoked: false,
        };
        vec![Output::Action(Action::Up)]
    }

    fn connect_unauthorized(&mut self) -> Vec<Output> {
        if !matches!(self.state, State::ConnectWait) {
            return Vec::new();
        }
        self.state = State::Off;
        vec![
            Output::SetStop(StopKind::Unauthorized),
            Output::Action(Action::Stopped(StopKind::Unauthorized)),
        ]
    }

    fn failed(&mut self, now: Millis) -> Vec<Output> {
        if !matches!(
            self.state,
            State::TicketWait | State::ConnectWait | State::Down { .. }
        ) {
            return Vec::new();
        }
        self.failures = self.failures.saturating_add(1);
        let retry_at = self.backoff_at(now);
        self.state = State::Down { retry_at };
        Vec::new()
    }

    fn message(&mut self, now: Millis, text: &str) -> Vec<Output> {
        let State::Open { last_rx, .. } = &mut self.state else {
            return Vec::new();
        };
        *last_rx = now;
        match parse_incoming(text) {
            Incoming::Hello {
                vaults,
                account,
                notices,
            } => {
                let mut outs = Vec::new();
                for (id, cursor) in &vaults {
                    if self.known.get(id).is_none_or(|held| held != cursor) {
                        outs.push(Output::Action(Action::RemoteMoved { vault: id.clone() }));
                    }
                }
                if let Some(view) = account {
                    outs.push(Output::NoteAccount(Box::new(view)));
                }
                if let Some(rev) = notices {
                    outs.push(Output::Action(Action::NoticesRev(rev)));
                }
                outs
            }
            Incoming::HelloBad => {
                let outs = vec![
                    Output::DropSocket(DropCause::BadHello),
                    Output::Action(Action::Down),
                ];
                self.down_open(now);
                outs
            }
            Incoming::Changed { vault } => {
                vec![Output::Action(Action::RemoteMoved { vault })]
            }
            Incoming::AccountMsg(view) => vec![Output::NoteAccount(Box::new(view))],
            Incoming::Revoked => {
                if let State::Open { revoked, .. } = &mut self.state {
                    *revoked = true;
                }
                Vec::new()
            }
            Incoming::Bye { replaced } => {
                if replaced {
                    self.failures = 0;
                    self.state = State::Replaced {
                        until: after(now, self.config.replaced_wait),
                    };
                } else {
                    self.down_open(now);
                }
                vec![Output::CloseSocket, Output::Action(Action::Down)]
            }
            Incoming::Unknown => Vec::new(),
        }
    }

    fn other(&mut self, now: Millis) -> Vec<Output> {
        if let State::Open { last_rx, .. } = &mut self.state {
            *last_rx = now;
        }
        Vec::new()
    }

    fn closed(&mut self, now: Millis, code: Option<u16>) -> Vec<Output> {
        let revoked = match &self.state {
            State::Open { revoked, .. } => *revoked,
            _ => return Vec::new(),
        };
        match code {
            Some(4001) => {
                self.state = State::Off;
                vec![
                    Output::SetStop(StopKind::Unauthorized),
                    Output::Action(Action::Down),
                    Output::Action(Action::Stopped(StopKind::Unauthorized)),
                ]
            }
            Some(4002) => {
                self.failures = 0;
                self.state = State::Replaced {
                    until: after(now, self.config.replaced_wait),
                };
                vec![Output::Action(Action::Down)]
            }
            Some(1003) => {
                self.state = State::Off;
                vec![Output::Action(Action::Down), Output::Action(Action::Off)]
            }
            _ if revoked => {
                self.state = State::Off;
                vec![
                    Output::SetStop(StopKind::Unauthorized),
                    Output::Action(Action::Down),
                    Output::Action(Action::Stopped(StopKind::Unauthorized)),
                ]
            }
            _ => {
                self.down_open(now);
                vec![Output::Action(Action::Down)]
            }
        }
    }

    fn focus(&mut self) -> Vec<Output> {
        if !matches!(self.state, State::Replaced { .. }) {
            return Vec::new();
        }
        self.failures = 0;
        self.state = State::TicketWait;
        vec![Output::GetTicket]
    }

    #[cfg(any(test, target_os = "android"))]
    fn background(&mut self) -> Vec<Output> {
        match self.state {
            State::Off | State::Paused => Vec::new(),
            State::Open { .. } => {
                self.failures = 0;
                self.state = State::Paused;
                vec![Output::CloseSocket, Output::Action(Action::Down)]
            }
            State::Down { .. }
            | State::TicketWait
            | State::ConnectWait
            | State::Replaced { .. } => {
                self.failures = 0;
                self.state = State::Paused;
                Vec::new()
            }
        }
    }

    #[cfg(any(test, target_os = "android"))]
    fn foreground(&mut self, now: Millis) -> Vec<Output> {
        if !matches!(self.state, State::Paused) {
            return Vec::new();
        }
        self.failures = 0;
        self.state = State::Down {
            retry_at: after(now, self.config.foreground_delay),
        };
        Vec::new()
    }

    fn down_open(&mut self, now: Millis) {
        let open_at = match &self.state {
            State::Open { open_at, .. } => *open_at,
            _ => return,
        };
        if now.as_u64().saturating_sub(open_at.as_u64()) >= ms(self.config.open_reset) {
            self.failures = 1;
        } else {
            self.failures = self.failures.saturating_add(1);
        }
        let retry_at = self.backoff_at(now);
        self.state = State::Down { retry_at };
    }

    fn backoff_at(&mut self, now: Millis) -> Millis {
        let mut nominal = ms(self.config.backoff_base);
        for _ in 1..self.failures.min(32) {
            nominal = nominal.saturating_mul(2);
        }
        let nominal = nominal.min(ms(self.config.backoff_cap));
        let span = nominal / 5;
        let wait = nominal
            .saturating_sub(span)
            .saturating_add(self.rng.below(span.saturating_mul(2).saturating_add(1)));
        Millis::from_u64(now.as_u64().saturating_add(wait))
    }

    fn ping_at(&mut self, now: Millis) -> Millis {
        let span = ms(self.config.ping_max).saturating_sub(ms(self.config.ping_min));
        let wait = ms(self.config.ping_min).saturating_add(self.rng.below(span.saturating_add(1)));
        Millis::from_u64(now.as_u64().saturating_add(wait))
    }
}

pub struct Live {
    machine: Machine,
    http: Http,
    gov: SharedGovernor,
    token: Zeroizing<String>,
    host: String,
    port: u16,
    url: String,
    socket: Option<tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>>,
    ticket: Option<kalem_sync_engine::hosted::account::Ticket>,
    net: Vec<Result<(), FlowError>>,
    dns: Option<Lookup>,
    config: Config,
    #[cfg(any(test, kalem_staging))]
    extra: Option<(String, String)>,
}

impl Live {
    #[must_use]
    pub fn new(
        http: Http,
        gov: SharedGovernor,
        token: Zeroizing<String>,
        seed: u64,
        now: Millis,
    ) -> Self {
        let base = SYNC_BASE_URL.replacen("https://", "wss://", 1);
        #[cfg(any(test, kalem_staging))]
        let extra = http.extra_header();
        let channel = Self::build(http, gov, token, &base, Config::default(), seed, now);
        #[cfg(any(test, kalem_staging))]
        let channel = Self { extra, ..channel };
        channel
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[must_use]
    pub fn for_test(
        http: Http,
        gov: SharedGovernor,
        token: impl Into<Zeroizing<String>>,
        base: &str,
        config: Config,
        seed: u64,
        now: Millis,
    ) -> Self {
        let url = url::Url::parse(base).expect("a test base is a URL");
        assert_eq!(url.scheme(), "ws", "a test base is loopback ws");
        assert_eq!(
            url.host_str(),
            Some("127.0.0.1"),
            "a test base never leaves 127.0.0.1"
        );
        assert_eq!(url.path(), "/", "a test base carries no path");
        assert!(url.query().is_none(), "a test base carries no query");
        Self::build(
            http,
            gov,
            token.into(),
            base.trim_end_matches('/'),
            config,
            seed,
            now,
        )
    }

    #[cfg(test)]
    #[must_use]
    pub fn for_staging_test(
        http: Http,
        gov: SharedGovernor,
        token: Zeroizing<String>,
        seed: u64,
        now: Millis,
    ) -> Self {
        let base = STAGING_BASE_URL.replacen("https://", "wss://", 1);
        Self::build(http, gov, token, &base, Config::default(), seed, now)
    }

    fn build(
        http: Http,
        gov: SharedGovernor,
        token: Zeroizing<String>,
        base: &str,
        config: Config,
        seed: u64,
        now: Millis,
    ) -> Self {
        let url = format!("{base}{LIVE_PATH}");
        let parsed = url::Url::parse(&url).expect("the live URL parses");
        let host = parsed
            .host_str()
            .expect("the live URL names a host")
            .to_owned();
        let port = parsed
            .port_or_known_default()
            .expect("the live URL has a port");
        let machine = Machine::new(now, seed, config.clone());
        Self {
            machine,
            http,
            gov,
            token,
            host,
            port,
            url,
            socket: None,
            ticket: None,
            net: Vec::new(),
            dns: None,
            config,
            #[cfg(any(test, kalem_staging))]
            extra: None,
        }
    }

    #[cfg(test)]
    #[must_use]
    pub fn base(&self) -> &str {
        &self.url
    }

    #[cfg(any(test, kalem_staging))]
    pub fn set_extra_header(&mut self, name: &str, value: &str) {
        self.extra = Some((name.to_owned(), value.to_owned()));
    }

    pub fn set_vault_cursor(&mut self, vault: &str, cursor: &str) {
        self.machine.set_vault_cursor(vault, cursor);
    }

    pub fn remove_vault(&mut self, vault: &str) {
        self.machine.remove_vault(vault);
    }

    #[must_use]
    pub fn is_up(&self) -> bool {
        self.machine.is_up()
    }

    #[cfg(any(test, target_os = "android"))]
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.machine.is_paused()
    }

    #[cfg(any(test, target_os = "android"))]
    pub fn note_background(&mut self, now: Millis) -> Vec<Action> {
        let mut actions = Vec::new();
        let outs = self.machine.event(now, MachineEvent::Background);
        self.run(now, None, outs, &mut actions);
        actions
    }

    #[cfg(any(test, target_os = "android"))]
    pub fn note_foreground(&mut self, now: Millis) -> Vec<Action> {
        let mut actions = Vec::new();
        let outs = self.machine.event(now, MachineEvent::Foreground);
        self.run(now, None, outs, &mut actions);
        actions
    }

    pub fn take_net(&mut self) -> Vec<Result<(), FlowError>> {
        std::mem::take(&mut self.net)
    }

    pub fn note_focus(&mut self, now: Millis) -> Vec<Action> {
        let mut actions = Vec::new();
        let outs = self.machine.event(now, MachineEvent::Focus);
        self.run(now, None, outs, &mut actions);
        let after = self.http.completion(now);
        self.read_open(after, &mut actions);
        actions
    }

    pub fn step(&mut self, now: Millis) -> Vec<Action> {
        let mut actions = Vec::new();
        self.read_open(now, &mut actions);
        let at = self.http.completion(now);
        let outs = self.machine.event(at, MachineEvent::Tick);
        self.run(at, None, outs, &mut actions);
        let after = self.http.completion(at);
        self.read_open(after, &mut actions);
        actions
    }

    fn run(
        &mut self,
        now: Millis,
        receipt: Option<AccountReceipt>,
        outs: Vec<Output>,
        actions: &mut Vec<Action>,
    ) {
        let mut pending: VecDeque<Output> = outs.into();
        while let Some(out) = pending.pop_front() {
            match out {
                Output::GetTicket => self.take_ticket(now, &mut pending),
                Output::Connect => self.dial(now, &mut pending),
                Output::SendPing => self.ping(now, &mut pending),
                Output::CloseSocket => {
                    drop(self.socket.take());
                }
                Output::DropSocket(cause) => {
                    kalem_core::log(&format!("sync live: closed ({})", cause.word()));
                    drop(self.socket.take());
                }
                Output::SetStop(kind) => {
                    if let Some(mut gov) = self.gov.lock_current() {
                        let stamp = receipt.as_ref().map_or_else(
                            || self.gov.receipts().stamp(|| now),
                            |receipt| receipt.stamp,
                        );
                        gov.note_stop_stamped(stamp, kind);
                    }
                }
                Output::NoteAccount(view) => {
                    let receipt = receipt.as_ref().expect("Account arrives on a text frame");
                    if self
                        .gov
                        .lock_current()
                        .is_some_and(|mut gov| gov.note_account_stamped(receipt, &view, None))
                    {
                        actions.push(Action::Account(view, receipt.stamp));
                    }
                }
                Output::Action(action) => {
                    if matches!(action, Action::Off) {
                        kalem_core::log("sync live: off until restart (1003)");
                    }
                    actions.push(action);
                }
            }
        }
    }

    fn take_ticket(&mut self, now: Millis, pending: &mut VecDeque<Output>) {
        let res = hosted::ticket(&self.http, &self.gov, now, &self.token);
        self.net
            .push(res.as_ref().map(|_| ()).map_err(|error| *error));
        let outcome = match res {
            Ok(ticket) => {
                self.ticket = Some(ticket);
                TicketOutcome::Ok
            }
            Err(FlowError::Refused { retry_at, .. }) => match retry_at {
                Some(at) => TicketOutcome::RefusedUntil(at),
                None => TicketOutcome::Stopped(
                    self.gov.lock().stopped().unwrap_or(StopKind::Unauthorized),
                ),
            },
            Err(FlowError::Transient) => {
                match self.gov.lock().wait_until_account(now, AccountCall::Token) {
                    Some(at) => TicketOutcome::RefusedUntil(at),
                    None => TicketOutcome::Stopped(
                        self.gov.lock().stopped().unwrap_or(StopKind::Unauthorized),
                    ),
                }
            }
            Err(FlowError::Stopped(kind)) => TicketOutcome::Stopped(kind),
            Err(
                FlowError::Timeout
                | FlowError::Network
                | FlowError::Failed { .. }
                | FlowError::Clash
                | FlowError::QuotaVaults
                | FlowError::UpdateKalem,
            ) => TicketOutcome::Failed,
            Err(FlowError::Cancelled) => TicketOutcome::Cancelled,
        };
        pending.extend(self.machine.event(now, MachineEvent::Ticket(outcome)));
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
