use super::*;

#[test]
fn the_stub_serves_its_script_and_records_what_arrived() {
    let stub = Stub::start(|seen| {
        assert_eq!(seen.method, "POST");
        assert_eq!(seen.path, "/v1/echo?x=1");
        assert_eq!(seen.header("X-Thing"), Some("yes"));
        assert_eq!(seen.body, b"ping");
        Answer::json(201, r#"{"ok":true}"#).header("X-Mark", "m1")
    });
    let mut stream = std::net::TcpStream::connect(stub.base().strip_prefix("http://").unwrap())
        .expect("loopback connects");
    stream
        .write_all(b"POST /v1/echo?x=1 HTTP/1.1\r\nHost: x\r\nX-Thing: yes\r\nContent-Length: 4\r\n\r\nping")
        .expect("the request writes");
    let mut out = Vec::new();
    stream.read_to_end(&mut out).expect("the answer reads");
    let text = String::from_utf8(out).expect("the answer is text");
    assert!(text.starts_with("HTTP/1.1 201 Created\r\n"), "{text}");
    assert!(text.contains("X-Mark: m1\r\n"), "{text}");
    assert!(text.ends_with(r#"{"ok":true}"#), "{text}");
    let seen = stub.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/v1/echo?x=1");
    assert_eq!(seen[0].header("x-thing"), Some("yes"));
    assert_eq!(seen[0].body, b"ping");
}

#[test]
fn a_204_carries_no_content_length_and_an_empty_body() {
    let stub = Stub::start(|_| Answer::status(204));
    let mut stream = std::net::TcpStream::connect(stub.base().strip_prefix("http://").unwrap())
        .expect("loopback connects");
    stream
        .write_all(b"POST /v1/auth/sign-out HTTP/1.1\r\nHost: x\r\n\r\n")
        .expect("the request writes");
    let mut out = Vec::new();
    stream.read_to_end(&mut out).expect("the answer reads");
    let text = String::from_utf8(out).expect("the answer is text");
    assert!(text.starts_with("HTTP/1.1 204 No Content\r\n"), "{text}");
    assert!(!text.contains("Content-Length"), "{text}");
}

#[test]
fn the_ws_stub_answers_the_subprotocol_and_records_the_handshake() {
    let stub = WsStub::start(|mut script| {
        script.send(r#"{"t":"hello","vaults":{},"notices":"r1"}"#);
        script.close_and_drain(1000);
    });
    let url = format!("{}/v1/live", stub.url());
    let request = tungstenite::ClientRequestBuilder::new(url.parse().expect("the stub url parses"))
        .with_sub_protocol("kalem-live.1")
        .with_sub_protocol("kt.test-ticket")
        .with_header("X-Probe", "yes");
    let (mut ws, response) = tungstenite::connect(request).expect("the stub handshakes");
    assert_eq!(response.status(), 101);
    let message = ws.read().expect("the hello reads");
    assert_eq!(
        message,
        tungstenite::Message::text(r#"{"t":"hello","vaults":{},"notices":"r1"}"#)
    );
    drop(ws);
    assert_eq!(stub.connections(), 1);
    let handshakes = stub.handshakes();
    assert_eq!(handshakes.len(), 1);
    assert_eq!(handshakes[0].path, "/v1/live");
    assert_eq!(
        handshakes[0].header("Sec-WebSocket-Protocol"),
        Some("kalem-live.1, kt.test-ticket")
    );
    assert_eq!(handshakes[0].header("x-probe"), Some("yes"));
}

#[test]
fn the_ws_stub_records_client_texts_and_pings() {
    let stub = WsStub::start(|mut script| {
        script.next(Duration::from_secs(5));
        script.next(Duration::from_secs(5));
        script.close_and_drain(1000);
    });
    let url = format!("{}/v1/live", stub.url());
    let request = tungstenite::ClientRequestBuilder::new(url.parse().expect("the stub url parses"))
        .with_sub_protocol("kalem-live.1");
    let (mut ws, _) = tungstenite::connect(request).expect("the stub handshakes");
    ws.send(tungstenite::Message::text("ping"))
        .expect("the text writes");
    ws.send(tungstenite::Message::Ping(vec![1, 2, 3].into()))
        .expect("the ping writes");
    loop {
        match ws.read() {
            Ok(tungstenite::Message::Close(_)) | Err(_) => break,
            Ok(_) => {}
        }
    }
    drop(ws);
    assert_eq!(stub.texts(), vec!["ping".to_owned()]);
    assert_eq!(stub.pings(), 1);
}

fn assert_401(error: &tungstenite::Error, code: &str) {
    match error {
        tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), 401);
            assert_eq!(
                response.body().as_deref(),
                Some(format!(r#"{{"error":"{code}"}}"#).as_bytes())
            );
        }
        other => panic!("a 401 was expected, got {other:?}"),
    }
}

fn authed_request(
    url: &str,
    protocols: &[&str],
    bearer: Option<&str>,
) -> tungstenite::ClientRequestBuilder {
    let mut request =
        tungstenite::ClientRequestBuilder::new(url.parse().expect("the stub url parses"));
    for protocol in protocols {
        request = request.with_sub_protocol(*protocol);
    }
    if let Some(token) = bearer {
        request = request.with_header("Authorization", format!("Bearer {token}"));
    }
    request
}

#[test]
fn the_authed_stub_checks_the_bearer_before_the_ticket() {
    let stub = WsStub::start_authed("test-token", vec!["tk-live-1".to_owned()], |mut script| {
        script.send(r#"{"t":"hello","vaults":{},"notices":"r1"}"#);
        script.close_and_drain(1000);
    });
    let url = format!("{}/v1/live", stub.url());
    let protocols = ["kalem-live.1", "kt.tk-live-1"];
    let error =
        tungstenite::connect(authed_request(&url, &protocols, None)).expect_err("no bearer");
    assert_401(&error, "unauthorized");
    let error = tungstenite::connect(authed_request(&url, &protocols, Some("wrong")))
        .expect_err("a wrong bearer");
    assert_401(&error, "unauthorized");
    let (mut ws, response) =
        tungstenite::connect(authed_request(&url, &protocols, Some("test-token")))
            .expect("the bearer connects");
    assert_eq!(response.status(), 101);
    let message = ws.read().expect("the hello reads");
    assert_eq!(
        message,
        tungstenite::Message::text(r#"{"t":"hello","vaults":{},"notices":"r1"}"#)
    );
    drop(ws);
    assert_eq!(stub.connections(), 3);
    let handshakes = stub.handshakes();
    assert_eq!(handshakes.len(), 3);
    assert_eq!(
        handshakes[2].header("Authorization"),
        Some("Bearer test-token")
    );
}

#[test]
fn the_authed_stub_refuses_bad_and_other_account_tickets() {
    let stub = WsStub::start_authed("test-token", vec!["tk-live-1".to_owned()], |mut script| {
        script.park();
    });
    let url = format!("{}/v1/live", stub.url());
    for protocols in [
        vec!["kalem-live.1", "kt.nope"],
        vec!["kalem-live.1", "kt."],
        vec!["kalem-live.1"],
        vec!["kalem-live.1", "kt.tk-live-1", "kt.tk-live-1"],
        vec!["kalem-live.1", "kt.tk-other-account-9"],
    ] {
        let error = tungstenite::connect(authed_request(&url, &protocols, Some("test-token")))
            .expect_err("a bad ticket");
        assert_401(&error, "ticket");
    }
    assert_eq!(stub.connections(), 5);
}

#[test]
fn the_authed_stub_spends_each_ticket_once() {
    let stub = WsStub::start_authed("test-token", vec!["tk-once-1".to_owned()], |mut script| {
        script.close_and_drain(1000);
    });
    let url = format!("{}/v1/live", stub.url());
    let protocols = ["kalem-live.1", "kt.tk-once-1"];
    let (mut ws, response) =
        tungstenite::connect(authed_request(&url, &protocols, Some("test-token")))
            .expect("the first connect");
    assert_eq!(response.status(), 101);
    loop {
        match ws.read() {
            Ok(tungstenite::Message::Close(_)) | Err(_) => break,
            Ok(_) => {}
        }
    }
    drop(ws);
    let error = tungstenite::connect(authed_request(&url, &protocols, Some("test-token")))
        .expect_err("a spent ticket");
    assert_401(&error, "ticket");
    assert_eq!(stub.connections(), 2);
}

#[test]
fn the_authed_stub_refuses_a_ticket_in_the_url() {
    let stub = WsStub::start_authed("test-token", vec!["tk-url-1".to_owned()], |mut script| {
        script.park();
    });
    let url = format!("{}/v1/live?ticket=tk-url-1", stub.url());
    let protocols = ["kalem-live.1", "kt.tk-url-1"];
    let error = tungstenite::connect(authed_request(&url, &protocols, Some("test-token")))
        .expect_err("a ticket in the URL");
    assert_401(&error, "ticket");
    assert_eq!(stub.connections(), 1);
}

#[test]
fn a_truncated_answer_closes_after_its_prefix() {
    let stub = Stub::start(|_| {
        Answer::status(200)
            .header("ETag", "\"7\"")
            .body(b"0123456789".to_vec())
            .truncate_after(4)
    });
    let mut stream = std::net::TcpStream::connect(stub.base().strip_prefix("http://").unwrap())
        .expect("loopback connects");
    stream
        .write_all(b"GET /v1/vaults/v/o/f/k HTTP/1.1\r\nHost: x\r\n\r\n")
        .expect("the request writes");
    let mut out = Vec::new();
    stream.read_to_end(&mut out).expect("the answer reads");
    let text = String::from_utf8(out).expect("the answer is text");
    assert!(text.contains("Content-Length: 10\r\n"), "{text}");
    assert!(text.ends_with("0123"), "{text}");
}
