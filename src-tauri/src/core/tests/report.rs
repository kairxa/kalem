use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;

use serde_json::{Value, json};

use crate::core::report::{
    self, ReportDetails, ReportDraft, ReportFailure, ReportOs, ReportResult, ReportScreenshot,
};
use crate::core::update::Flavour;

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

fn det() -> ReportDetails {
    ReportDetails {
        version: "0.1.0-alpha.1".into(),
        edition: Flavour::Plain,
        os: ReportOs::Windows,
        os_version: "10.0.26100".into(),
        arch: "x86_64".into(),
        install_id: "1b4e28ba-2fa1-41d2-883f-0016d3cca427".into(),
        crash_log: None,
    }
}

fn draft(story: &str) -> ReportDraft {
    ReportDraft {
        story: story.into(),
        email: None,
        screenshot: None,
        no_ai: false,
        locale: "id".into(),
        window: Some("1440x900".into()),
        recent_errors: vec![],
        sync_states: None,
        crash_log: None,
    }
}

#[test]
fn the_install_id_is_made_once_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let a = report::install_id(dir.path());
    assert!(report::is_uuid(&a), "{a}");
    assert_eq!(a.as_bytes()[14], b'4', "version 4");
    assert_eq!(report::install_id(dir.path()), a);
    std::fs::write(dir.path().join("report.json"), "{not json").unwrap();
    let b = report::install_id(dir.path());
    assert!(report::is_uuid(&b));
    assert_ne!(a, b);
    assert_eq!(report::install_id(dir.path()), b);
    let d = report::details(dir.path(), "1.2.3", Flavour::Plain);
    assert_eq!(d.install_id, b);
    assert_eq!(d.version, "1.2.3");
    assert_eq!(d.edition, Flavour::Plain);
    assert_eq!(
        report::details(dir.path(), "1.2.3", Flavour::Ai).edition,
        Flavour::Ai
    );
    assert!(!d.os_version.is_empty() && !d.arch.is_empty());
}

#[test]
fn os_release_pretty_name() {
    assert_eq!(
        report::pretty_name("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\n").as_deref(),
        Some("Ubuntu 24.04.1 LTS")
    );
    assert_eq!(report::pretty_name("NAME=x\n"), None);
    assert_eq!(report::pretty_name("PRETTY_NAME=\"\"\n"), None);
}

#[test]
fn the_payload_is_the_servers_shape() {
    let mut d = draft("  The caret jumps after undo.  ");
    d.email = Some(" writer@example.com ".into());
    d.screenshot = Some(ReportScreenshot {
        media_type: "image/png".into(),
        data: format!("data:image/png;base64,{PNG}"),
    });
    d.no_ai = true;
    d.recent_errors = vec![
        "doc_write:io".into(),
        "doc_write:io".into(),
        "C:\\Users\\me\\novel.md".into(),
        "compile:busy".into(),
    ];
    let p = report::payload(&d, &det()).unwrap();
    assert_eq!(
        p,
        json!({
            "story": "The caret jumps after undo.",
            "email": "writer@example.com",
            "screenshot": { "type": "image/png", "data": PNG },
            "noAi": true,
            "details": {
                "version": "0.1.0-alpha.1", "edition": "plain", "os": "windows", "osVersion": "10.0.26100",
                "arch": "x86_64", "locale": "id", "installId": "1b4e28ba-2fa1-41d2-883f-0016d3cca427",
                "window": "1440x900", "recentErrors": ["doc_write:io", "compile:busy"]
            }
        })
    );
    let mut bare = draft("x");
    bare.window = None;
    let p = report::payload(&bare, &det()).unwrap();
    let keys: Vec<&str> = p.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["details", "story"]);
    assert!(p["details"].get("window").is_none() && p["details"].get("recentErrors").is_none());
}

