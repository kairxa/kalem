use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use kalem_publish_client::errors::PublishApiError;
use kalem_publish_client::wire::{
    CreateSiteRequest, ManifestNodeUpsert, PublishPreflightOps, PublishPreflightRequest,
    ReadingOptions, ReleaseMode, ScopeKind, SiteMetadata, canonical_json,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use zeroize::Zeroizing;

use super::auth;
use super::config::{self, PublishYamlBlock};
use super::engine::{
    create_site_and_publish, ensure_contract_012, new_client_release_id, refresh_snapshot,
    run_publish, run_rollback,
};
use super::http::PublishHttp;
use super::state::{self, PendingPublishJournal};
use crate::browser::check_studio_handoff;
use kalem_core::model::{MetaPatch, NodeKind};
use kalem_core::project::Project;
use kalem_core::publish_model::{
    PublishAuthMode, PublishCreateSiteInput, PublishRollbackOutcome, PublishRunInput,
    PublishRunOutcome,
};
use kalem_net::secret_store::MemorySecrets;

fn resolve_kalem_publish_dir() -> PathBuf {
    if let Ok(env_dir) = std::env::var("KALEM_PUBLISH_DIR") {
        let p = PathBuf::from(env_dir);
        if p.join("fake/cli.ts").is_file() {
            return p;
        }
    }
    if let Ok(out) = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        && out.status.success()
    {
        let common = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if let Some(repo) = common.parent()
            && let Some(parent) = repo.parent()
        {
            let candidate = parent.join("kalem-publish");
            if candidate.join("fake/cli.ts").is_file() {
                return candidate;
            }
        }
    }
    kalem_core::workspace_root()
        .parent()
        .map(|p| p.join("kalem-publish"))
        .unwrap_or_else(|| PathBuf::from("../kalem-publish"))
}

struct FakePublishServer {
    child: Child,
    base_url: String,
    token: Zeroizing<String>,
    _token_dir: TempDir,
}

impl FakePublishServer {
    fn start() -> Self {
        let sibling = resolve_kalem_publish_dir();
        assert!(
            sibling.join("fake/cli.ts").is_file(),
            "kalem-publish fake/cli.ts not found at {}",
            sibling.display()
        );
        let token_dir = tempfile::tempdir().expect("tempdir");
        let token_file = token_dir.path().join("fake-token");
        let mut child = Command::new("bun")
            .arg("fake/cli.ts")
            .current_dir(&sibling)
            .env("KALEM_PUBLISH_FAKE_PORT", "0")
            .env("KALEM_PUBLISH_FAKE_TOKEN_FILE", &token_file)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn bun fake/cli.ts");
        let stdout = child.stdout.take().expect("stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).expect("read startup json");
        let parsed: Value = serde_json::from_str(line.trim()).expect("parse startup json");
        let base_url = parsed["url"]
            .as_str()
            .expect("startup url")
            .trim_end_matches('/')
            .to_string();
        let raw_token = std::fs::read_to_string(&token_file)
            .expect("read token file")
            .trim()
            .to_string();
        let srv = Self {
            child,
            base_url,
            token: Zeroizing::new(raw_token),
            _token_dir: token_dir,
        };
        let (policy_status, _) = srv.post_json(
            "/__fake/client-policy",
            &json!({ "minClient": "0.1.0-alpha.0" }),
            None,
        );
        assert_eq!(policy_status, 200);
        srv
    }

    fn http(&self) -> PublishHttp {
        PublishHttp::new(self.base_url.clone())
    }

    fn post_json(&self, path: &str, body: &Value, bearer: Option<&str>) -> (u16, Value) {
        let client = reqwest::blocking::Client::new();
        let mut req = client
            .post(format!("{}{}", self.base_url, path))
            .header("Content-Type", "application/json")
            .body(serde_json::to_vec(body).expect("encode json"));
        if let Some(tok) = bearer {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        let res = req.send().expect("post_json");
        let status = res.status().as_u16();
        let bytes = res.bytes().unwrap_or_default();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }
}

impl Drop for FakePublishServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn make_test_project(chapters: &[(&str, &str)]) -> (TempDir, Project, Vec<String>) {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("book");
    let mut project = Project::create(&root, "Wire Test Novel").expect("create project");
    let ms_id = project.binder_tree().expect("binder").manuscript.id.clone();
    let mut ids = Vec::new();
    for (title, body) in chapters {
        let node = project
            .node_create(&ms_id, NodeKind::Doc, title, None, None)
            .expect("create chapter");
        let doc = project.doc_read(&node.id).expect("read doc");
        project
            .doc_write(&node.id, body, &doc.hash)
            .expect("write doc");
        project
            .doc_set_meta(
                &node.id,
                &MetaPatch {
                    status: Some(Some("done".to_string())),
                    compile: Some(Some(true)),
                    ..Default::default()
                },
            )
            .expect("set meta");
        ids.push(node.id);
    }
    (dir, project, ids)
}

fn create_input(slug: &str, chapter_ids: Vec<String>) -> PublishCreateSiteInput {
    PublishCreateSiteInput {
        slug: slug.to_string(),
        title: "Wire Test Novel".to_string(),
        subtitle: None,
        author: "Kairxa".to_string(),
        lang: "en".to_string(),
        kind: "serial".to_string(),
        blurb: Some("A wire test book.".to_string()),
        status: Some("ongoing".to_string()),
        tags: vec!["fantasy".to_string()],
        support_links: Vec::new(),
        cover_path: None,
        chapter_ids,
    }
}

fn spawn_single_response_http(responses: Vec<(u16, String, String)>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind stub");
    let addr = listener.local_addr().expect("local addr");
    let count = Arc::new(AtomicUsize::new(0));
    let count_clone = Arc::clone(&count);
    std::thread::spawn(move || {
        for (status, extra_headers, body) in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            count_clone.fetch_add(1, Ordering::SeqCst);
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let status_text = match status {
                200 => "OK",
                409 => "Conflict",
                _ => "Error",
            };
            let resp = format!(
                "HTTP/1.1 {status} {status_text}\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    (format!("http://{}", addr), count)
}

fn stub_meta_json(contract: &str) -> String {
    let plan = json!({
        "maxSites": 10,
        "maxStorageBytes": 100_000_000u64,
        "maxHeldBytes": 20_000_000u64,
        "maxHtmlBytes": 2_000_000u64,
        "maxAssetBytes": 5_000_000u64,
        "maxNodesPerSite": 5000,
        "maxAssetsPerSite": 500,
        "maxPagesPerChapter": 200,
        "maxPageBytes": 2_000_000u64,
        "maxExtraPages": 20,
        "maxCommitsPerDay": 200,
        "maxPreflightsPerDay": 400,
        "maxBlobPutsPerDay": 1000,
        "maxCustomDomainsPerSite": 2
    });
    json!({
        "api": 1,
        "contract": contract,
        "minClient": "0.1.0-alpha.0",
        "limits": {
            "free": plan,
            "paid": plan
        }
    })
    .to_string()
}

#[test]
fn contract_012_refusal_blocks_older_server() {
    let (base_url, _hits) =
        spawn_single_response_http(vec![(200, String::new(), stub_meta_json("0.11"))]);
    let http = PublishHttp::new(base_url);
    let err = ensure_contract_012(&http).expect_err("must reject 0.11");
    assert!(matches!(
        err,
        PublishApiError::ContractMismatch { ref server_contract } if server_contract == "0.11"
    ));
}

#[test]
fn auth_exchange_and_fail_closed_offline_sign_out() {
    let fake = FakePublishServer::start();
    let (status, _) = fake.post_json(
        "/__fake/register-assertion",
        &json!({ "assertion": "test-assertion-wire-001" }),
        None,
    );
    assert_eq!(status, 200);

    let secrets = MemorySecrets::new("kalem-publish-test");
    let data_dir = tempfile::tempdir().expect("data dir");
    let http = fake.http();

    let acct = auth::exchange_assertion_and_store(
        &http,
        &secrets,
        data_dir.path(),
        &Zeroizing::new("test-assertion-wire-001".to_string()),
        None,
        PublishAuthMode::SyncLinked,
    )
    .expect("exchange_assertion_and_store");
    assert!(!acct.account_id.is_empty());

    let loaded = auth::load_token(&secrets)
        .expect("load token")
        .expect("token present");
    assert!(loaded.starts_with("kp1_"));
    assert!(state::read_account(data_dir.path()).unwrap().is_some());

    let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind closed");
    let dead_addr = closed_listener.local_addr().expect("dead addr");
    drop(closed_listener);
    let dead_http = PublishHttp::new(format!("http://{dead_addr}"));

    auth::sign_out_fail_closed(&dead_http, &secrets, data_dir.path())
        .expect("fail-closed sign-out");
    assert!(
        auth::load_token(&secrets)
            .expect("load after signout")
            .is_none()
    );
    assert!(state::read_account(data_dir.path()).unwrap().is_none());
}

#[test]
fn browser_pkce_state_validation_and_studio_handoff_url_pin() {
    let fake = FakePublishServer::start();
    let (status, _) = fake.post_json(
        "/__fake/register-assertion",
        &json!({ "assertion": "pkce-assertion-001" }),
        None,
    );
    assert_eq!(status, 200);

    let mut opened_handoff: Option<String> = None;
    let handoff_res = auth::request_studio_handoff_with_opener(
        &fake.http(),
        &fake.token,
        "studio.kalem.ink",
        |url| {
            opened_handoff = Some(url.to_string());
            Ok(())
        },
    )
    .expect("studio handoff");
    assert!(handoff_res.opened);
    assert_eq!(handoff_res.studio_base_url, "https://studio.kalem.ink");
    assert!(!handoff_res.studio_base_url.contains("?code="));
    assert!(
        opened_handoff
            .as_deref()
            .is_some_and(|u| u.starts_with("https://studio.kalem.ink/"))
    );
    assert!(check_studio_handoff(
        "https://studio.kalem.ink/auth/callback?code=abc123",
        "studio.kalem.ink"
    ));
    assert!(!check_studio_handoff(
        "https://evil.example/auth/callback?code=abc123",
        "studio.kalem.ink"
    ));
    assert!(!check_studio_handoff(
        "http://studio.kalem.ink/auth/callback?code=abc123",
        "studio.kalem.ink"
    ));

    let secrets = MemorySecrets::new("kalem-publish-pkce-test");
    let data_dir = tempfile::tempdir().expect("pkce data dir");
    let http = fake.http();
    let acct = auth::browser_pkce_sign_in_with_opener(
        &http,
        &secrets,
        data_dir.path(),
        "kalem.ink",
        std::time::Duration::from_secs(5),
        |connect_url| {
            let parsed = url::Url::parse(connect_url).expect("parse connect_url");
            let port: u16 = parsed
                .query_pairs()
                .find(|(k, _)| k == "port")
                .expect("port param")
                .1
                .parse()
                .expect("u16 port");
            let st = parsed
                .query_pairs()
                .find(|(k, _)| k == "state")
                .expect("state param")
                .1
                .to_string();
            std::thread::spawn(move || {
                let mut bad = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect bad");
                let _ = bad.write_all(
                    b"GET /callback?assertion=bad&state=wrong-state HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
                );
                let mut r1 = String::new();
                let _ = bad.read_to_string(&mut r1);
                assert!(r1.contains("400"));

                let mut good = std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect ok");
                let _ = good.write_all(
                    format!(
                        "GET /callback?assertion=pkce-assertion-001&state={st} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
                    )
                    .as_bytes(),
                );
                let mut r2 = String::new();
                let _ = good.read_to_string(&mut r2);
                assert!(r2.contains("303 See Other"), "expected 303 redirect, got: {r2}");
                assert!(r2.contains("Location: /done"), "expected /done redirect, got: {r2}");
            });
            Ok(())
        },
    )
    .expect("browser pkce sign in");
    assert_eq!(acct.auth_mode, PublishAuthMode::BrowserPkce);
    assert!(auth::load_token(&secrets).expect("token").is_some());
}

#[test]
fn lost_201_draft_adoption_and_slug_taken_rejection() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let created = http
        .create_site(
            &fake.token,
            &CreateSiteRequest {
                slug: "lost-draft-book".to_string(),
                title: "Wire Test Novel".to_string(),
                lang: "en".to_string(),
                kind: "serial".to_string(),
            },
        )
        .expect("pre-create draft");
    assert_eq!(created.state, "draft");

    let (_dir, mut project, ids) = make_test_project(&[("Chapter 1", "Opening prose line.")]);
    let mut noop = |_| {};
    let outcome = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("lost-draft-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(outcome, PublishRunOutcome::Published { .. }),
        "{outcome:?}"
    );

    let (_dir2, mut project2, ids2) = make_test_project(&[("Chapter 1", "Another book.")]);
    let taken = create_site_and_publish(
        &http,
        &fake.token,
        &mut project2,
        &create_input("lost-draft-book", vec![ids2[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(taken, PublishRunOutcome::SlugTaken), "{taken:?}");
}

#[test]
fn full_then_patch_preserves_studio_node_and_reading_options() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[
        ("Chapter 1", "First chapter text."),
        ("Chapter 2", "Second chapter text."),
    ]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("studio-coexist-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(first, PublishRunOutcome::Published { .. }),
        "{first:?}"
    );

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let (seed_status, _) = fake.post_json(
        "/__fake/seed-studio-node",
        &json!({
            "siteId": binding.site_id,
            "node": {
                "nodeId": "m_aaaaaaaaaaaaaaaa",
                "contentKind": "pages",
                "slug": "comic-episode-1",
                "title": "Comic Episode 1",
                "sortOrder": 50,
                "pageCount": 6,
                "readingMode": "rtl"
            },
            "metadata": {
                "readingOptions": {
                    "defaultTheme": "sumi-dark",
                    "showWordCounts": false,
                    "enableRss": true
                }
            },
            "assets": [{
                "hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "mimeType": "image/png",
                "bytes": 67,
                "width": 1,
                "height": 1,
                "alt": "Studio banner",
                "purpose": "cms"
            }]
        }),
        None,
    );
    assert_eq!(seed_status, 200);

    let second = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(second, PublishRunOutcome::Published { .. }),
        "{second:?}"
    );

    let fresh = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("refresh after patch");
    assert_eq!(fresh.studio_node_count, 1);
    assert!(
        fresh
            .live_assets
            .contains_key("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(fresh.live_nodes.len(), 2);
    assert!(fresh.live_nodes.contains_key(&ids[0]));
    assert!(fresh.live_nodes.contains_key(&ids[1]));
    let ro = fresh.live_metadata.expect("live metadata").reading_options;
    assert_eq!(ro.default_theme, "sumi-dark");
    assert!(!ro.show_word_counts);
}

#[test]
fn crash_recovery_verbatim_pending_replay_committed_and_aborted() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[
        ("Chapter 1", "Initial text."),
        ("Chapter 2", "Second chapter text."),
    ]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("crash-replay-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(first, PublishRunOutcome::Published { .. }));

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let st = state::read_state(&project.root()).unwrap().expect("state");
    let base_rel = st
        .last_commit_release_kalem
        .clone()
        .or(st.active_release_id.clone());

    let ch2_html = "<p>Second chapter text.</p>";
    let ch2_hash = kalem_publish_client::sha256_hex(ch2_html.as_bytes());
    let req = PublishPreflightRequest {
        client_release_id: "rel_crash_replay_0001".to_string(),
        base_release_id: base_rel.clone(),
        scope_kind: ScopeKind::Chapter,
        mode: ReleaseMode::Patch,
        metadata: SiteMetadata {
            title: "Wire Test Novel".to_string(),
            subtitle: None,
            author: "Kairxa".to_string(),
            lang: "en".to_string(),
            blurb: "A wire test book.".to_string(),
            kind: "serial".to_string(),
            status: "ongoing".to_string(),
            tags: vec!["fantasy".to_string()],
            cover_asset_hash: None,
            support_links: Vec::new(),
            reading_options: ReadingOptions::default(),
        },
        ops: PublishPreflightOps {
            upserts: vec![ManifestNodeUpsert {
                node_id: ids[1].clone(),
                parent_id: None,
                kind: "chapter".to_string(),
                slug: "chapter-2".to_string(),
                title: "Chapter 2".to_string(),
                sort_order: 2,
                word_count: 3,
                html_sha256: Some(ch2_hash.clone()),
                html_bytes: Some(ch2_html.len() as u64),
                content_kind: None,
                pages_sha256: None,
                page_count: None,
                reading_mode: None,
                cover_offset: None,
                published_at: Some(1_700_000_000_000),
                updated_at: 1_700_000_000_000,
            }],
            moves: Vec::new(),
            deletes: Vec::new(),
        },
        assets: Vec::new(),
    };
    let req_json = canonical_json(&serde_json::to_value(&req).unwrap());
    let pre = http
        .preflight_release_raw(&fake.token, &binding.site_id, &req_json)
        .expect("pre-stage");
    http.put_blob_with_retry(
        &fake.token,
        &binding.site_id,
        &pre.release_id,
        &ch2_hash,
        "text/html; charset=utf-8",
        ch2_html.as_bytes(),
    )
    .expect("put blob");
    http.commit_release(&fake.token, &binding.site_id, &pre.release_id)
        .expect("commit out-of-band");

    state::write_pending(
        &project.root(),
        &PendingPublishJournal {
            site_id: binding.site_id.clone(),
            client_release_id: req.client_release_id.clone(),
            request_json: req_json,
            release_id: Some(pre.release_id.clone()),
            uploaded_hashes: vec![ch2_hash],
            created_at_ms: 1_700_000_000_000,
        },
    )
    .expect("write pending");

    let replayed = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(replayed, PublishRunOutcome::Published { .. }),
        "{replayed:?}"
    );
    assert!(state::read_pending(&project.root()).unwrap().is_none());

    let latest_rel = state::read_state(&project.root())
        .unwrap()
        .and_then(|s| s.last_commit_release_kalem.or(s.active_release_id))
        .unwrap_or(pre.release_id);
    let aborted_req = PublishPreflightRequest {
        client_release_id: new_client_release_id(),
        base_release_id: Some(latest_rel),
        scope_kind: ScopeKind::Chapter,
        mode: ReleaseMode::Patch,
        metadata: req.metadata.clone(),
        ops: PublishPreflightOps::default(),
        assets: Vec::new(),
    };
    let aborted_json = canonical_json(&serde_json::to_value(&aborted_req).unwrap());
    let staged_aborted = http
        .preflight_release_raw(&fake.token, &binding.site_id, &aborted_json)
        .expect("stage for abort");
    http.abort_release(&fake.token, &binding.site_id, &staged_aborted.release_id)
        .expect("abort");
    state::write_pending(
        &project.root(),
        &PendingPublishJournal {
            site_id: binding.site_id.clone(),
            client_release_id: aborted_req.client_release_id,
            request_json: aborted_json,
            release_id: Some(staged_aborted.release_id),
            uploaded_hashes: Vec::new(),
            created_at_ms: 1_700_000_000_000,
        },
    )
    .expect("write aborted pending");

    let recovered = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(recovered, PublishRunOutcome::Published { .. }),
        "{recovered:?}"
    );
    assert!(state::read_pending(&project.root()).unwrap().is_none());
}

#[test]
fn commit_409_invalid_state_recovers_via_snapshot_without_blind_retry() {
    let (_dir, mut project, ids) = make_test_project(&[("Chapter 1", "Recovery test prose.")]);
    let site_id = "site_stub_409";
    let block = PublishYamlBlock {
        site_id: site_id.to_string(),
        slug: "stub-409-book".to_string(),
        kind: "serial".to_string(),
        lang: "en".to_string(),
        subtitle: None,
        blurb: None,
        status: Some("ongoing".to_string()),
        tags: Vec::new(),
        support_links: Vec::new(),
        cover_path: None,
    };
    config::write_binding(
        &mut project,
        &block,
        Some("Wire Test Novel"),
        Some("Kairxa"),
    )
    .expect("write binding");

    let meta_body = stub_meta_json("0.12");
    let draft_snap = json!({
        "siteId": site_id,
        "slug": "stub-409-book",
        "state": "draft",
        "siteGeneration": 1,
        "activeReleaseId": null,
        "previousReleaseId": null,
        "lastCommitReleaseKalem": null,
        "lastCommitReleaseStudio": null,
        "customDomain": null,
        "metadata": null,
        "nodes": [],
        "assets": [],
        "studioNodeCount": 0
    })
    .to_string();
    let preflight_body = json!({
        "releaseId": "rel_already_done_1",
        "state": "staging",
        "missingHashes": [],
        "totalBlobs": 1,
        "expiresAt": 1_900_000_000_000i64
    })
    .to_string();
    let invalid_state_body = json!({ "error": "invalid_state" }).to_string();
    let committed_snap = json!({
        "siteId": site_id,
        "slug": "stub-409-book",
        "state": "published",
        "siteGeneration": 2,
        "activeReleaseId": "rel_already_done_1",
        "previousReleaseId": null,
        "lastCommitReleaseKalem": "rel_already_done_1",
        "lastCommitReleaseStudio": null,
        "customDomain": null,
        "metadata": null,
        "nodes": [],
        "assets": [],
        "studioNodeCount": 0
    })
    .to_string();

    let (base_url, hits) = spawn_single_response_http(vec![
        (200, String::new(), meta_body.clone()),
        (200, "ETag: \"e1\"\r\n".to_string(), draft_snap),
        (200, String::new(), preflight_body),
        (409, String::new(), invalid_state_body),
        (200, String::new(), meta_body.clone()),
        (200, "ETag: \"e2\"\r\n".to_string(), committed_snap.clone()),
        (200, String::new(), meta_body),
        (200, "ETag: \"e2\"\r\n".to_string(), committed_snap),
    ]);
    let http = PublishHttp::new(base_url);
    let token = Zeroizing::new("kp1_stub_token_only".to_string());
    let mut noop = |_| {};

    let outcome = run_publish(
        &http,
        &token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[0].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(outcome, PublishRunOutcome::Published { ref release_id, .. } if release_id == "rel_already_done_1"),
        "{outcome:?}"
    );
    assert!(hits.load(Ordering::SeqCst) >= 6);
}

#[test]
fn offline_unpublished_etag_invalidation_and_taken_down_guard() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[
        ("Chapter 1", "Live chapter text."),
        ("Chapter 2", "Next chapter text."),
    ]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("offline-guard-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(first, PublishRunOutcome::Published { .. }));

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let cached = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("cached snapshot");
    assert_eq!(cached.state, "published");
    let prev_etag = cached.etag.clone().expect("etag present");

    let (unpub_status, _) = fake.post_json(
        &format!("/v1/sites/{}/unpublish", binding.site_id),
        &json!({}),
        Some(fake.token.as_str()),
    );
    assert_eq!(unpub_status, 200);

    let after_unpub = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("refresh after unpublish");
    assert_eq!(after_unpub.state, "unpublished");
    assert_ne!(after_unpub.etag.as_deref(), Some(prev_etag.as_str()));

    let paused = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(matches!(
        paused,
        PublishRunOutcome::OfflineSiteConfirm { ref remote_state } if remote_state == "unpublished"
    ));

    let resumed = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: true,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(resumed, PublishRunOutcome::Published { .. }),
        "{resumed:?}"
    );

    let (td_status, _) = fake.post_json(
        "/__fake/takedown-site",
        &json!({ "siteId": binding.site_id }),
        None,
    );
    assert_eq!(td_status, 200);

    let blocked = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: true,
        },
        5_000_000,
        &mut noop,
    );
    assert!(matches!(
        blocked,
        PublishRunOutcome::Error { ref error } if error.code == "taken_down" && error.hard_stop
    ));
}

#[test]
fn stale_base_clean_rebase_and_structural_clash_detection() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[
        ("Chapter 1", "Chapter one."),
        ("Chapter 2", "Chapter two."),
        ("Chapter 3", "Chapter three."),
    ]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("rebase-guard-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(first, PublishRunOutcome::Published { .. }));

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let base_state = state::read_state(&project.root())
        .unwrap()
        .expect("base state");
    let base_rel = base_state
        .last_commit_release_kalem
        .clone()
        .or(base_state.active_release_id.clone());

    let ch3_html = "<p>Chapter three.</p>";
    let ch3_hash = kalem_publish_client::sha256_hex(ch3_html.as_bytes());
    let stale_req = PublishPreflightRequest {
        client_release_id: new_client_release_id(),
        base_release_id: base_rel,
        scope_kind: ScopeKind::Chapter,
        mode: ReleaseMode::Patch,
        metadata: base_state.live_metadata.clone().expect("live metadata"),
        ops: PublishPreflightOps {
            upserts: vec![ManifestNodeUpsert {
                node_id: ids[2].clone(),
                parent_id: None,
                kind: "chapter".to_string(),
                slug: "chapter-3".to_string(),
                title: "Chapter 3".to_string(),
                sort_order: 3,
                word_count: 2,
                html_sha256: Some(ch3_hash.clone()),
                html_bytes: Some(ch3_html.len() as u64),
                content_kind: None,
                pages_sha256: None,
                page_count: None,
                reading_mode: None,
                cover_offset: None,
                published_at: Some(1_700_000_000_000),
                updated_at: 1_700_000_000_000,
            }],
            moves: Vec::new(),
            deletes: Vec::new(),
        },
        assets: Vec::new(),
    };

    let ch2_publish = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(matches!(ch2_publish, PublishRunOutcome::Published { .. }));

    state::write_state(&project.root(), &base_state).expect("restore pre-ch2 cache");
    state::write_pending(
        &project.root(),
        &PendingPublishJournal {
            site_id: binding.site_id.clone(),
            client_release_id: stale_req.client_release_id.clone(),
            request_json: canonical_json(&serde_json::to_value(&stale_req).unwrap()),
            release_id: None,
            uploaded_hashes: Vec::new(),
            created_at_ms: 1_700_000_000_000,
        },
    )
    .expect("write stale pending");

    let rebased = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[2].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(rebased, PublishRunOutcome::Published { .. }),
        "{rebased:?}"
    );

    let after_rebase = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("after rebase");
    assert!(after_rebase.live_nodes.contains_key(&ids[0]));
    assert!(after_rebase.live_nodes.contains_key(&ids[1]));
    assert!(after_rebase.live_nodes.contains_key(&ids[2]));

    let clash_req = PublishPreflightRequest {
        client_release_id: new_client_release_id(),
        base_release_id: base_state.last_commit_release_kalem.clone(),
        scope_kind: ScopeKind::Chapter,
        mode: ReleaseMode::Patch,
        metadata: base_state.live_metadata.clone().expect("meta"),
        ops: PublishPreflightOps {
            upserts: vec![ManifestNodeUpsert {
                node_id: ids[1].clone(),
                parent_id: None,
                kind: "chapter".to_string(),
                slug: "chapter-2".to_string(),
                title: "Chapter 2".to_string(),
                sort_order: 2,
                word_count: 2,
                html_sha256: Some(ch3_hash),
                html_bytes: Some(ch3_html.len() as u64),
                content_kind: None,
                pages_sha256: None,
                page_count: None,
                reading_mode: None,
                cover_offset: None,
                published_at: Some(1_700_000_000_000),
                updated_at: 1_700_000_000_000,
            }],
            moves: Vec::new(),
            deletes: Vec::new(),
        },
        assets: Vec::new(),
    };
    state::write_state(&project.root(), &base_state).expect("restore pre-ch2 cache");
    state::write_pending(
        &project.root(),
        &PendingPublishJournal {
            site_id: binding.site_id.clone(),
            client_release_id: clash_req.client_release_id.clone(),
            request_json: canonical_json(&serde_json::to_value(&clash_req).unwrap()),
            release_id: None,
            uploaded_hashes: Vec::new(),
            created_at_ms: 1_700_000_000_000,
        },
    )
    .expect("write clash pending");

    let clash = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(clash, PublishRunOutcome::Clash { ref chapters, .. } if chapters.iter().any(|c| c.node_id == ids[1])),
        "{clash:?}"
    );
}

#[test]
fn rollback_crosses_source_requires_confirm_whole_site() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[
        ("Chapter 1", "First chapter."),
        ("Chapter 2", "Second chapter."),
    ]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("rollback-cross-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(first, PublishRunOutcome::Published { .. }));

    let second = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(matches!(second, PublishRunOutcome::Published { .. }));

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let (seed_status, _) = fake.post_json(
        "/__fake/seed-studio-node",
        &json!({
            "siteId": binding.site_id,
            "node": {
                "nodeId": "m_bbbbbbbbbbbbbbbb",
                "contentKind": "pages",
                "slug": "comic-cross-1",
                "title": "Comic Cross 1",
                "sortOrder": 99
            }
        }),
        None,
    );
    assert_eq!(seed_status, 200);
    let _ = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("refresh after studio seed");

    let refused = run_rollback(&http, &fake.token, &project.root(), &binding, false);
    assert!(
        matches!(refused, PublishRollbackOutcome::ConfirmWholeSite),
        "{refused:?}"
    );

    let confirmed = run_rollback(&http, &fake.token, &project.root(), &binding, true);
    assert!(
        matches!(confirmed, PublishRollbackOutcome::RolledBack { .. }),
        "{confirmed:?}"
    );
}

#[test]
fn pkce_sends_code_verifier_in_exchange_and_major_contract_fails_closed() {
    assert!(!kalem_publish_client::wire::contract_supports_snapshot(
        "1.0"
    ));
    assert!(!kalem_publish_client::wire::contract_supports_snapshot(
        "0.11"
    ));
    assert!(kalem_publish_client::wire::contract_supports_snapshot(
        "0.12"
    ));

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind exchange stub");
    let addr = listener.local_addr().expect("addr");
    let captured = Arc::new(std::sync::Mutex::new(String::new()));
    let captured_clone = Arc::clone(&captured);
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            *captured_clone.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();
            let body = json!({
                "accountId": "acct_pkce",
                "deviceId": "dev_pkce",
                "token": format!("kp1_{}", "a".repeat(64)),
                "account": {
                    "accountId": "acct_pkce",
                    "plan": "free",
                    "paidUntil": null,
                    "accountStatus": "active",
                    "limits": {
                        "maxSites": 1,
                        "maxStorageBytes": 10_000_000u64,
                        "maxHeldBytes": 2_000_000u64,
                        "maxHtmlBytes": 500_000u64,
                        "maxAssetBytes": 5_000_000u64,
                        "maxNodesPerSite": 500,
                        "maxAssetsPerSite": 50,
                        "maxPagesPerChapter": 100,
                        "maxPageBytes": 2_000_000u64,
                        "maxExtraPages": 5,
                        "maxCommitsPerDay": 20,
                        "maxPreflightsPerDay": 40,
                        "maxBlobPutsPerDay": 100,
                        "maxCustomDomainsPerSite": 0
                    },
                    "usage": { "sites": 0, "bytes": 0, "held": 0 }
                }
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    let http = PublishHttp::new(format!("http://{addr}"));
    let secrets = MemorySecrets::new("kalem-publish-pkce-verifier");
    let data_dir = tempfile::tempdir().expect("data dir");
    let acct = auth::browser_pkce_sign_in_with_opener(
        &http,
        &secrets,
        data_dir.path(),
        "kalem.ink",
        std::time::Duration::from_secs(5),
        |connect_url| {
            let parsed = url::Url::parse(connect_url).expect("parse connect_url");
            let port: u16 = parsed
                .query_pairs()
                .find(|(k, _)| k == "port")
                .expect("port")
                .1
                .parse()
                .expect("u16");
            let st = parsed
                .query_pairs()
                .find(|(k, _)| k == "state")
                .expect("state")
                .1
                .to_string();
            std::thread::spawn(move || {
                let mut stream =
                    std::net::TcpStream::connect(("127.0.0.1", port)).expect("connect post");
                let form = format!("assertion=post-assert-01&state={st}");
                let req = format!(
                    "POST /callback HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{form}",
                    form.len()
                );
                let _ = stream.write_all(req.as_bytes());
                let mut resp = String::new();
                let _ = stream.read_to_string(&mut resp);
                assert!(resp.contains("303 See Other"));
            });
            Ok(())
        },
    )
    .expect("pkce with verifier");
    assert_eq!(acct.account_id, "acct_pkce");
    let wire_req = captured.lock().unwrap().clone();
    assert!(
        wire_req.contains("\"codeVerifier\":"),
        "missing codeVerifier: {wire_req}"
    );
    assert!(wire_req.contains("\"assertion\":\"post-assert-01\""));

    let bad_site_err = http
        .get_snapshot(&Zeroizing::new("kp1_test".to_string()), "x/../other", None)
        .expect_err("must reject traversal site_id");
    assert!(matches!(bad_site_err, PublishApiError::InvalidResponse(_)));
}

#[test]
fn crash_recovery_edited_chapter_never_sticks_and_removal_honored() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[
        ("Chapter 1", "First chapter text."),
        ("Chapter 2", "Second chapter original."),
    ]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("crash-unstuck-book", vec![ids[0].clone(), ids[1].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(first, PublishRunOutcome::Published { .. }));

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let st = state::read_state(&project.root()).unwrap().expect("state");

    let old_html = "<p>Stale pre-crash edit.</p>";
    let old_hash = kalem_publish_client::sha256_hex(old_html.as_bytes());
    let stale_req = PublishPreflightRequest {
        client_release_id: new_client_release_id(),
        base_release_id: st.last_commit_release_kalem.clone(),
        scope_kind: ScopeKind::Chapter,
        mode: ReleaseMode::Patch,
        metadata: st.live_metadata.clone().expect("meta"),
        ops: PublishPreflightOps {
            upserts: vec![ManifestNodeUpsert {
                node_id: ids[1].clone(),
                parent_id: None,
                kind: "chapter".to_string(),
                slug: "chapter-2".to_string(),
                title: "Chapter 2".to_string(),
                sort_order: 2,
                word_count: 3,
                html_sha256: Some(old_hash),
                html_bytes: Some(old_html.len() as u64),
                content_kind: None,
                pages_sha256: None,
                page_count: None,
                reading_mode: None,
                cover_offset: None,
                published_at: Some(1_700_000_000_000),
                updated_at: 1_700_000_000_000,
            }],
            moves: Vec::new(),
            deletes: Vec::new(),
        },
        assets: Vec::new(),
    };
    let stale_json = canonical_json(&serde_json::to_value(&stale_req).unwrap());
    let staged = http
        .preflight_release_raw(&fake.token, &binding.site_id, &stale_json)
        .expect("stage before crash");
    state::write_pending(
        &project.root(),
        &PendingPublishJournal {
            site_id: binding.site_id.clone(),
            client_release_id: stale_req.client_release_id,
            request_json: stale_json,
            release_id: Some(staged.release_id),
            uploaded_hashes: Vec::new(),
            created_at_ms: 1_700_000_000_000,
        },
    )
    .expect("write pending");

    let doc2 = project.doc_read(&ids[1]).expect("read ch2");
    project
        .doc_write(&ids[1], "Brand new edited chapter 2 text.", &doc2.hash)
        .expect("edit ch2 after crash");

    let recovered = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: vec![ids[1].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(recovered, PublishRunOutcome::Published { .. }),
        "{recovered:?}"
    );
    assert!(state::read_pending(&project.root()).unwrap().is_none());

    let st2 = state::read_state(&project.root()).unwrap().expect("state2");
    let committed_noop_req = PublishPreflightRequest {
        client_release_id: new_client_release_id(),
        base_release_id: st2.last_commit_release_kalem.clone(),
        scope_kind: ScopeKind::Chapter,
        mode: ReleaseMode::Patch,
        metadata: st2.live_metadata.clone().expect("meta2"),
        ops: PublishPreflightOps::default(),
        assets: Vec::new(),
    };
    let noop_json = canonical_json(&serde_json::to_value(&committed_noop_req).unwrap());
    let pre_noop = http
        .preflight_release_raw(&fake.token, &binding.site_id, &noop_json)
        .expect("stage noop");
    http.commit_release(&fake.token, &binding.site_id, &pre_noop.release_id)
        .expect("commit noop");
    state::write_pending(
        &project.root(),
        &PendingPublishJournal {
            site_id: binding.site_id.clone(),
            client_release_id: committed_noop_req.client_release_id,
            request_json: noop_json,
            release_id: Some(pre_noop.release_id),
            uploaded_hashes: Vec::new(),
            created_at_ms: 1_700_000_000_000,
        },
    )
    .expect("write committed pending");

    let removal = run_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishRunInput {
            publish_node_ids: Vec::new(),
            remove_node_ids: vec![ids[1].clone()],
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(removal, PublishRunOutcome::Published { .. }),
        "{removal:?}"
    );
    let after_rm = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("refresh after removal");
    assert!(
        !after_rm.live_nodes.contains_key(&ids[1]),
        "chapter 2 must be removed"
    );
}

#[test]
fn chapter_illustration_uploads_and_cover_traversal_is_refused() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_dir, mut project, ids) = make_test_project(&[("Chapter 1", "Intro text.")]);
    let assets_dir = project.root().join("assets");
    std::fs::create_dir_all(&assets_dir).expect("mkdir assets");
    let mut png_bytes = Vec::new();
    {
        use image::ImageEncoder as _;
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([200, 120, 40, 255]));
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(&img, 2, 2, image::ExtendedColorType::Rgba8)
            .expect("encode png");
    }
    std::fs::write(assets_dir.join("scene.png"), &png_bytes).expect("write png");

    let doc1 = project.doc_read(&ids[0]).expect("read ch1");
    project
        .doc_write(
            &ids[0],
            "Opening line.\n\n![Hero](../assets/scene.png)",
            &doc1.hash,
        )
        .expect("write illustrated ch1");

    let mut noop = |_| {};
    let bad_cover = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &PublishCreateSiteInput {
            cover_path: Some("../outside.png".to_string()),
            ..create_input("bad-cover-book", vec![ids[0].clone()])
        },
        5_000_000,
        &mut noop,
    );
    assert!(matches!(bad_cover, PublishRunOutcome::Error { ref error } if error.code == "invalid"));
    assert!(
        super::plan::read_cover_inside_root(&project.root(), "/etc/passwd", 5_000_000).is_err()
    );

    let ok_pub = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("illustrated-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(ok_pub, PublishRunOutcome::Published { .. }),
        "{ok_pub:?}"
    );

    let file = project.publish_project_file().expect("project file");
    let binding = config::read_binding(&file).expect("binding");
    let fresh = refresh_snapshot(&http, &fake.token, &project.root(), &binding.site_id)
        .expect("refresh illustrated");
    assert!(
        !fresh.live_assets.is_empty(),
        "chapter illustration must be uploaded and present in snapshot assets"
    );
}

