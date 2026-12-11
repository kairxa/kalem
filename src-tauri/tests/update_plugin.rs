use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kalem_lib::core::update::{self, TARGET, UpdateFailure};
use tauri_plugin_updater::UpdaterExt;

const F: &str = "tests/fixtures/update";

fn read(p: &str) -> Vec<u8> {
    std::fs::read(format!("{F}/{p}")).unwrap()
}

fn sig(p: &str) -> String {
    String::from_utf8(read(&format!("{p}.sig"))).unwrap()
}

#[derive(Clone)]
struct Answer {
    manifest: (u16, Vec<u8>),
    setup: (u16, Vec<u8>, Option<usize>),
}

fn serve(answer: Answer) -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let setups = Arc::new(AtomicUsize::new(0));
    let counter = setups.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, body, length) = if path.ends_with(".json") {
                (answer.manifest.0, answer.manifest.1.clone(), None)
            } else {
                counter.fetch_add(1, Ordering::SeqCst);
                answer.setup.clone()
            };
            let reason = match status {
                200 => "OK",
                204 => "No Content",
                404 => "Not Found",
                _ => "Error",
            };
            let len = length.unwrap_or(body.len());
            let _ = write!(
                s,
                "HTTP/1.1 {status} {reason}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
            );
            let _ = s.write_all(&body);
            let _ = s.flush();
        }
    });
    (port, setups)
}

fn manifest(version: &str, port: u16, name: &str, signature: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "version": version,
        "notes": "notes",
        "pub_date": "2026-10-27T00:00:00Z",
        "platforms": {
            TARGET: { "url": format!("http://127.0.0.1:{port}/alpha/{version}/{name}"), "signature": signature }
        }
    }))
    .unwrap()
}

fn app(port: u16) -> tauri::App<tauri::test::MockRuntime> {
    let mut ctx = tauri::test::mock_context(tauri::test::noop_assets());
    ctx.package_info_mut().version = "0.1.0-alpha.1".parse().unwrap();
    let pubkey = String::from_utf8(read("test.key.pub")).unwrap();
    ctx.config_mut().plugins.0.insert(
        "updater".into(),
        serde_json::json!({
            "pubkey": pubkey.trim(),
            "endpoints": [format!("http://127.0.0.1:{port}/alpha.json")],
            "requireSignedVersion": true,
            "dangerousInsecureTransportProtocol": true
        }),
    );
    tauri::test::mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(ctx)
        .unwrap()
}

fn run(answer: Answer) -> (Result<Option<Vec<u8>>, UpdateFailure>, usize) {
    let (port, setups) = serve(answer);
    let app = app(port);
    let out = tauri::async_runtime::block_on(async {
        let updater = app
            .handle()
            .updater_builder()
            .target(TARGET)
            .version_comparator(|cur, rel| update::is_newer(&cur, &rel.version))
            .no_proxy()
            .build()
            .map_err(|e| kalem_lib::update_source::failure_of(&e))?;
        let Some(found) = updater
            .check()
            .await
            .map_err(|e| kalem_lib::update_source::failure_of(&e))?
        else {
            return Ok(None);
        };
        let bytes = found
            .download(|_, _| {}, || {})
            .await
            .map_err(|e| kalem_lib::update_source::download_failure_of(&e))?;
        Ok(Some(bytes))
    });
    (out, setups.load(Ordering::SeqCst))
}

const A2: &str = "blobs/plain-a2/kalem_0.1.0-alpha.2_x64-setup.exe";
const A1: &str = "blobs/plain-a1/kalem_0.1.0-alpha.1_x64-setup.exe";
const NAME: &str = "kalem_0.1.0-alpha.2_x64-setup.exe";

fn case(
    version: &str,
    signature: String,
    setup: (u16, Vec<u8>, Option<usize>),
) -> (Result<Option<Vec<u8>>, UpdateFailure>, usize) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let answer = Answer {
        manifest: (200, manifest(version, port, NAME, &signature)),
        setup,
    };
    run_on(listener, port, answer)
}

fn run_on(
    listener: TcpListener,
    port: u16,
    answer: Answer,
) -> (Result<Option<Vec<u8>>, UpdateFailure>, usize) {
    let setups = Arc::new(AtomicUsize::new(0));
    let counter = setups.clone();
    let ans = answer.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, body, length) = if path.ends_with(".json") {
                (ans.manifest.0, ans.manifest.1.clone(), None)
            } else {
                counter.fetch_add(1, Ordering::SeqCst);
                ans.setup.clone()
            };
            let len = length.unwrap_or(body.len());
            let _ = write!(
                s,
                "HTTP/1.1 {status} X\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
            );
            let _ = s.write_all(&body);
            let _ = s.flush();
        }
    });
    let app = app(port);
    let out = tauri::async_runtime::block_on(async {
        let updater = app
            .handle()
            .updater_builder()
            .target(TARGET)
            .version_comparator(|cur, rel| update::is_newer(&cur, &rel.version))
            .no_proxy()
            .build()
            .map_err(|e| kalem_lib::update_source::failure_of(&e))?;
        let Some(found) = updater
            .check()
            .await
            .map_err(|e| kalem_lib::update_source::failure_of(&e))?
        else {
            return Ok(None);
        };
        let bytes = found
            .download(|_, _| {}, || {})
            .await
            .map_err(|e| kalem_lib::update_source::download_failure_of(&e))?;
        Ok(Some(bytes))
    });
    (out, setups.load(Ordering::SeqCst))
}

