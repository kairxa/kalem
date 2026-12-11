use std::time::Instant;

use super::socket::{ConnectFail, platform, resolve, resolve_with};
use super::*;
use kalem_sync_engine::gov::Policy;
use kalem_sync_engine::hosted::kalem_client;
use kalem_sync_engine::model::Lane;

use crate::stub::{Answer, Stub, WsStub};

const NOW: u64 = 1_800_000_000_000;

fn at(ms: u64) -> Millis {
    Millis::from_u64(NOW + ms)
}

fn config() -> Config {
    Config {
        backoff_base: Duration::from_millis(100),
        backoff_cap: Duration::from_millis(800),
        open_reset: Duration::from_millis(500),
        ping_min: Duration::from_millis(100),
        ping_max: Duration::from_millis(200),
        pong_grace: Duration::from_millis(400),
        replaced_wait: Duration::from_millis(600),
        connect: Duration::from_secs(2),
        connect_deadline: Duration::from_millis(300),
        read: Duration::from_millis(10),
        foreground_delay: Duration::ZERO,
    }
}

fn machine() -> Machine {
    Machine::new(at(0), 7, config())
}

fn action_tag(action: &Action) -> String {
    match action {
        Action::RemoteMoved { vault } => format!("moved:{vault}"),
        Action::Account(_, _) => "account".to_owned(),
        Action::NoticesRev(rev) => format!("notices:{rev}"),
        Action::Up => "up".to_owned(),
        Action::Down => "down".to_owned(),
        Action::Stopped(kind) => format!("stopped:{kind:?}"),
        Action::Off => "off".to_owned(),
    }
}

fn tags(outs: &[Output]) -> Vec<String> {
    outs.iter()
        .map(|out| match out {
            Output::GetTicket => "ticket".to_owned(),
            Output::Connect => "connect".to_owned(),
            Output::SendPing => "ping".to_owned(),
            Output::CloseSocket => "close".to_owned(),
            Output::DropSocket(cause) => format!("drop:{cause:?}"),
            Output::SetStop(kind) => format!("stop:{kind:?}"),
            Output::NoteAccount(_) => "note-account".to_owned(),
            Output::Action(action) => action_tag(action),
        })
        .collect()
}

fn atags(actions: &[Action]) -> Vec<String> {
    actions.iter().map(action_tag).collect()
}

const ACCOUNT: &str = r#"{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaa","loginKind":"username","state":"trial","trialUntil":1793500000000,"paidUntil":null,"codeUntil":null,"deleteOn":1794709600000,"notice":null,"paused":[],"limits":{"days":14,"storage":100000000,"devices":3,"fileMax":5000000,"objectMax":5066813,"objects":20000,"vaults":100,"downloadFloor":300000000,"downloadPerStored":3},"usage":{"bytes":0,"held":0,"objects":0,"vaults":0,"devices":1,"downloadedToday":0,"downloadBudget":300000000}}"#;

fn hello(vaults: &str) -> String {
    format!(r#"{{"t":"hello","vaults":{vaults},"account":{ACCOUNT},"notices":"r7"}}"#)
}

fn open_machine() -> Machine {
    let mut machine = machine();
    let outs = machine.event(at(0), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
    let outs = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok));
    assert_eq!(tags(&outs), ["connect"]);
    let outs = machine.event(at(0), MachineEvent::Connected);
    assert_eq!(tags(&outs), ["up"]);
    assert!(machine.is_up());
    machine
}

#[test]
fn the_first_tick_takes_a_ticket_at_once() {
    let mut machine = machine();
    assert!(!machine.is_up());
    let outs = machine.event(at(0), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
    let outs = machine.event(at(0), MachineEvent::Tick);
    assert!(outs.is_empty());
}

#[test]
fn ticket_ok_connects_and_connected_comes_up() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let outs = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok));
    assert_eq!(tags(&outs), ["connect"]);
    assert!(!machine.is_up());
    let outs = machine.event(at(0), MachineEvent::Connected);
    assert_eq!(tags(&outs), ["up"]);
    assert!(machine.is_up());
}