#[test]
fn corrupt_pending_journal_fails_closed_without_blind_publish() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let (_tmp, mut project, ids) = make_test_project(&[("Chapter 1", "Intro text.")]);
    let mut noop = |_| {};

    let first = create_site_and_publish(
        &http,
        &fake.token,
        &mut project,
        &create_input("corrupt-journal-book", vec![ids[0].clone()]),
        5_000_000,
        &mut noop,
    );
    assert!(matches!(first, PublishRunOutcome::Published { .. }));

    std::fs::write(state::pending_path(&project.root()), b"{corrupt json").unwrap();
    let snap = crate::publish_html::PublishProjectSnapshot::from_project(&project).unwrap();
    let second = super::engine::run_publish_snapshot(
        &http,
        &fake.token,
        &snap,
        &PublishRunInput {
            publish_node_ids: vec![ids[0].clone()],
            remove_node_ids: Vec::new(),
            confirm_bring_online: false,
        },
        5_000_000,
        &mut noop,
    );
    assert!(
        matches!(second, PublishRunOutcome::Error { ref error } if error.code == "corrupt_state"),
        "expected corrupt_state error, got {second:?}"
    );
}

fn strip_jsonc_line_comments(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for line in raw.lines() {
        let mut in_string = false;
        let mut escaped = false;
        let bytes = line.as_bytes();
        let mut cut = line.len();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if in_string {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == b'"' {
                    in_string = false;
                }
            } else if b == b'"' {
                in_string = true;
            } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                cut = i;
                break;
            }
            i += 1;
        }
        out.push_str(&line[..cut]);
        out.push('\n');
    }
    out
}