#[test]
fn a_valid_signed_update_is_ready_with_its_bytes() {
    let (out, _) = case("0.1.0-alpha.2", sig(A2), (200, read(A2), None));
    assert_eq!(out, Ok(Some(read(A2))));
}

#[test]
fn a_flipped_byte_is_a_bad_signature() {
    let mut bytes = read(A2);
    bytes[100] ^= 1;
    let (out, _) = case("0.1.0-alpha.2", sig(A2), (200, bytes, None));
    assert_eq!(out, Err(UpdateFailure::BadSignature));
}

#[test]
fn an_empty_or_garbage_signature_is_a_bad_signature() {
    for s in ["", "bm90IGEgc2lnbmF0dXJl", "!!!"] {
        let (out, _) = case("0.1.0-alpha.2", s.into(), (200, read(A2), None));
        assert_eq!(out, Err(UpdateFailure::BadSignature), "{s:?}");
    }
}

#[test]
fn another_keys_signature_is_a_bad_signature() {
    let foreign = "blobs/foreign-a2/kalem_0.1.0-alpha.2_x64-setup.exe";
    let (out, _) = case("0.1.0-alpha.2", sig(foreign), (200, read(foreign), None));
    assert_eq!(out, Err(UpdateFailure::BadSignature));
}

#[test]
fn a_replay_of_an_older_signed_release_is_a_bad_signature() {
    let (out, _) = case("0.1.0-alpha.2", sig(A1), (200, read(A1), None));
    assert_eq!(out, Err(UpdateFailure::BadSignature));
}

#[test]
fn a_signature_without_a_version_is_a_bad_signature() {
    let nover = "blobs/nover-a2/kalem_0.1.0-alpha.2_x64-setup.exe";
    let (out, _) = case("0.1.0-alpha.2", sig(nover), (200, read(nover), None));
    assert_eq!(out, Err(UpdateFailure::BadSignature));
}

#[test]
fn a_garbage_version_is_a_bad_manifest() {
    let (out, setups) = case("banana", sig(A2), (200, read(A2), None));
    assert_eq!(out, Err(UpdateFailure::BadManifest));
    assert_eq!(setups, 0);
}

#[test]
fn a_v_prefixed_manifest_version_is_pinned_as_observed() {
    let (out, setups) = case("v0.1.0-alpha.2", sig(A2), (200, read(A2), None));
    assert_eq!(out.map(|b| b.map(|b| b == read(A2))), Ok(Some(true)));
    assert_eq!(setups, 1);
}

#[test]
fn the_same_version_or_204_is_no_update() {
    let (out, setups) = case("0.1.0-alpha.1", sig(A1), (200, read(A1), None));
    assert_eq!(out, Ok(None));
    assert_eq!(setups, 0);
    let (out, _) = run(Answer {
        manifest: (204, Vec::new()),
        setup: (200, Vec::new(), None),
    });
    assert_eq!(out, Ok(None));
}

#[test]
fn a_404_or_500_is_the_server() {
    for status in [404, 500] {
        let (out, _) = run(Answer {
            manifest: (status, b"nope".to_vec()),
            setup: (200, Vec::new(), None),
        });
        assert_eq!(out, Err(UpdateFailure::Server), "{status}");
    }
}

#[test]
fn a_refused_connection_is_offline() {
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);
    let app = app(port);
    let out = tauri::async_runtime::block_on(async {
        let updater = app
            .handle()
            .updater_builder()
            .target(TARGET)
            .no_proxy()
            .build()
            .unwrap();
        updater
            .check()
            .await
            .map(|_| ())
            .map_err(|e| kalem_lib::update_source::failure_of(&e))
    });
    assert_eq!(out, Err(UpdateFailure::Offline));
}