#[test]
fn hello_moves_only_the_vaults_whose_cursor_moved() {
    let mut machine = open_machine();
    machine.set_vault_cursor("a", "c1");
    machine.set_vault_cursor("b", "c2");
    let text = hello(r#"{"c":"c9","b":"c3","a":"c1"}"#);
    let outs = machine.event(at(10), MachineEvent::Message(&text));
    assert_eq!(
        tags(&outs),
        ["moved:b", "moved:c", "note-account", "notices:r7"]
    );
}

#[test]
fn hello_with_no_moves_reports_only_account_and_notices() {
    let mut machine = open_machine();
    machine.set_vault_cursor("a", "c1");
    let text = hello(r#"{"a":"c1"}"#);
    let outs = machine.event(at(10), MachineEvent::Message(&text));
    assert_eq!(tags(&outs), ["note-account", "notices:r7"]);
}

#[test]
fn hello_without_vaults_drops_for_a_fresh_one() {
    for text in [
        hello("null"),
        r#"{"t":"hello","account":null}"#.to_owned(),
        r#"{"t":"hello","vaults":[1]}"#.to_owned(),
    ] {
        let mut machine = open_machine();
        let outs = machine.event(at(10), MachineEvent::Message(&text));
        assert_eq!(tags(&outs), ["drop:BadHello", "down"], "{text}");
        assert!(!machine.is_up());
        let outs = machine.event(at(10), MachineEvent::Tick);
        assert!(outs.is_empty());
        let outs = machine.event(at(10 + 120), MachineEvent::Tick);
        assert_eq!(tags(&outs), ["ticket"], "{text}");
    }
}

#[test]
fn hello_with_a_bad_account_still_catches_up() {
    let mut machine = open_machine();
    let text = r#"{"t":"hello","vaults":{"b":"c3"},"account":{"id":"nope"},"notices":"r7"}"#;
    let outs = machine.event(at(10), MachineEvent::Message(text));
    assert_eq!(tags(&outs), ["moved:b", "notices:r7"]);
}

#[test]
fn hello_ignores_malformed_or_oversized_notices_rev() {
    let long_rev = "a".repeat(65);
    for text in [
        r#"{"t":"hello","vaults":{},"account":null,"notices":""}"#.to_owned(),
        r#"{"t":"hello","vaults":{},"account":null,"notices":"bad rev"}"#.to_owned(),
        r#"{"t":"hello","vaults":{},"account":null,"notices":"line\nbreak"}"#.to_owned(),
        format!(r#"{{"t":"hello","vaults":{{}},"account":null,"notices":"{long_rev}"}}"#),
    ] {
        let mut machine = open_machine();
        let outs = machine.event(at(10), MachineEvent::Message(&text));
        assert!(outs.is_empty(), "malformed notices rev dropped: {text}");
    }
}

#[test]
fn changed_starts_a_fetch_whatever_its_by_and_cursor() {
    for (text, vault) in [
        (
            r#"{"t":"changed","vault":"b","cursor":"c9","by":"dddddddddddddddddddddddddd"}"#,
            "b",
        ),
        (r#"{"t":"changed","vault":"b"}"#, "b"),
        (
            r#"{"t":"changed","vault":"new-vault","cursor":7,"by":null,"x":[1]}"#,
            "new-vault",
        ),
    ] {
        let mut machine = open_machine();
        let outs = machine.event(at(10), MachineEvent::Message(text));
        assert_eq!(tags(&outs), [format!("moved:{vault}")], "{text}");
    }
}

#[test]
fn changed_without_a_vault_is_ignored() {
    let mut machine = open_machine();
    for text in [
        r#"{"t":"changed","cursor":"c9"}"#,
        r#"{"t":"changed","vault":7}"#,
        r#"{"t":"changed","vault":null}"#,
    ] {
        let outs = machine.event(at(10), MachineEvent::Message(text));
        assert!(outs.is_empty(), "{text}");
    }
}

#[test]
fn unknown_frames_are_ignored() {
    let mut machine = open_machine();
    for text in [
        r#"{"t":"presence","x":1}"#,
        r#"{"t":7}"#,
        r#"{"nope":true}"#,
        "not json at all",
        "",
        "[]",
        "null",
    ] {
        let outs = machine.event(at(10), MachineEvent::Message(text));
        assert!(outs.is_empty(), "{text}");
    }
    assert!(machine.is_up());
}

#[test]
fn other_frames_are_liveness_only() {
    let mut machine = open_machine();
    let outs = machine.event(at(10), MachineEvent::Other);
    assert!(outs.is_empty());
}

#[test]
fn account_message_fans_out_and_sends_no_request() {
    let mut machine = open_machine();
    let text = format!(r#"{{"t":"account","account":{ACCOUNT}}}"#);
    let outs = machine.event(at(10), MachineEvent::Message(&text));
    assert_eq!(tags(&outs), ["note-account"]);
}

#[test]
fn account_message_with_a_bad_body_is_ignored() {
    let mut machine = open_machine();
    for text in [
        r#"{"t":"account"}"#.to_owned(),
        r#"{"t":"account","account":null}"#.to_owned(),
        r#"{"t":"account","account":{}}"#.to_owned(),
    ] {
        let outs = machine.event(at(10), MachineEvent::Message(&text));
        assert!(outs.is_empty(), "{text}");
    }
}

#[test]
fn revoked_then_4001_sets_the_stop() {
    let mut machine = open_machine();
    let outs = machine.event(at(10), MachineEvent::Message(r#"{"t":"revoked"}"#));
    assert!(outs.is_empty());
    assert!(machine.is_up());
    let outs = machine.event(at(11), MachineEvent::Closed(Some(4001)));
    assert_eq!(
        tags(&outs),
        ["stop:Unauthorized", "down", "stopped:Unauthorized"]
    );
    assert!(!machine.is_up());
    let outs = machine.event(at(11 + 3_600_000), MachineEvent::Tick);
    assert!(outs.is_empty());
}

#[test]
fn revoked_then_a_plain_close_still_stops() {
    for code in [Some(1000), Some(1012), None] {
        let mut machine = open_machine();
        let _ = machine.event(at(10), MachineEvent::Message(r#"{"t":"revoked"}"#));
        let outs = machine.event(at(11), MachineEvent::Closed(code));
        assert_eq!(
            tags(&outs),
            ["stop:Unauthorized", "down", "stopped:Unauthorized"],
            "{code:?}"
        );
    }
}

#[test]
fn close_4001_without_revoked_sets_the_stop() {
    let mut machine = open_machine();
    let outs = machine.event(at(10), MachineEvent::Closed(Some(4001)));
    assert_eq!(
        tags(&outs),
        ["stop:Unauthorized", "down", "stopped:Unauthorized"]
    );
}

#[test]
fn bye_deploy_reconnects_under_backoff() {
    let mut machine = open_machine();
    let outs = machine.event(
        at(10),
        MachineEvent::Message(r#"{"t":"bye","reason":"deploy"}"#),
    );
    assert_eq!(tags(&outs), ["close", "down"]);
    assert!(!machine.is_up());
    let outs = machine.event(at(10), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(10 + 120), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn bye_deleting_and_unknown_reasons_reconnect_too() {
    for text in [
        r#"{"t":"bye","reason":"deleting"}"#,
        r#"{"t":"bye","reason":"later"}"#,
        r#"{"t":"bye"}"#,
        r#"{"t":"bye","reason":7}"#,
    ] {
        let mut machine = open_machine();
        let outs = machine.event(at(10), MachineEvent::Message(text));
        assert_eq!(tags(&outs), ["close", "down"], "{text}");
        let outs = machine.event(at(10 + 120), MachineEvent::Tick);
        assert_eq!(tags(&outs), ["ticket"], "{text}");
    }
}

#[test]
fn bye_replaced_waits_for_focus_or_five_minutes() {
    let mut machine = open_machine();
    let outs = machine.event(
        at(10),
        MachineEvent::Message(r#"{"t":"bye","reason":"replaced"}"#),
    );
    assert_eq!(tags(&outs), ["close", "down"]);
    let outs = machine.event(at(10 + 599), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(10 + 599), MachineEvent::Focus);
    assert_eq!(tags(&outs), ["ticket"]);
    let mut machine = open_machine();
    let _ = machine.event(
        at(10),
        MachineEvent::Message(r#"{"t":"bye","reason":"replaced"}"#),
    );
    let outs = machine.event(at(10 + 600), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn close_4002_waits_like_replaced() {
    let mut machine = open_machine();
    let outs = machine.event(at(10), MachineEvent::Closed(Some(4002)));
    assert_eq!(tags(&outs), ["down"]);
    let outs = machine.event(at(10 + 599), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(10 + 599), MachineEvent::Focus);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn close_1003_stays_off_until_restart() {
    let mut machine = open_machine();
    let outs = machine.event(at(10), MachineEvent::Closed(Some(1003)));
    assert_eq!(tags(&outs), ["down", "off"]);
    let outs = machine.event(at(10 + 3_600_000), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(10 + 3_600_000), MachineEvent::Focus);
    assert!(outs.is_empty());
}

#[test]
fn drops_back_off_1_2_4_to_the_cap() {
    let mut machine = open_machine();
    let mut opened = 0;
    for (round, nominal) in [100, 200, 400, 800, 800].into_iter().enumerate() {
        let dropped = opened + 10;
        let outs = machine.event(at(dropped), MachineEvent::Closed(None));
        assert_eq!(tags(&outs), ["down"]);
        let low = nominal - nominal / 5;
        let high = nominal + nominal / 5 + 1;
        let outs = machine.event(at(dropped + low - 1), MachineEvent::Tick);
        assert!(outs.is_empty(), "round {round}: nothing before {low}");
        let outs = machine.event(at(dropped + high), MachineEvent::Tick);
        assert_eq!(tags(&outs), ["ticket"], "round {round}: due by {high}");
        let _ = machine.event(at(dropped + high), MachineEvent::Ticket(TicketOutcome::Ok));
        let _ = machine.event(at(dropped + high), MachineEvent::Connected);
        opened = dropped + high;
    }
}

#[test]
fn a_long_open_resets_the_backoff() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let _ = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Failed));
    let _ = machine.event(at(120), MachineEvent::Tick);
    let _ = machine.event(at(120), MachineEvent::Ticket(TicketOutcome::Ok));
    let _ = machine.event(at(120), MachineEvent::Connected);
    let outs = machine.event(at(120 + 500), MachineEvent::Closed(None));
    assert_eq!(tags(&outs), ["down"]);
    let outs = machine.event(at(120 + 500 + 79), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(120 + 500 + 121), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn a_short_open_keeps_the_backoff() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let _ = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Failed));
    let _ = machine.event(at(120), MachineEvent::Tick);
    let _ = machine.event(at(120), MachineEvent::Ticket(TicketOutcome::Ok));
    let _ = machine.event(at(120), MachineEvent::Connected);
    let outs = machine.event(at(120 + 499), MachineEvent::Closed(None));
    assert_eq!(tags(&outs), ["down"]);
    let outs = machine.event(at(120 + 499 + 159), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(120 + 499 + 241), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn ticket_refused_waits_without_spending_backoff() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let outs = machine.event(
        at(0),
        MachineEvent::Ticket(TicketOutcome::RefusedUntil(at(500))),
    );
    assert!(outs.is_empty());
    let outs = machine.event(at(499), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(500), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
    let _ = machine.event(at(500), MachineEvent::Ticket(TicketOutcome::Failed));
    let outs = machine.event(at(500 + 79), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(500 + 121), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn ticket_stopped_goes_off() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let outs = machine.event(
        at(0),
        MachineEvent::Ticket(TicketOutcome::Stopped(StopKind::Unauthorized)),
    );
    assert_eq!(tags(&outs), ["stopped:Unauthorized"]);
    let outs = machine.event(at(3_600_000), MachineEvent::Tick);
    assert!(outs.is_empty());
}

#[test]
fn ticket_failed_backs_off() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let outs = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Failed));
    assert!(outs.is_empty());
    let outs = machine.event(at(79), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(121), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn ticket_cancelled_goes_off_silently() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let outs = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Cancelled));
    assert!(outs.is_empty());
    let outs = machine.event(at(3_600_000), MachineEvent::Tick);
    assert!(outs.is_empty());
}

#[test]
fn cancel_during_connect_goes_off() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let _ = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok));
    let outs = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Cancelled));
    assert!(outs.is_empty());
    let outs = machine.event(at(3_600_000), MachineEvent::Tick);
    assert!(outs.is_empty());
}

#[test]
fn connect_failed_takes_a_new_ticket_under_backoff() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let _ = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok));
    let outs = machine.event(at(0), MachineEvent::ConnectFailed);
    assert!(outs.is_empty());
    let outs = machine.event(at(79), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(121), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn connect_unauthorized_sets_the_stop() {
    let mut machine = machine();
    let _ = machine.event(at(0), MachineEvent::Tick);
    let _ = machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok));
    let outs = machine.event(at(0), MachineEvent::ConnectUnauthorized);
    assert_eq!(tags(&outs), ["stop:Unauthorized", "stopped:Unauthorized"]);
    assert!(!machine.is_up());
    let outs = machine.event(at(3_600_000), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(3_600_000), MachineEvent::Focus);
    assert!(outs.is_empty());
}

#[test]
fn pings_go_on_schedule_and_reschedule() {
    let mut machine = open_machine();
    let outs = machine.event(at(99), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(200), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ping"]);
    let outs = machine.event(at(299), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(400), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["drop:Silent", "down"]);
}

#[test]
fn silence_past_the_grace_drops_the_socket() {
    let mut machine = open_machine();
    let outs = machine.event(at(400), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["drop:Silent", "down"]);
    assert!(!machine.is_up());
    let outs = machine.event(at(400), MachineEvent::Tick);
    assert!(outs.is_empty());
    let outs = machine.event(at(400 + 121), MachineEvent::Tick);
    assert_eq!(tags(&outs), ["ticket"]);
}

#[test]
fn every_frame_resets_the_silence_clock() {
    let mut machine = open_machine();
    for hop in 1..=5u64 {
        let outs = machine.event(at(hop * 300), MachineEvent::Tick);
        assert!(
            !tags(&outs).iter().any(|tag| tag.starts_with("drop")),
            "hop {hop}: a talking socket never drops"
        );
        let text = r#"{"t":"changed","vault":"b","cursor":"c9","by":"d"}"#;
        let outs = machine.event(at(hop * 300), MachineEvent::Message(text));
        assert_eq!(tags(&outs), ["moved:b"]);
        let outs = machine.event(at(hop * 300), MachineEvent::Other);
        assert!(outs.is_empty());
    }
    assert!(machine.is_up());
}

#[test]
fn focus_outside_replaced_does_nothing() {
    let mut down = machine();
    assert!(down.event(at(0), MachineEvent::Focus).is_empty());
    let mut open = open_machine();
    assert!(open.event(at(0), MachineEvent::Focus).is_empty());
    let mut off = open_machine();
    let _ = off.event(at(0), MachineEvent::Closed(Some(1003)));
    assert!(off.event(at(0), MachineEvent::Focus).is_empty());
}

#[test]
fn closes_outside_open_are_ignored() {
    let mut down = machine();
    assert!(
        down.event(at(0), MachineEvent::Closed(Some(4001)))
            .is_empty()
    );
    let mut replaced = open_machine();
    let _ = replaced.event(at(0), MachineEvent::Closed(Some(4002)));
    assert!(
        replaced
            .event(at(0), MachineEvent::Closed(Some(4001)))
            .is_empty()
    );
    let mut off = open_machine();
    let _ = off.event(at(0), MachineEvent::Closed(Some(1003)));
    assert!(
        off.event(at(0), MachineEvent::Closed(Some(4001)))
            .is_empty()
    );
}

#[test]
fn tickets_outside_ticket_wait_are_ignored() {
    let mut down = machine();
    assert!(
        down.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok))
            .is_empty()
    );
    let mut open = open_machine();
    let outs = open.event(
        at(0),
        MachineEvent::Ticket(TicketOutcome::Stopped(StopKind::Unauthorized)),
    );
    assert!(outs.is_empty());
    assert!(open.is_up());
}

#[test]
fn connects_outside_connect_wait_are_ignored() {
    let mut down = machine();
    assert!(down.event(at(0), MachineEvent::Connected).is_empty());
    assert!(!down.is_up());
    assert!(
        down.event(at(0), MachineEvent::ConnectUnauthorized)
            .is_empty()
    );
    let mut open = open_machine();
    assert!(open.event(at(0), MachineEvent::ConnectFailed).is_empty());
    assert!(open.is_up());
    assert!(
        open.event(at(0), MachineEvent::ConnectUnauthorized)
            .is_empty()
    );
    assert!(open.is_up());
}

#[test]
fn messages_outside_open_are_ignored() {
    let mut down = machine();
    let text = r#"{"t":"changed","vault":"b","cursor":"c9","by":"d"}"#;
    assert!(down.event(at(0), MachineEvent::Message(text)).is_empty());
    assert!(down.event(at(0), MachineEvent::Other).is_empty());
}

fn http_timeouts() -> crate::http::Timeouts {
    crate::http::Timeouts {
        connect: Duration::from_secs(2),
        first_byte_base: Duration::from_millis(300),
        first_byte_per_mb: Duration::ZERO,
        stall: Duration::from_millis(300),
        poll: Duration::from_millis(5),
    }
}

fn gov() -> SharedGovernor {
    SharedGovernor::with_policy(Policy::Hosted)
}

const TOKEN: &str = "ks1_live-test-token-00000000000000000000000000000000000000001";

fn ticket_stub(text: &str) -> Stub {
    let text = text.to_owned();
    Stub::start(move |seen| {
        if seen.method == "POST" && seen.path == "/v1/live/ticket" {
            Answer::json(200, &format!(r#"{{"ticket":"{text}"}}"#))
        } else {
            Answer::status(404)
        }
    })
}

fn live(ws: &WsStub, tickets: &Stub) -> (Live, SharedGovernor) {
    let http = Http::for_test(tickets.base(), http_timeouts());
    let gov = gov();
    let live = Live::for_test(
        http,
        gov.clone(),
        TOKEN.to_owned(),
        ws.url(),
        config(),
        7,
        at(0),
    );
    (live, gov)
}

#[test]
fn the_production_channel_uses_the_compiled_base() {
    let http = Http::new(http_timeouts());
    let live = Live::new(http, gov(), Zeroizing::new(TOKEN.to_owned()), 7, at(0));
    assert_eq!(
        live.base(),
        format!(
            "{}/v1/live",
            SYNC_BASE_URL.replacen("https://", "wss://", 1)
        )
    );
}

#[test]
#[should_panic(expected = "a test base is loopback ws")]
fn a_test_channel_is_plain_ws() {
    let tickets = ticket_stub("tk-1");
    let http = Http::for_test(tickets.base(), http_timeouts());
    let _ = Live::for_test(
        http,
        gov(),
        TOKEN.to_owned(),
        "wss://127.0.0.1:9",
        config(),
        7,
        at(0),
    );
}

#[test]
#[should_panic(expected = "a test base never leaves 127.0.0.1")]
fn a_test_channel_never_names_a_host() {
    let tickets = ticket_stub("tk-1");
    let http = Http::for_test(tickets.base(), http_timeouts());
    let _ = Live::for_test(
        http,
        gov(),
        TOKEN.to_owned(),
        "ws://sync.kalem.ink",
        config(),
        7,
        at(0),
    );
}

#[test]
fn io_connect_sends_the_ticket_as_a_subprotocol() {
    let tickets = ticket_stub("sealed-live-probe-1");
    let ws = WsStub::start(|mut script| script.park());
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up"]);
    assert!(live.is_up());
    assert_eq!(ws.connections(), 1);
    let handshakes = ws.handshakes();
    assert_eq!(handshakes.len(), 1);
    assert_eq!(handshakes[0].path, "/v1/live");
    assert_eq!(
        handshakes[0].header("Sec-WebSocket-Protocol"),
        Some("kalem-live.1, kt.sealed-live-probe-1")
    );
    let id = kalem_client(env!("CARGO_PKG_VERSION"), platform());
    assert_eq!(handshakes[0].header("Kalem-Client"), Some(id.as_str()));
    assert_eq!(handshakes[0].header("User-Agent"), Some(id.as_str()));
    assert!(ws.texts().is_empty());
}

#[test]
fn io_the_live_socket_has_keepalive_set() {
    let tickets = ticket_stub("tk-keepalive-1");
    let ws = WsStub::start(|mut script| script.park());
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up"]);
    assert!(live.is_up());
    let socket = live.socket.as_ref().expect("an open socket");
    let stream = match socket.get_ref() {
        tungstenite::stream::MaybeTlsStream::Plain(stream) => stream,
        _ => panic!("a loopback socket is plain"),
    };
    assert!(socket2::SockRef::from(stream).keepalive().unwrap());
}

#[test]
fn io_upgrade_carries_the_bearer_token() {
    let tickets = ticket_stub("tk-bearer-1");
    let ws = WsStub::start_authed(TOKEN, vec!["tk-bearer-1".to_owned()], |mut script| {
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up"]);
    assert!(live.is_up());
    let handshakes = ws.handshakes();
    assert_eq!(handshakes.len(), 1);
    let bearer = format!("Bearer {TOKEN}");
    assert_eq!(handshakes[0].header("Authorization"), Some(bearer.as_str()));
    assert_eq!(
        handshakes[0].header("Sec-WebSocket-Protocol"),
        Some("kalem-live.1, kt.tk-bearer-1")
    );
}

#[test]
fn io_hello_catch_up_moves_moved_vaults() {
    let tickets = ticket_stub("tk-hello-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{"a":"c1","b":"c3"}"#));
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    live.set_vault_cursor("a", "c1");
    live.set_vault_cursor("b", "c2");
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "moved:b", "account", "notices:r7"]);
}

#[test]
fn io_changed_starts_a_fetch() {
    let tickets = ticket_stub("tk-changed-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.send(r#"{"t":"changed","vault":"b","cursor":"c9","by":"d"}"#);
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7", "moved:b"]);
}

#[test]
fn io_account_message_adopts_pauses_through_the_governor() {
    let until = NOW + 60_000;
    let account = ACCOUNT.replacen(
        r#""paused":[]"#,
        &format!(r#""paused":[{{"scope":"writes","until":{until}}}]"#),
        1,
    );
    let tickets = ticket_stub("tk-account-1");
    let ws = WsStub::start(move |mut script| {
        script.send(&format!(
            r#"{{"t":"hello","vaults":{{}},"account":{account},"notices":"r7"}}"#
        ));
        script.park();
    });
    let (mut live, gov) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    let gov = gov.lock();
    assert!(!gov.admits(at(0), Lane::Writes));
    assert!(gov.admits(at(0), Lane::Reads));
}

#[test]
fn io_revoked_then_4001_stops_through_the_governor() {
    let tickets = ticket_stub("tk-revoked-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.send(r#"{"t":"revoked"}"#);
        script.close_and_drain(4001);
    });
    let (mut live, gov) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(
        atags(&actions),
        [
            "up",
            "account",
            "notices:r7",
            "down",
            "stopped:Unauthorized"
        ]
    );
    assert!(!live.is_up());
    assert_eq!(gov.lock().stopped(), Some(StopKind::Unauthorized));
    let actions = live.step(at(3_600_000));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
}

#[test]
fn io_close_4002_waits_then_refocuses() {
    use std::sync::atomic::AtomicU64;
    let tickets = ticket_stub("tk-4002-1");
    let seen = std::sync::Arc::new(AtomicU64::new(0));
    let ws = WsStub::start({
        let seen = std::sync::Arc::clone(&seen);
        move |mut script| {
            if seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                script.send(&hello(r#"{}"#));
                script.close_and_drain(4002);
            } else {
                script.send(&hello(r#"{}"#));
                script.park();
            }
        }
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert!(atags(&actions).contains(&"down".to_owned()));
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(599));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.note_focus(at(599));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert_eq!(ws.connections(), 2);
}

#[test]
fn io_close_1003_stays_off_until_restart() {
    let tickets = ticket_stub("tk-1003-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.close_and_drain(1003);
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(
        atags(&actions),
        ["up", "account", "notices:r7", "down", "off"]
    );
    let actions = live.step(at(3_600_000));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
}

#[test]
fn io_bye_deploy_reconnects_under_backoff() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let tickets = ticket_stub("tk-bye-1");
    let seen = std::sync::Arc::new(AtomicU64::new(0));
    let ws = WsStub::start({
        let seen = std::sync::Arc::clone(&seen);
        move |mut script| {
            script.send(&hello(r#"{}"#));
            if seen.fetch_add(1, Ordering::SeqCst) == 0 {
                script.send(r#"{"t":"bye","reason":"deploy"}"#);
                script.close_and_drain(1000);
            } else {
                script.park();
            }
        }
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert!(atags(&actions).contains(&"down".to_owned()));
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(79));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(121));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert_eq!(ws.connections(), 2);
}

#[test]
fn io_ticket_429_waits_out_the_backoff_through_the_door() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let calls = std::sync::Arc::new(AtomicU64::new(0));
    let tickets = Stub::start({
        let calls = std::sync::Arc::clone(&calls);
        move |seen| {
            if seen.method == "POST" && seen.path == "/v1/live/ticket" {
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Answer::json(429, r#"{"error":"rate"}"#).header("Retry-After", "1");
                }
                return Answer::json(200, r#"{"ticket":"tk-after-429"}"#);
            }
            Answer::status(404)
        }
    });
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let http = Http::for_test(tickets.base(), http_timeouts());
    http.set_tap();
    let probe = http.for_vault();
    let gov = gov();
    let mut live = Live::for_test(
        http,
        gov.clone(),
        TOKEN.to_owned(),
        ws.url(),
        config(),
        7,
        at(0),
    );
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(!gov.lock().admits_account(at(0), AccountCall::Token));
    let actions = live.step(at(1599));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 0);
    let actions = live.step(at(2400));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert_eq!(ws.connections(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    let tap = probe.take_tap();
    assert_eq!(tap.len(), 2);
    assert!(tap.iter().all(|t| t.path == "/v1/live/ticket"));
}

#[test]
fn io_ticket_429_budget_backs_off_and_never_stops() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let calls = std::sync::Arc::new(AtomicU64::new(0));
    let tickets = Stub::start({
        let calls = std::sync::Arc::clone(&calls);
        move |seen| {
            if seen.method == "POST" && seen.path == "/v1/live/ticket" {
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Answer::json(
                        429,
                        r#"{"error":"budget","scope":"reads","until":1799150400000}"#,
                    )
                    .header("Retry-After", "1");
                }
                return Answer::json(401, r#"{"error":"unauthorized"}"#);
            }
            Answer::status(404)
        }
    });
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let http = Http::for_test(tickets.base(), http_timeouts());
    let gov = gov();
    let mut live = Live::for_test(
        http,
        gov.clone(),
        TOKEN.to_owned(),
        ws.url(),
        config(),
        7,
        at(0),
    );
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(gov.lock().stopped(), None);
    assert!(!gov.lock().admits_account(at(0), AccountCall::Token));
    let actions = live.step(at(1599));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 0);
    let actions = live.step(at(2400));
    assert_eq!(atags(&actions), ["stopped:Unauthorized"]);
    assert_eq!(ws.connections(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(gov.lock().stopped(), Some(StopKind::Unauthorized));
    let actions = live.step(at(3_600_000));
    assert!(actions.is_empty());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(ws.connections(), 0);
}

#[test]
fn io_stalled_handshake_hits_the_connect_deadline() {
    use std::io::Read;
    let tickets = ticket_stub("tk-stall-1");
    let ws = WsStub::start_raw(|mut stream| {
        let mut head = [0u8; 4096];
        let _ = stream.read(&mut head);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut rest = [0u8; 1024];
        loop {
            match stream.read(&mut rest) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert!(!live.is_up());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(79));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(121));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 2);
}

#[test]
fn io_silent_socket_is_dropped_by_the_pong_deadline() {
    let tickets = ticket_stub("tk-silent-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    let actions = live.step(at(400));
    assert_eq!(atags(&actions), ["down"]);
    assert!(!live.is_up());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(400 + 121));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert_eq!(ws.connections(), 2);
}

#[test]
fn io_read_timeout_means_no_message_yet() {
    let tickets = ticket_stub("tk-quiet-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    for ms in [10, 20, 30] {
        let actions = live.step(at(ms));
        assert!(actions.is_empty());
    }
    assert!(live.is_up());
}

fn refuse_401(body: &'static str) -> WsStub {
    WsStub::start_raw(move |mut stream| {
        use std::io::{Read, Write};
        let mut head = [0u8; 4096];
        let _ = stream.read(&mut head);
        let answer = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(answer.as_bytes());
        let _ = stream.flush();
    })
}

#[test]
fn io_upgrade_401_takes_a_new_ticket() {
    let tickets = ticket_stub("tk-bad-then-good");
    let ws = refuse_401(r#"{"error":"ticket"}"#);
    let (mut live, gov) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(121));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 2);
    assert_eq!(gov.lock().stopped(), None);
    let seen = tickets.seen();
    let posts = seen
        .iter()
        .filter(|s| s.method == "POST" && s.path == "/v1/live/ticket")
        .count();
    assert_eq!(posts, 2);
}

#[test]
fn io_upgrade_401_with_no_body_takes_a_new_ticket() {
    let tickets = ticket_stub("tk-bodyless-1");
    let ws = refuse_401("");
    let (mut live, gov) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(121));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 2);
    assert_eq!(gov.lock().stopped(), None);
}

#[test]
fn io_upgrade_401_beside_ticket_sets_the_stop() {
    for body in [
        r#"{"error":"unauthorized"}"#,
        r#"{"error":"weird-future-code"}"#,
    ] {
        let tickets = ticket_stub("tk-dead-token-1");
        let ws = refuse_401(body);
        let (mut live, gov) = live(&ws, &tickets);
        let actions = live.step(at(0));
        assert_eq!(atags(&actions), ["stopped:Unauthorized"], "{body}");
        assert!(!live.is_up());
        assert_eq!(gov.lock().stopped(), Some(StopKind::Unauthorized));
        let actions = live.step(at(3_600_000));
        assert!(actions.is_empty(), "{body}");
        assert_eq!(ws.connections(), 1);
        let seen = tickets.seen();
        let posts = seen
            .iter()
            .filter(|s| s.method == "POST" && s.path == "/v1/live/ticket")
            .count();
        assert_eq!(posts, 1, "{body}");
    }
}

#[test]
fn staging_constructors_and_handshake_trace() {
    const CHILD: &str = "KALEM_TEST_STAGING_DOORS";
    let cases = tempfile::tempdir().unwrap();
    let valid = cases.path().join("valid");
    let bad = cases.path().join("bad");
    std::fs::write(&valid, "X-Test-Gate: planted-routing-value").unwrap();
    std::fs::write(&bad, "Host: invalid.example").unwrap();
    let child_test = format!(
        "{}::staging_constructor_child",
        module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest)
    );
    for (case, file) in [
        ("valid", valid),
        ("missing", cases.path().join("missing")),
        ("bad", bad),
    ] {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &child_test])
            .env(CHILD, case)
            .env(crate::staging_file::SECRET_VAR, file)
            .output()
            .expect("start isolated constructor test");
        assert!(
            child.status.success(),
            "isolated staging case failed: {case}"
        );
        assert!(String::from_utf8_lossy(&child.stdout).contains("1 passed"));
    }
}

#[test]
fn staging_constructor_child() {
    let Ok(case) = std::env::var("KALEM_TEST_STAGING_DOORS") else {
        return;
    };
    struct Collector(std::sync::Mutex<Vec<String>>);
    impl log::Log for Collector {
        fn enabled(&self, _: &log::Metadata<'_>) -> bool {
            true
        }
        fn log(&self, record: &log::Record<'_>) {
            self.0.lock().unwrap().push(record.args().to_string());
        }
        fn flush(&self) {}
    }
    static LOGS: Collector = Collector(std::sync::Mutex::new(Vec::new()));
    log::set_logger(&LOGS).unwrap();
    log::set_max_level(log::LevelFilter::Trace);
    log::debug!("collecting logger active");

    let stub = Stub::start(|_| Answer::json(200, "{}"));
    let ws = WsStub::start(|mut script| script.park());
    let mut http = Http::new(http_timeouts());
    http.point_at_loopback(stub.base());
    let request = kalem_sync_engine::hosted::Request::new(
        kalem_sync_engine::hosted::Method::Get,
        "/v1/meta".to_owned(),
    );
    let response = http.send(&request, Some(TOKEN));
    let mut live = Live::new(http, gov(), Zeroizing::new(TOKEN.to_owned()), 7, at(0));
    let dest = url::Url::parse(ws.url()).unwrap();
    live.host = dest.host_str().unwrap().to_owned();
    live.port = dest.port().unwrap();
    live.url = format!("{}{LIVE_PATH}", ws.url());
    let ticket_response = kalem_sync_engine::hosted::Response::new(
        200,
        Vec::new(),
        br#"{"ticket":"planted-live-ticket"}"#.to_vec(),
    );
    let ticket = kalem_sync_engine::hosted::account::parse_ticket(&ticket_response)
        .ok()
        .expect("planted ticket parses");
    let connected = live.connect(&ticket);

    if case == "valid" {
        assert!(response.is_ok() && connected.is_ok());
        assert_eq!(stub.seen().len(), 1);
        assert!(stub.seen()[0].header("X-Test-Gate") == Some("planted-routing-value"));
        let upgrades = ws.handshakes();
        assert_eq!(upgrades.len(), 1);
        assert!(upgrades[0].header("X-Test-Gate") == Some("planted-routing-value"));
        assert!(
            upgrades[0]
                .header("Authorization")
                .is_some_and(|v| v.ends_with(TOKEN))
        );
        assert!(
            upgrades[0]
                .header("Sec-WebSocket-Protocol")
                .is_some_and(|v| v.contains("planted-live-ticket"))
        );
    } else {
        assert!(response.is_err() && connected.is_err());
        assert!(stub.seen().is_empty(), "nothing reached the HTTP listener");
        assert_eq!(ws.connections(), 0, "nothing reached the upgrade listener");
    }
    let records = LOGS.0.lock().unwrap();
    assert!(
        records
            .iter()
            .any(|line| line == "collecting logger active")
    );
    assert!(
        records.iter().all(|line| {
            ![
                "x-test-gate",
                "planted-routing-value",
                TOKEN,
                "planted-live-ticket",
            ]
            .iter()
            .any(|secret| line.to_ascii_lowercase().contains(secret))
        }),
        "credentials must stay off the log"
    );
}

#[test]
fn io_abnormal_drop_reconnects_under_backoff() {
    let tickets = ticket_stub("tk-drop-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7", "down"]);
    let actions = live.step(at(79));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(121));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7", "down"]);
    assert_eq!(ws.connections(), 2);
}

#[test]
fn io_pings_reach_the_server() {
    let tickets = ticket_stub("tk-ping-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.next(Duration::from_secs(5));
        script.next(Duration::from_secs(1));
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert_eq!(ws.pings(), 0);
    let _ = live.step(at(200));
    assert_eq!(ws.pings(), 1);
    assert!(ws.texts().is_empty());
}

#[test]
fn io_broken_ping_counts_as_a_drop() {
    let tickets = ticket_stub("tk-pingdrop-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    if let tungstenite::stream::MaybeTlsStream::Plain(raw) =
        live.socket.as_mut().expect("open").get_mut()
    {
        raw.shutdown(std::net::Shutdown::Both)
            .expect("shutdown works");
    } else {
        panic!("the loopback socket is plain");
    }
    let actions = live.step(at(200));
    assert_eq!(atags(&actions), ["down"]);
    assert!(!live.is_up());
}

#[test]
fn io_live_is_up_tracks_the_channel() {
    let tickets = ticket_stub("tk-updown-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let (mut live, _) = live(&ws, &tickets);
    assert!(!live.is_up());
    let _ = live.step(at(0));
    assert!(live.is_up());
    let _ = live.step(at(400));
    assert!(!live.is_up());
}

#[test]
fn io_cancel_during_connect_goes_off() {
    use std::io::Read;
    let tickets = ticket_stub("tk-concancel-1");
    let http = Http::for_test(tickets.base(), http_timeouts());
    let flag = http.cancel_flag();
    let ws = WsStub::start_raw(move |mut stream| {
        let mut head = [0u8; 4096];
        let _ = stream.read(&mut head);
        flag.cancel();
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut rest = [0u8; 1024];
        loop {
            match stream.read(&mut rest) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
        }
    });
    let gov = gov();
    let mut live = Live::for_test(http, gov, TOKEN.to_owned(), ws.url(), config(), 7, at(0));
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(3_600_000));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
}

#[test]
fn io_cancelled_ticket_goes_off() {
    let tickets = ticket_stub("tk-cancel-1");
    let ws = WsStub::start(|mut script| script.park());
    let http = Http::for_test(tickets.base(), http_timeouts());
    let flag = http.cancel_flag();
    let gov = gov();
    let mut live = Live::for_test(
        http,
        gov.clone(),
        TOKEN.to_owned(),
        ws.url(),
        config(),
        7,
        at(0),
    );
    flag.cancel();
    let actions = live.step(at(0));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 0);
    assert!(tickets.seen().is_empty());
    let actions = live.step(at(3_600_000));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 0);
}

#[test]
fn io_a_long_op_with_live_pongs_does_not_reconnect() {
    use std::sync::{Arc, Mutex, mpsc};
    let tickets = ticket_stub("tk-longop-1");
    let (go_tx, go_rx) = mpsc::channel::<()>();
    let go_rx = Arc::new(Mutex::new(go_rx));
    let (sent_tx, sent_rx) = mpsc::channel::<()>();
    let ws = WsStub::start(move |mut script| {
        script.send(&hello(r#"{}"#));
        let wait = go_rx
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = wait.recv_timeout(Duration::from_secs(30));
        drop(wait);
        script.send_ping();
        let _ = sent_tx.send(());
        script.park();
    });
    let http = Http::for_test(tickets.base(), http_timeouts());
    let gov = gov();
    let mut live = Live::for_test(
        http,
        gov,
        TOKEN.to_owned(),
        ws.url(),
        Config::default(),
        7,
        at(0),
    );
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert!(live.is_up());
    go_tx.send(()).expect("the stub waits for the op");
    sent_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("the stub sent its ping during the op");
    let actions = live.step(at(200_000));
    assert!(actions.is_empty());
    assert!(live.is_up());
    assert_eq!(ws.connections(), 1);
    let seen = tickets.seen();
    let posts = seen
        .iter()
        .filter(|s| s.method == "POST" && s.path == "/v1/live/ticket")
        .count();
    assert_eq!(posts, 1);
}

#[test]
fn io_a_long_op_with_no_frames_still_drops_silent() {
    let tickets = ticket_stub("tk-longsilent-1");
    let ws = WsStub::start(|mut script| {
        script.send(&hello(r#"{}"#));
        script.park();
    });
    let http = Http::for_test(tickets.base(), http_timeouts());
    let gov = gov();
    let mut live = Live::for_test(
        http,
        gov,
        TOKEN.to_owned(),
        ws.url(),
        Config::default(),
        7,
        at(0),
    );
    let actions = live.step(at(0));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    let actions = live.step(at(200_000));
    assert_eq!(atags(&actions), ["down"]);
    assert!(!live.is_up());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(200_799));
    assert!(actions.is_empty());
    assert_eq!(ws.connections(), 1);
    let actions = live.step(at(201_201));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    assert_eq!(ws.connections(), 2);
}

#[test]
fn a_wedged_lookup_is_bounded_cancellable_and_never_doubled() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let started = Arc::new(AtomicUsize::new(0));
    let wedged = || {
        let started = Arc::clone(&started);
        move || {
            started.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(700));
            Ok(vec![std::net::SocketAddr::from(([127, 0, 0, 1], 9))])
        }
    };
    let flag = crate::http::CancelFlag::new();
    let mut pending = None;
    let start = Instant::now();
    let out = resolve_with(&mut pending, wedged(), Duration::from_millis(100), &flag);
    assert!(matches!(out, Err(ConnectFail::Timeout)), "past the bound");
    assert!(start.elapsed() < Duration::from_millis(500), "bounded");
    assert!(pending.is_some(), "the lookup stays out");
    let cancel = flag.clone();
    let setter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        cancel.cancel();
    });
    let start = Instant::now();
    let out = resolve_with(&mut pending, wedged(), Duration::from_secs(10), &flag);
    setter.join().unwrap();
    assert!(
        matches!(out, Err(ConnectFail::Cancelled)),
        "the flag ends it"
    );
    assert!(start.elapsed() < Duration::from_millis(500), "at once");
    let flag = crate::http::CancelFlag::new();
    let out = resolve_with(&mut pending, wedged(), Duration::from_secs(2), &flag);
    assert!(matches!(out.as_deref(), Ok([_])), "the late answer lands");
    assert_eq!(started.load(Ordering::SeqCst), 1, "one lookup in all");
    assert!(pending.is_none());
    let failed = resolve_with(
        &mut pending,
        || Err(std::io::Error::other("no such host")),
        Duration::from_secs(1),
        &flag,
    );
    assert!(matches!(failed, Err(ConnectFail::Network)));
    let local = resolve(&mut pending, "127.0.0.1", 9, Duration::from_secs(2), &flag);
    assert!(matches!(local.as_deref(), Ok([_, ..])));
}

#[test]
fn t_fix2_c2_live_socket_and_http_account_interleavings_both_orders() {
    use crate::worker::Govs;
    use kalem_sync_engine::model::WallMillis;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, mpsc};

    const ACC: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
    const WALL_BASE: u64 = 1_799_150_400_000;

    let elapsed_ms = Arc::new(AtomicU64::new(NOW + 10_000));
    let wall_ms = Arc::new(AtomicU64::new(WALL_BASE));
    let make_clock = |src: &Arc<AtomicU64>| -> crate::worker::Clock {
        let src = Arc::clone(src);
        Arc::new(move || Millis::from_u64(src.load(Ordering::SeqCst)))
    };
    let make_wall = |src: &Arc<AtomicU64>| -> crate::worker::WallClock {
        let src = Arc::clone(src);
        Arc::new(move || WallMillis::from_unix_ms(src.load(Ordering::SeqCst)))
    };

    let http_full = ACCOUNT
        .replace("\"state\":\"trial\"", "\"state\":\"read_only\"")
        .replace("\"bytes\":0", "\"bytes\":99000000")
        .replace("\"objectMax\":5066813", "\"objectMax\":5000000")
        .replace("\"deleteOn\":1794709600000", "\"deleteOn\":100");
    let ws_roomy = ACCOUNT
        .replace("\"state\":\"trial\"", "\"state\":\"active\"")
        .replace("\"objectMax\":5066813", "\"objectMax\":8000000")
        .replace("\"deleteOn\":1794709600000", "\"deleteOn\":200");
    let http_later = ACCOUNT
        .replace("\"bytes\":0", "\"bytes\":98000000")
        .replace("\"objectMax\":5066813", "\"objectMax\":4000000")
        .replace("\"deleteOn\":1794709600000", "\"deleteOn\":300");

    let http_stub = Stub::start({
        let http_full = http_full.clone();
        let http_later = http_later.clone();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        move |req| {
            if req.path == "/v1/live/ticket" {
                return Answer::json(200, r#"{"ticket":"tk-interleave-1"}"#);
            }
            if req.path == "/v1/account" {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                let body = if n == 0 { &http_full } else { &http_later };
                return Answer::json(200, body).header("Date", "Tue, 05 Jan 2027 12:00:10 GMT");
            }
            panic!("unexpected request {}", req.path);
        }
    });

    let (send_ws_tx, send_ws_rx) = mpsc::channel::<String>();
    let send_ws_rx = std::sync::Mutex::new(send_ws_rx);
    let ws = WsStub::start(move |mut script| {
        script.send(&hello(r#"{}"#));
        while let Ok(msg) = send_ws_rx.lock().unwrap().recv() {
            script.send(&msg);
        }
        script.park();
    });
    let send_ws_tx = send_ws_tx;

    let gov = SharedGovernor::with_policy(Policy::Hosted);
    let govs = Govs::default();
    govs.adopt(ACC, gov.clone());

    let pause_wall = Arc::new(std::sync::Mutex::new(
        None::<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
    ));
    let live_wall = {
        let pause_wall = pause_wall.clone();
        let wall = make_wall(&wall_ms);
        Arc::new(move || {
            let value = wall();
            let pause = pause_wall.lock().unwrap().take();
            if let Some((arrived, release)) = pause {
                arrived.send(()).unwrap();
                release.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            value
        })
    };
    let http_live = Http::for_test_with_clocks(
        http_stub.base(),
        http_timeouts(),
        make_clock(&elapsed_ms),
        live_wall,
    );
    let http = Http::for_test_with_clocks(
        http_stub.base(),
        http_timeouts(),
        make_clock(&elapsed_ms),
        make_wall(&wall_ms),
    );
    let mut cfg = config();
    cfg.read = Duration::from_millis(300);
    let mut live = Live::for_test(
        http_live,
        gov.clone(),
        TOKEN.to_owned(),
        ws.url(),
        cfg,
        7,
        at(10_000),
    );
    let actions = live.step(at(10_000));
    assert_eq!(atags(&actions), ["up", "account", "notices:r7"]);
    let live_handle = std::thread::spawn(move || {
        let actions = live.step(at(10_000));
        (live, actions)
    });
    std::thread::sleep(Duration::from_millis(50));

    elapsed_ms.store(NOW + 10_500, Ordering::SeqCst);
    gov.lock().set_stop(StopKind::ReadOnly);
    let (_v_http, s_http) =
        hosted::account_stamped(&http, &gov, at(10_500), TOKEN).expect("http account");
    assert_eq!(gov.lock().account_stamp(), Some(s_http));
    assert!(gov.lock().near_cap());
    assert_eq!(gov.lock().stopped(), Some(StopKind::ReadOnly));

    elapsed_ms.store(NOW + 11_000, Ordering::SeqCst);
    wall_ms.store(WALL_BASE + 3_600_000, Ordering::SeqCst);
    send_ws_tx
        .send(format!(r#"{{"t":"account","account":{ws_roomy}}}"#))
        .unwrap();

    let (mut live, actions) = live_handle.join().unwrap();
    let ws_acc = actions.into_iter().find_map(|a| match a {
        Action::Account(v, s) => Some((v, s)),
        _ => None,
    });
    let (_ws_view, ws_stamp) = ws_acc.expect("newer socket frame emitted Action::Account");
    assert_eq!(
        ws_stamp.at,
        at(11_000),
        "socket frame must be stamped at receipt (11_000), not pre-step (10_000)"
    );
    assert!(
        !gov.lock().near_cap(),
        "governor adopted newer socket frame (roomy)"
    );
    assert_eq!(
        gov.lock().stopped(),
        None,
        "governor cleared ReadOnly on newer Active socket frame"
    );
    assert_eq!(
        gov.lock().wall_sample().map(|s| s.wall),
        Some(WallMillis::from_unix_ms(WALL_BASE + 3_600_000)),
        "undated socket frame sampled the wall clock at receipt"
    );
    let (_, reg) = govs.view(ACC).unwrap();
    assert_eq!(reg.limits.object_max, 8_000_000);
    assert_eq!(reg.delete_on.as_u64(), 200);

    elapsed_ms.store(NOW + 20_000, Ordering::SeqCst);
    send_ws_tx
        .send(format!(r#"{{"t":"account","account":{ws_roomy}}}"#))
        .unwrap();
    let actions2 = live.step(at(20_000));
    let (_ws_view2, ws_stamp2) = actions2
        .into_iter()
        .find_map(|a| match a {
            Action::Account(v, s) => Some((v, s)),
            _ => None,
        })
        .expect("socket frame at 20_000");
    assert_eq!(ws_stamp2.at, at(20_000));

    elapsed_ms.store(NOW + 25_000, Ordering::SeqCst);
    let (_v_later, s_later) =
        hosted::account_stamped(&http, &gov, at(25_000), TOKEN).expect("http later");
    assert_eq!(gov.lock().account_stamp(), Some(s_later));
    let (_, reg2) = govs.view(ACC).unwrap();
    assert_eq!(reg2.limits.object_max, 4_000_000);
    assert_eq!(reg2.delete_on.as_u64(), 300);

    elapsed_ms.store(NOW + 22_000, Ordering::SeqCst);
    send_ws_tx
        .send(format!(r#"{{"t":"account","account":{ws_roomy}}}"#))
        .unwrap();
    let actions3 = live.step(at(22_000));
    assert!(
        !actions3.iter().any(|a| matches!(a, Action::Account(_, _))),
        "older socket frame dropped by governor must emit no Action::Account"
    );
    assert!(gov.lock().near_cap(), "governor kept t=25_000 near_cap");
    elapsed_ms.store(NOW + 27_000, Ordering::SeqCst);
    let (arrived, entered) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    *pause_wall.lock().unwrap() = Some((arrived, resume));
    send_ws_tx
        .send(format!(r#"{{"t":"account","account":{ws_roomy}}}"#))
        .unwrap();
    let step = std::thread::spawn(move || {
        let actions = live.step(at(27_000));
        (live, actions)
    });
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    let (_, later) = hosted::account_stamped(&http, &gov, at(27_000), TOKEN).expect("same-ms HTTP");
    release.send(()).unwrap();
    let (mut live, actions) = step.join().unwrap();
    assert!(!actions.iter().any(|a| matches!(a, Action::Account(_, _))));
    assert_eq!(gov.lock().account_stamp(), Some(later));
    elapsed_ms.store(NOW + 32_000, Ordering::SeqCst);
    let lobby = SharedGovernor::with_policy(kalem_sync_engine::gov::Policy::Hosted);
    let auth = hosted::AuthReceipt {
        receipt: lobby.receipts().account(|| at(32_000), true),
        server_now: None,
    };
    let (arrived, entered) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    *pause_wall.lock().unwrap() = Some((arrived, resume));
    send_ws_tx
        .send(format!(r#"{{"t":"account","account":{ws_roomy}}}"#))
        .unwrap();
    let step = std::thread::spawn(move || live.step(at(32_000)));
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    let candidate = kalem_sync_engine::hosted::account::account_from_text(&ws_roomy).unwrap();
    let installed = govs.authenticate(ACC, &lobby, at(32_000), &auth, &candidate, false);
    release.send(()).unwrap();
    assert!(
        !step
            .join()
            .unwrap()
            .iter()
            .any(|a| matches!(a, Action::Account(_, _))),
        "a frame blocked at handoff cannot publish with retired credentials"
    );
    assert_eq!(installed.lock().account_stamp(), Some(auth.receipt.stamp));
    drop(send_ws_tx);
}

#[test]
fn foreground_delay_holds_initial_dial_and_rapid_background_spends_no_socket() {
    let mut cfg = config();
    cfg.foreground_delay = Duration::from_secs(10);
    let mut machine = Machine::new(at(0), 7, cfg);
    assert!(tags(&machine.event(at(0), MachineEvent::Tick)).is_empty());
    assert!(tags(&machine.event(at(9_999), MachineEvent::Tick)).is_empty());
    assert!(tags(&machine.event(at(4_000), MachineEvent::Background)).is_empty());
    assert!(machine.is_paused());
    assert!(tags(&machine.event(at(20_000), MachineEvent::Tick)).is_empty());
    for i in 0..50u64 {
        let base = 20_000 + i * 10_000;
        assert!(tags(&machine.event(at(base), MachineEvent::Foreground)).is_empty());
        assert!(tags(&machine.event(at(base + 5_000), MachineEvent::Tick)).is_empty());
        assert!(tags(&machine.event(at(base + 6_000), MachineEvent::Background)).is_empty());
    }
    assert!(tags(&machine.event(at(600_000), MachineEvent::Foreground)).is_empty());
    assert!(tags(&machine.event(at(609_999), MachineEvent::Tick)).is_empty());
    assert_eq!(
        tags(&machine.event(at(610_000), MachineEvent::Tick)),
        ["ticket"]
    );
}

#[test]
fn background_closes_open_socket_and_foreground_waits_delay_before_reconnecting() {
    let mut cfg = config();
    cfg.foreground_delay = Duration::from_secs(10);
    let mut machine = Machine::new(at(0), 7, cfg);
    assert_eq!(
        tags(&machine.event(at(10_000), MachineEvent::Tick)),
        ["ticket"]
    );
    assert_eq!(
        tags(&machine.event(at(10_000), MachineEvent::Ticket(TicketOutcome::Ok))),
        ["connect"]
    );
    assert_eq!(
        tags(&machine.event(at(10_000), MachineEvent::Connected)),
        ["up"]
    );
    assert!(machine.is_up());
    assert_eq!(
        tags(&machine.event(at(15_000), MachineEvent::Background)),
        ["close", "down"]
    );
    assert!(!machine.is_up());
    assert!(machine.is_paused());
    assert!(tags(&machine.event(at(50_000), MachineEvent::Tick)).is_empty());
    assert!(tags(&machine.event(at(50_000), MachineEvent::Foreground)).is_empty());
    assert!(!machine.is_paused());
    assert!(tags(&machine.event(at(59_999), MachineEvent::Tick)).is_empty());
    assert_eq!(
        tags(&machine.event(at(60_000), MachineEvent::Tick)),
        ["ticket"]
    );
}

#[test]
fn background_during_connect_closes_late_socket() {
    let mut machine = machine();
    assert_eq!(tags(&machine.event(at(0), MachineEvent::Tick)), ["ticket"]);
    assert_eq!(
        tags(&machine.event(at(0), MachineEvent::Ticket(TicketOutcome::Ok))),
        ["connect"]
    );
    assert!(tags(&machine.event(at(5), MachineEvent::Background)).is_empty());
    assert!(machine.is_paused());
    assert_eq!(
        tags(&machine.event(at(10), MachineEvent::Connected)),
        ["close"]
    );
    assert!(!machine.is_up());
    assert!(machine.is_paused());
}

#[test]
fn live_channel_wraps_and_redacts_device_token() {
    let secret = "ks1_live_secret_token_do_not_expose";
    let ticket_secret = "kt_live_ticket_do_not_expose";
    let http = Http::for_test("http://127.0.0.1:9", http_timeouts());
    let live = Live::new(http, gov(), Zeroizing::new(secret.to_owned()), 7, at(0));
    let token: &Zeroizing<String> = &live.token;
    assert_eq!(token.as_str(), secret);
    assert!(!format!("{token:?}").contains(secret));

    let ticket_res = kalem_sync_engine::hosted::Response::new(
        200,
        Vec::new(),
        format!(r#"{{"ticket":"{ticket_secret}"}}"#).into_bytes(),
    );
    let ticket = kalem_sync_engine::hosted::account::parse_ticket(&ticket_res)
        .ok()
        .expect("ticket");
    let request = live
        .build_upgrade_request(&ticket)
        .expect("upgrade request builds");
    let auth = request
        .headers()
        .get("authorization")
        .expect("authorization header");
    assert!(auth.is_sensitive(), "authorization header is sensitive");
    assert_eq!(auth.as_bytes(), format!("Bearer {secret}").as_bytes());
    assert!(!format!("{auth:?}").contains(secret));
    let proto = request
        .headers()
        .get("sec-websocket-protocol")
        .expect("websocket protocol header");
    assert!(
        proto.is_sensitive(),
        "sec-websocket-protocol header is sensitive"
    );
    assert_eq!(
        proto.as_bytes(),
        format!("{LIVE_PROTOCOL}, {TICKET_PROTOCOL}{ticket_secret}").as_bytes()
    );
    assert!(!format!("{proto:?}").contains(ticket_secret));
}