#[test]
fn workspace_version_matches_publish_min_client_contract() {
    let fake = FakePublishServer::start();
    let http = fake.http();
    let workspace_ver = env!("CARGO_PKG_VERSION");

    let (st_eq, _) = fake.post_json(
        "/__fake/client-policy",
        &json!({ "minClient": workspace_ver }),
        None,
    );
    assert_eq!(st_eq, 200);
    assert!(
        http.get_account(&fake.token).is_ok(),
        "real workspace version {workspace_ver} must be accepted at floor"
    );
    assert!(auth::preflight_min_client_check(&http, workspace_ver).is_ok());

    let (st_hi, _) = fake.post_json(
        "/__fake/client-policy",
        &json!({ "minClient": "99.0.0" }),
        None,
    );
    assert_eq!(st_hi, 200);
    let meta = http
        .get_meta()
        .expect("/v1/meta must succeed even below floor");
    assert_eq!(meta.min_client, "99.0.0");
    assert!(matches!(
        http.get_account(&fake.token),
        Err(PublishApiError::ClientTooOld { min_client: Some(ref m) }) if m == "99.0.0"
    ));
    assert!(matches!(
        auth::preflight_min_client_check(&http, workspace_ver),
        Err(PublishApiError::ClientTooOld { min_client: Some(ref m) }) if m == "99.0.0"
    ));

    let wrangler = resolve_kalem_publish_dir().join("wrangler.api.jsonc");
    let raw = std::fs::read_to_string(&wrangler).unwrap_or_else(|e| {
        panic!(
            "wrangler.api.jsonc is required at {} to verify MIN_CLIENT compatibility: {e}",
            wrangler.display()
        )
    });
    let stripped = strip_jsonc_line_comments(&raw);
    let parsed: Value = serde_json::from_str(&stripped).expect("parse wrangler.api.jsonc");
    let min_client = parsed["vars"]["MIN_CLIENT"]
        .as_str()
        .expect("wrangler.api.jsonc vars.MIN_CLIENT");
    let (st_wr, _) = fake.post_json(
        "/__fake/client-policy",
        &json!({ "minClient": min_client }),
        None,
    );
    assert_eq!(st_wr, 200);
    let cmp = auth::compare_semver_versions(workspace_ver, min_client).expect("valid semver");
    assert_ne!(
        cmp,
        std::cmp::Ordering::Less,
        "workspace version {workspace_ver} must be >= kalem-publish MIN_CLIENT {min_client}"
    );
    let preflight = auth::preflight_min_client_check(&http, workspace_ver);
    assert!(
        preflight.is_ok(),
        "preflight for workspace {workspace_ver} against wrangler MIN_CLIENT {min_client} must pass: {preflight:?}"
    );
    let got = http.get_account(&fake.token);
    assert!(
        got.is_ok(),
        "workspace {workspace_ver} >= wrangler MIN_CLIENT {min_client} must pass: {got:?}"
    );
}