#[test]
fn a_non_json_manifest_or_no_entry_for_the_target_is_a_bad_manifest() {
    let (out, _) = run(Answer {
        manifest: (200, b"<html>not json</html>".to_vec()),
        setup: (200, Vec::new(), None),
    });
    assert_eq!(out, Err(UpdateFailure::BadManifest));
    let other = serde_json::to_vec(&serde_json::json!({
        "version": "0.1.0-alpha.2",
        "platforms": { "darwin-aarch64": { "url": "http://127.0.0.1:9/x", "signature": "x" } }
    }))
    .unwrap();
    let (out, _) = run(Answer {
        manifest: (200, other),
        setup: (200, Vec::new(), None),
    });
    assert_eq!(out, Err(UpdateFailure::BadManifest));
}

#[test]
fn a_body_shorter_than_its_content_length_is_a_broken_download() {
    let bytes = read(A2);
    let full = bytes.len();
    let (out, _) = case(
        "0.1.0-alpha.2",
        sig(A2),
        (200, bytes[..full / 2].to_vec(), Some(full)),
    );
    assert_eq!(
        out,
        Err(UpdateFailure::Download),
        "never the signature warning"
    );
}

use std::net::TcpStream;
use std::time::{Duration, Instant};

use kalem_lib::core::update::{Engine, Flavour, UpdateState, UpdateStatus};
use kalem_lib::update_source::PluginSource;

static ADAPTER: std::sync::Mutex<()> = std::sync::Mutex::new(());

type Setup = Arc<dyn Fn(&mut TcpStream) + Send + Sync>;

fn plain_setup(body: Vec<u8>, length: Option<usize>) -> Setup {
    Arc::new(move |s| {
        let len = length.unwrap_or(body.len());
        let _ = write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"
        );
        let _ = s.write_all(&body);
        let _ = s.flush();
    })
}