#[test]
fn a_report_the_server_would_refuse_is_refused_here() {
    let bad = |f: &dyn Fn(&mut ReportDraft)| {
        let mut d = draft("a story");
        f(&mut d);
        report::payload(&d, &det()).unwrap_err().to_string()
    };
    assert!(bad(&|d| d.story = "   ".into()).contains("empty"));
    assert!(bad(&|d| d.story = "x".repeat(10_001)).contains("longer"));
    assert!(bad(&|d| d.email = Some("not an address".into())).contains("email"));
    assert!(
        bad(&|d| d.screenshot = Some(ReportScreenshot {
            media_type: "image/gif".into(),
            data: PNG.into()
        }))
        .contains("PNG")
    );
    assert!(
        bad(&|d| d.screenshot = Some(ReportScreenshot {
            media_type: "image/png".into(),
            data: "!!!".into()
        }))
        .contains("readable")
    );
    use base64::Engine;
    let big =
        base64::engine::general_purpose::STANDARD.encode(vec![0u8; report::SCREENSHOT_MAX + 1]);
    assert!(
        bad(&|d| d.screenshot = Some(ReportScreenshot {
            media_type: "image/png".into(),
            data: big.clone()
        }))
        .contains("2 MB")
    );
    let mut d = draft(&"é".repeat(10_000));
    d.email = Some(String::new());
    assert!(report::payload(&d, &det()).is_ok());
}

#[test]
fn answers_by_status() {
    assert_eq!(
        report::result_of(200, r#"{"ok":true,"id":"abc123"}"#),
        ReportResult::Sent {
            id: "abc123".into()
        }
    );
    assert_eq!(
        report::result_of(200, "nonsense"),
        ReportResult::Failed {
            failure: ReportFailure::Unavailable
        }
    );
    assert_eq!(
        report::result_of(429, ""),
        ReportResult::Failed {
            failure: ReportFailure::Rate
        }
    );
    for s in [400, 401, 413, 415] {
        assert_eq!(
            report::result_of(s, ""),
            ReportResult::Failed {
                failure: ReportFailure::Rejected
            },
            "{s}"
        );
    }
    for s in [500, 502, 503] {
        assert_eq!(
            report::result_of(s, ""),
            ReportResult::Failed {
                failure: ReportFailure::Unavailable
            },
            "{s}"
        );
    }
}

fn serve_once(status: u16, body: &'static str) -> (String, mpsc::Receiver<(Vec<String>, String)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://127.0.0.1:{}/v1/report",
        listener.local_addr().unwrap().port()
    );
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut headers = Vec::new();
        let mut len = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let line = line.trim_end().to_string();
            if line.is_empty() {
                break;
            }
            if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                len = v.trim().parse().unwrap();
            }
            headers.push(line);
        }
        let mut buf = vec![0u8; len];
        reader.read_exact(&mut buf).unwrap();
        tx.send((headers, String::from_utf8(buf).unwrap())).unwrap();
        let reply = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(reply.as_bytes()).unwrap();
    });
    (url, rx)
}