#[test]
fn refresh_account_clears_session_on_401_and_keeps_cache_offline() {
    let fake = FakePublishServer::start();
    let (status, _) = fake.post_json(
        "/__fake/register-assertion",
        &json!({ "assertion": "test-401-refresh-001" }),
        None,
    );
    assert_eq!(status, 200);

    let secrets = MemorySecrets::new("kalem-publish-401-test");
    let data_dir = tempfile::tempdir().expect("data dir");
    let http = fake.http();

    let local = auth::exchange_assertion_and_store(
        &http,
        &secrets,
        data_dir.path(),
        &Zeroizing::new("test-401-refresh-001".to_string()),
        None,
        PublishAuthMode::SyncLinked,
    )
    .expect("sign in");
    let token = auth::load_token(&secrets).unwrap().expect("stored token");

    let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind closed");
    let dead_addr = closed_listener.local_addr().expect("dead addr");
    drop(closed_listener);
    let dead_http = PublishHttp::new(format!("http://{dead_addr}"));

    let (offline_view, offline_cleared) = auth::refresh_account_or_clear(
        &dead_http,
        &secrets,
        data_dir.path(),
        &token,
        Some(local.clone()),
    );
    assert!(!offline_cleared, "network error must not clear session");
    assert!(offline_view.is_some(), "offline keeps cached account view");
    assert!(auth::load_token(&secrets).unwrap().is_some());

    http.auth_sign_out(&token)
        .expect("revoke token on fake server");

    let (revoked_view, revoked_cleared) =
        auth::refresh_account_or_clear(&http, &secrets, data_dir.path(), &token, Some(local));
    assert!(revoked_cleared, "401 must clear local session");
    assert!(revoked_view.is_none(), "401 must not return stale account");
    assert!(auth::load_token(&secrets).unwrap().is_none());
    assert!(state::read_account(data_dir.path()).unwrap().is_none());
}