fn through_adapter(setup: Setup, read_timeout: Duration) -> (UpdateStatus, usize, Duration) {
    let _turn = ADAPTER.lock().unwrap_or_else(|p| p.into_inner());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let setups = Arc::new(AtomicUsize::new(0));
    let counter = setups.clone();
    let offer = manifest("0.1.0-alpha.2", port, NAME, &sig(A2));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            if path.ends_with(".json") {
                plain_setup(offer.clone(), None)(&mut s);
            } else {
                counter.fetch_add(1, Ordering::SeqCst);
                let setup = setup.clone();
                std::thread::spawn(move || setup(&mut s));
            }
        }
    });
    let app = app(port);
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        Arc::new(kalem_lib::core::fs::StdFs),
        dir.path().to_path_buf(),
        "0.1.0-alpha.1".parse().unwrap(),
        Flavour::Plain,
        None,
        Box::new(chrono::Utc::now),
        Box::new(|_| {}),
    );
    let mut source = PluginSource::new(app.handle().clone());
    source.read_timeout = read_timeout;
    source.no_proxy = true;
    let source: Arc<dyn update::Source> = Arc::new(source);
    let start = Instant::now();
    engine.check(source, true);
    let end = start + Duration::from_secs(150);
    while Instant::now() < end {
        let s = engine.status();
        if !matches!(s.state, UpdateState::Downloading | UpdateState::Checking) {
            return (s, setups.load(Ordering::SeqCst), start.elapsed());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("the adapter never settled: {:?}", engine.status());
}

const READ: Duration = kalem_lib::update_source::READ_TIMEOUT;

#[test]
fn the_adapter_makes_a_valid_update_ready_with_its_notes() {
    let (s, setups, _) = through_adapter(plain_setup(read(A2), None), READ);
    assert_eq!(s.state, UpdateState::Ready, "{s:?}");
    assert_eq!(s.offer.unwrap().notes.as_deref(), Some("notes"));
    assert_eq!(setups, 1);
}

#[test]
fn the_adapter_reports_a_short_body_as_a_broken_download() {
    let full = read(A2);
    let (s, _, _) = through_adapter(
        plain_setup(full[..full.len() / 2].to_vec(), Some(full.len())),
        READ,
    );
    assert_eq!(
        (s.state, s.failure),
        (UpdateState::Failed, Some(UpdateFailure::Download))
    );
}

#[test]
fn the_adapter_refuses_a_tampered_setup() {
    let mut bytes = read(A2);
    bytes[10] ^= 1;
    let (s, _, _) = through_adapter(plain_setup(bytes, None), READ);
    assert_eq!(s.failure, Some(UpdateFailure::BadSignature));
}

#[test]
fn the_adapter_sends_minimal_manifest_headers_with_no_version_or_id() {
    let _turn = ADAPTER.lock().unwrap_or_else(|p| p.into_inner());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let captured = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = captured.clone();
    let offer = manifest("0.1.0-alpha.2", port, NAME, &sig(A2));
    let setup_bytes = read(A2);
    std::thread::spawn(move || {
        for stream in listener.incoming().take(2) {
            let Ok(mut s) = stream else { continue };
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = head.split_whitespace().nth(1).unwrap_or("/").to_string();
            sink.lock().unwrap().push(head);
            if path.ends_with(".json") {
                plain_setup(offer.clone(), None)(&mut s);
            } else {
                plain_setup(setup_bytes.clone(), None)(&mut s);
            }
        }
    });
    let app = app(port);
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(
        Arc::new(kalem_lib::core::fs::StdFs),
        dir.path().to_path_buf(),
        "0.1.0-alpha.1".parse().unwrap(),
        Flavour::Plain,
        None,
        Box::new(chrono::Utc::now),
        Box::new(|_| {}),
    );
    let mut source = PluginSource::new(app.handle().clone());
    source.no_proxy = true;
    engine.check(Arc::new(source), true);
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        let s = engine.status();
        if !matches!(s.state, UpdateState::Downloading | UpdateState::Checking) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        engine.status().state,
        UpdateState::Ready,
        "{:?}",
        engine.status()
    );
    let requests = captured.lock().unwrap().clone();
    assert_eq!(requests.len(), 2, "manifest check + setup download");
    let assert_minimal_headers = |req: &str, expected_first_line: &str| {
        let mut lines = req.split("\r\n");
        let first_line = lines.next().unwrap_or("");
        assert_eq!(first_line, expected_first_line);
        let mut saw_user_agent = false;
        let allowed = [
            "host",
            "user-agent",
            "accept",
            "accept-encoding",
            "connection",
        ];
        for line in lines {
            if line.is_empty() {
                break;
            }
            let (name, value) = line
                .split_once(':')
                .unwrap_or_else(|| panic!("malformed header line: {line}"));
            let lower_name = name.trim().to_ascii_lowercase();
            let trimmed_value = value.trim();
            assert!(
                allowed.contains(&lower_name.as_str()),
                "unexpected header {lower_name:?} in request: {req}"
            );
            if lower_name == "user-agent" {
                assert_eq!(trimmed_value, update::USER_AGENT);
                saw_user_agent = true;
            }
            assert!(
                !trimmed_value.to_ascii_lowercase().contains("0.1.0-alpha.1"),
                "header leaked running version: {line}"
            );
        }
        assert!(saw_user_agent, "request missing user-agent header: {req}");
    };
    assert_minimal_headers(&requests[0], "GET /alpha.json HTTP/1.1");
    assert_minimal_headers(
        &requests[1],
        &format!("GET /alpha/0.1.0-alpha.2/{NAME} HTTP/1.1"),
    );
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn the_adapter_stops_at_a_content_length_over_64_mib_without_reading_the_body() {
    let (s, _, took) = through_adapter(
        Arc::new(|s: &mut TcpStream| {
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                65 * 1024 * 1024
            );
            let _ = s.write_all(&[0u8; 1024]);
            let _ = s.flush();
            std::thread::sleep(Duration::from_secs(30));
        }),
        READ,
    );
    assert_eq!(
        (s.state, s.failure),
        (UpdateState::Failed, Some(UpdateFailure::Download))
    );
    assert!(
        took < Duration::from_secs(10),
        "stopped after {took:?}, not at the first chunk"
    );
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn the_adapter_aborts_an_endless_body_at_64_mib() {
    let sent = Arc::new(AtomicUsize::new(0));
    let counted = sent.clone();
    let (s, _, _) = through_adapter(
        Arc::new(move |s: &mut TcpStream| {
            let _ = write!(s, "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
            let chunk = vec![0u8; 64 * 1024];
            while s.write_all(&chunk).is_ok() {
                if counted.fetch_add(chunk.len(), Ordering::SeqCst) > 200 * 1024 * 1024 {
                    break;
                }
            }
        }),
        READ,
    );
    assert_eq!(
        (s.state, s.failure),
        (UpdateState::Failed, Some(UpdateFailure::Download))
    );
    let total = sent.load(Ordering::SeqCst);
    assert!(total < 100 * 1024 * 1024, "the client read {total} bytes");
}

#[test]
#[ignore = "timing: scripts/check-m1.sh runs it alone (cargo test -- --ignored --test-threads=1)"]
fn the_adapter_gives_up_on_a_stalled_download_as_offline() {
    let full = read(A2);
    let (s, _, took) = through_adapter(
        Arc::new(move |s: &mut TcpStream| {
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
                full.len()
            );
            let _ = s.write_all(&full[..full.len() / 2]);
            let _ = s.flush();
            std::thread::sleep(Duration::from_secs(20));
        }),
        Duration::from_secs(2),
    );
    assert_eq!(s.state, UpdateState::Failed);
    assert!(
        matches!(
            s.failure,
            Some(UpdateFailure::Offline | UpdateFailure::Download)
        ),
        "{:?}",
        s.failure
    );
    assert!(took < Duration::from_secs(12), "gave up after {took:?}");
}