#[test]
fn send_posts_the_payload_with_the_key_and_reads_the_id() {
    let (url, rx) = serve_once(200, r#"{"ok":true,"id":"9337bce75a"}"#);
    let body = report::payload(&draft("It froze."), &det()).unwrap();
    assert_eq!(
        report::send(&url, &body, false),
        ReportResult::Sent {
            id: "9337bce75a".into()
        }
    );
    let (headers, got) = rx.recv().unwrap();
    assert!(headers[0].starts_with("POST /v1/report "), "{}", headers[0]);
    let has = |h: &str| headers.iter().any(|l| l.eq_ignore_ascii_case(h));
    assert!(has(&format!("x-kalem-report-key: {}", report::REPORT_KEY)));
    assert!(has("content-type: application/json"));
    assert_eq!(serde_json::from_str::<Value>(&got).unwrap(), body);
}

#[test]
fn send_maps_a_refusal_and_no_server() {
    let (url, _rx) = serve_once(429, r#"{"error":"rate"}"#);
    let body = report::payload(&draft("x"), &det()).unwrap();
    assert_eq!(
        report::send(&url, &body, false),
        ReportResult::Failed {
            failure: ReportFailure::Rate
        }
    );
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let gone = format!("http://127.0.0.1:{port}/v1/report");
    assert_eq!(
        report::send(&gone, &body, false),
        ReportResult::Failed {
            failure: ReportFailure::Offline
        }
    );
}

#[test]
fn the_endpoint_is_the_real_one_unless_a_debug_build_says_otherwise() {
    assert_eq!(report::REPORT_URL, "https://report.kalem.ink/v1/report");
    if std::env::var("KALEM_REPORT_URL").is_err() {
        assert_eq!(report::endpoint(), report::REPORT_URL);
    }
}

#[test]
fn sync_states_and_crash_log_are_sanitized_in_payload() {
    let mut d = draft("Sync stalled.");
    d.sync_states = Some(vec![
        "run:running".into(),
        "run:running".into(),
        "stage:idle".into(),
        "pause:offline".into(),
        "/home/writer/My Secret Novel/ch1.md".into(),
        "book:My Novel Title".into(),
        "keys:ok".into(),
    ]);
    d.crash_log = Some(
        "ts=1 version=0.1.0 at=src/lib.rs:10:1 kind=slice_bounds\ninjected prose Kapal Lentera/ch1.md\n"
            .into(),
    );
    let p = report::payload(&d, &det()).unwrap();
    assert_eq!(
        p["details"]["syncStates"],
        json!(["run:running", "stage:idle", "pause:offline", "keys:ok"])
    );
    assert_eq!(
        p["details"]["crashLog"],
        json!("ts=1 version=0.1.0 at=src/lib.rs:10:1 kind=slice_bounds")
    );
}

#[test]
fn crash_log_keeps_only_sanitized_location_and_static_category() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        report::details(dir.path(), "0.1.0", Flavour::Plain).crash_log,
        None
    );
    let loc =
        report::sanitize_panic_location("/home/alice/kalem/src-tauri/src/core/report.rs", 42, 7);
    assert_eq!(loc, "src-tauri/src/core/report.rs:42:7");
    let win_loc = report::sanitize_panic_location(
        r"C:\Users\alice\repo\crates\kalem-sync-engine\src\lib.rs",
        9,
        2,
    );
    assert_eq!(win_loc, "crates/kalem-sync-engine/src/lib.rs:9:2");
    assert_eq!(
        report::sanitize_panic_location("/home/alice/secret.rs", 3, 1),
        "<unknown>:3:1"
    );
    let slice_kind = report::classify_panic_payload(
        "byte index 5 is not a char boundary; it is inside 'é' of `Rain drummed on Mara's roof`",
    );
    assert_eq!(slice_kind, "slice_bounds");
    let path_kind = report::classify_panic_payload(
        "failed opening Kapal Lentera/scenes/x.md and C:/Users/alice/novel.md",
    );
    assert_eq!(path_kind, "other");
    let entry = report::format_crash_entry(1700000000, "0.1.0", &loc, slice_kind);
    report::append_crash_log(dir.path(), &entry);
    let loaded = report::details(dir.path(), "0.1.0", Flavour::Plain)
        .crash_log
        .expect("crash log present");
    assert_eq!(
        loaded,
        "ts=1700000000 version=0.1.0 at=src-tauri/src/core/report.rs:42:7 kind=slice_bounds"
    );
    assert!(!loaded.contains("alice") && !loaded.contains("Mara") && !loaded.contains("Lentera"));
    assert_eq!(
        report::sanitize_crash_log(
            "ts=1 version=0.1.0 at=<unknown>:0:0 kind=other\nts=2 version=0.1.0 at=src/a.rs:1:1 kind=custom_secret"
        ),
        Some("ts=1 version=0.1.0 at=<unknown>:0:0 kind=other".into())
    );
}