#[test]
fn stale_401_does_not_wipe_newer_token_and_stale_gen_refuses_store() {
    let fake = FakePublishServer::start();
    let (s1, _) = fake.post_json(
        "/__fake/register-assertion",
        &json!({ "assertion": "test-race-a" }),
        None,
    );
    let (s2, _) = fake.post_json(
        "/__fake/register-assertion",
        &json!({ "assertion": "test-race-b" }),
        None,
    );
    assert_eq!(s1, 200);
    assert_eq!(s2, 200);

    let secrets = MemorySecrets::new("kalem-publish-race-test");
    let data_dir = tempfile::tempdir().expect("data dir");
    let http = fake.http();

    auth::exchange_assertion_and_store(
        &http,
        &secrets,
        data_dir.path(),
        &Zeroizing::new("test-race-a".to_string()),
        None,
        PublishAuthMode::SyncLinked,
    )
    .expect("sign in A");
    let token_a = auth::load_token(&secrets).unwrap().expect("token A");

    let gen_before = auth::auth_generation();
    let exchanged_b = http
        .auth_exchange(&Zeroizing::new("test-race-b".to_string()), None)
        .expect("exchange B");
    assert!(
        auth::store_exchanged_session_if_gen(
            &secrets,
            data_dir.path(),
            &exchanged_b,
            PublishAuthMode::SyncLinked,
            Some(gen_before),
        )
        .expect("store B")
        .is_some()
    );
    let token_b = auth::load_token(&secrets).unwrap().expect("token B");
    assert_ne!(token_a.as_str(), token_b.as_str());

    let cleared = auth::clear_local_session_if_token_matches(&secrets, data_dir.path(), &token_a);
    assert!(!cleared, "stale token A 401 must not wipe newer token B");
    assert_eq!(
        auth::load_token(&secrets)
            .unwrap()
            .as_deref()
            .map(String::as_str),
        Some(token_b.as_str())
    );
    assert!(state::read_account(data_dir.path()).unwrap().is_some());

    let (taken, del_res) = auth::take_and_clear_local_session(&secrets, data_dir.path());
    assert!(del_res.is_ok());
    assert_eq!(taken.as_deref().map(String::as_str), Some(token_b.as_str()));
    let stale_store = auth::store_exchanged_session_if_gen(
        &secrets,
        data_dir.path(),
        &exchanged_b,
        PublishAuthMode::SyncLinked,
        Some(gen_before),
    )
    .expect("stale gen check");
    assert!(
        stale_store.is_none(),
        "in-flight exchange must not overwrite after sign-out bumped generation"
    );
    assert!(auth::load_token(&secrets).unwrap().is_none());
}
