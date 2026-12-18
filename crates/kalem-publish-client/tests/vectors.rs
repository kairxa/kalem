use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use kalem_publish_client::errors::{PublishApiError, PublishErrorCode};
use kalem_publish_client::html_check::{HtmlCheckError, validate_canonical_html};
use kalem_publish_client::patch::{
    LocalBaseCache, RebaseOutcome, RebaseRefusal, analyze_stale_base_rebase, apply_manifest_ops,
    build_minimal_ops,
};
use kalem_publish_client::slug::{
    normalize_lang_tag, suggest_slug_from_title, validate_new_site_slug, validate_site_slug_syntax,
};
use kalem_publish_client::wire::{
    ManifestNodeUpsert, PublishPreflightOps, ReleaseMode, ScopeKind, SiteMetadata,
    SiteSnapshotResponse, SnapshotNodeSummary, contract_supports_snapshot,
    manifest_fingerprint_value,
};
use kalem_publish_client::{MAX_HTML_FRAGMENT_BYTES, sha256_hex};
use serde::Deserialize;
use serde_json::Value;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

#[derive(Deserialize)]
struct SlugVectors {
    #[serde(rename = "validNew")]
    valid_new: Vec<String>,
    #[serde(rename = "grandfatheredSyntaxOnly")]
    grandfathered_syntax_only: Vec<String>,
    #[serde(rename = "invalidSyntax")]
    invalid_syntax: Vec<String>,
}

#[derive(Deserialize)]
struct SanitizerValidCase {
    name: String,
    html: String,
    #[serde(rename = "hasImages")]
    has_images: bool,
    #[serde(rename = "assetHashes")]
    asset_hashes: Vec<String>,
}

#[derive(Deserialize)]
struct SanitizerRejectedCase {
    name: String,
    html: String,
    #[serde(rename = "expectedError")]
    expected_error: String,
}

#[derive(Deserialize)]
struct SanitizerVectors {
    valid: Vec<SanitizerValidCase>,
    rejected: Vec<SanitizerRejectedCase>,
}

#[derive(Deserialize)]
struct PatchCase {
    name: String,
    mode: ReleaseMode,
    #[serde(rename = "baseNodes")]
    base_nodes: Vec<ManifestNodeUpsert>,
    ops: PublishPreflightOps,
    #[serde(rename = "expectOk")]
    expect_ok: bool,
    #[serde(rename = "expectedNodeIds")]
    expected_node_ids: Option<Vec<String>>,
    #[serde(rename = "expectedParents")]
    expected_parents: Option<BTreeMap<String, Option<String>>>,
    #[serde(rename = "expectedError")]
    expected_error: Option<String>,
}

#[derive(Deserialize)]
struct IdempotencyVectors {
    #[serde(rename = "requestA")]
    request_a: Value,
    #[serde(rename = "requestBKeyReordered")]
    request_b: Value,
    #[serde(rename = "requestCConflictingTitle")]
    request_c: Value,
}

#[derive(Deserialize)]
struct PatchVectors {
    cases: Vec<PatchCase>,
    #[serde(rename = "idempotencyFingerprint")]
    idempotency_fingerprint: IdempotencyVectors,
}

#[test]
fn vendored_fixtures_match_sha256sums_and_optional_sibling() {
    let dir = fixtures_dir();
    let sums = std::fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
    let mut checked = 0usize;
    for line in sums.lines().filter(|l| !l.trim().is_empty()) {
        let mut parts = line.split_whitespace();
        let expected_hex = parts.next().unwrap();
        let filename = parts.next().unwrap();
        let bytes = std::fs::read(dir.join(filename)).unwrap();
        assert_eq!(
            sha256_hex(&bytes),
            expected_hex,
            "SHA256SUMS mismatch for {filename}"
        );
        checked += 1;

        let mut sibling_candidates = vec![
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../kalem-publish/contract/vectors")
                .join(filename),
        ];
        if let Ok(pub_dir) = std::env::var("KALEM_PUBLISH_DIR") {
            sibling_candidates.push(Path::new(&pub_dir).join("contract/vectors").join(filename));
        }
        for cand in sibling_candidates {
            if cand.exists() {
                let sib_bytes = std::fs::read(&cand).unwrap();
                assert_eq!(
                    sha256_hex(&sib_bytes),
                    expected_hex,
                    "vendored {filename} drifted from sibling {}",
                    cand.display()
                );
            }
        }
    }
    assert_eq!(checked, 3);
}

#[test]
fn slug_vectors_pass() {
    let raw = std::fs::read_to_string(fixtures_dir().join("slugs.json")).unwrap();
    let vecs: SlugVectors = serde_json::from_str(&raw).unwrap();

    for s in &vecs.valid_new {
        assert!(
            validate_site_slug_syntax(s).is_ok(),
            "syntax failed for {s}"
        );
        assert!(validate_new_site_slug(s).is_ok(), "new slug failed for {s}");
    }
    for s in &vecs.grandfathered_syntax_only {
        assert!(
            validate_site_slug_syntax(s).is_ok(),
            "syntax failed for grandfathered {s}"
        );
        assert!(
            validate_new_site_slug(s).is_err(),
            "new slug unexpectedly accepted {s}"
        );
    }
    for s in &vecs.invalid_syntax {
        assert!(
            validate_site_slug_syntax(s).is_err(),
            "invalid syntax accepted {s}"
        );
        assert!(
            validate_new_site_slug(s).is_err(),
            "invalid new slug accepted {s}"
        );
    }
    assert_eq!(normalize_lang_tag("EN_US").as_deref(), Some("en-US"));
    assert_eq!(normalize_lang_tag("id").as_deref(), Some("id"));
    assert_eq!(normalize_lang_tag("123"), None);
    assert!(validate_new_site_slug(&suggest_slug_from_title("Kalem")).is_ok());
    assert!(validate_new_site_slug(&suggest_slug_from_title("Harbor Lanterns: Book I")).is_ok());
}

#[test]
fn sanitizer_vectors_pass() {
    let raw = std::fs::read_to_string(fixtures_dir().join("sanitizer.json")).unwrap();
    let vecs: SanitizerVectors = serde_json::from_str(&raw).unwrap();

    for case in &vecs.valid {
        let res = validate_canonical_html(case.html.as_bytes())
            .unwrap_or_else(|e| panic!("valid case {} failed: {e}", case.name));
        assert_eq!(res.has_images, case.has_images, "hasImages {}", case.name);
        assert_eq!(
            res.asset_hashes, case.asset_hashes,
            "assetHashes {}",
            case.name
        );
    }

    for case in &vecs.rejected {
        let err = validate_canonical_html(case.html.as_bytes())
            .expect_err(&format!("rejected case {} unexpectedly passed", case.name));
        let kind = match err {
            HtmlCheckError::TooLarge { .. } => "too_large",
            HtmlCheckError::DisallowedHtml(_) => "disallowed_html",
        };
        assert_eq!(kind, case.expected_error, "error kind for {}", case.name);
    }

    let bom_html = "\u{FEFF}<p>Hi</p>";
    assert!(matches!(
        validate_canonical_html(bom_html.as_bytes()),
        Err(HtmlCheckError::DisallowedHtml(_))
    ));
    let oversized = format!("<p>{}</p>", "a".repeat(MAX_HTML_FRAGMENT_BYTES));
    assert!(matches!(
        validate_canonical_html(oversized.as_bytes()),
        Err(HtmlCheckError::TooLarge { .. })
    ));
}

#[test]
fn patch_and_fingerprint_vectors_pass() {
    let raw = std::fs::read_to_string(fixtures_dir().join("patch.json")).unwrap();
    let vecs: PatchVectors = serde_json::from_str(&raw).unwrap();

    for case in &vecs.cases {
        let base_map: BTreeMap<String, ManifestNodeUpsert> = case
            .base_nodes
            .iter()
            .cloned()
            .map(|n| (n.node_id.clone(), n))
            .collect();
        let res = apply_manifest_ops(&base_map, case.mode, &case.ops, 5000);
        if case.expect_ok {
            let merged = res.unwrap_or_else(|e| panic!("case {} failed: {}", case.name, e.reason));
            if let Some(expected_ids) = &case.expected_node_ids {
                let got_ids: Vec<String> = merged.keys().cloned().collect();
                assert_eq!(&got_ids, expected_ids, "nodeIds for {}", case.name);
            }
            if let Some(expected_parents) = &case.expected_parents {
                for (id, want_parent) in expected_parents {
                    assert_eq!(
                        &merged[id].parent_id, want_parent,
                        "parent of {id} in {}",
                        case.name
                    );
                }
            }
        } else {
            let err = res.expect_err(&format!("case {} unexpectedly passed", case.name));
            if let Some(want_err) = &case.expected_error {
                assert_eq!(
                    err.code.as_wire(),
                    want_err.as_str(),
                    "error for {}",
                    case.name
                );
            }
        }
    }

    let fp_a = manifest_fingerprint_value(&vecs.idempotency_fingerprint.request_a);
    let fp_b = manifest_fingerprint_value(&vecs.idempotency_fingerprint.request_b);
    let fp_c = manifest_fingerprint_value(&vecs.idempotency_fingerprint.request_c);
    assert_eq!(fp_a, fp_b);
    assert_ne!(fp_a, fp_c);
}

#[test]
fn all_59_error_codes_and_contract_version_check() {
    assert_eq!(PublishErrorCode::ALL.len(), 59);
    for &code in PublishErrorCode::ALL {
        assert_eq!(PublishErrorCode::from_wire(code.as_wire()), Some(code));
    }
    let waf = PublishApiError::from_http_error(429, b"<html>cloudflare</html>", Some(12));
    assert_eq!(waf.code_str(), "rate");
    assert_eq!(waf.retry_after_secs(), Some(12));
    let invalid_state =
        PublishApiError::from_http_error(409, br#"{"error":"invalid_state"}"#, None);
    assert_eq!(invalid_state.code_str(), "invalid_state");

    assert!(!contract_supports_snapshot("0.11"));
    assert!(contract_supports_snapshot("0.12"));
    assert!(contract_supports_snapshot("0.13"));
    assert!(!contract_supports_snapshot("1.0"));

    assert!(!kalem_publish_client::wire::contract_supports_quote_links(
        "0.18"
    ));
    assert!(kalem_publish_client::wire::contract_supports_quote_links(
        "0.19"
    ));
    assert!(kalem_publish_client::wire::contract_supports_quote_links(
        "0.20"
    ));
    assert!(!kalem_publish_client::wire::contract_supports_quote_links(
        "1.0"
    ));
}

fn sample_meta(title: &str) -> SiteMetadata {
    SiteMetadata {
        title: title.to_string(),
        subtitle: None,
        author: "Author".to_string(),
        lang: "en".to_string(),
        blurb: String::new(),
        kind: "serial".to_string(),
        status: "ongoing".to_string(),
        tags: Vec::new(),
        cover_asset_hash: None,
        support_links: Vec::new(),
        reading_options: Default::default(),
    }
}

fn sample_node(id: &str, slug: &str, sort: u32, hash: &str) -> ManifestNodeUpsert {
    ManifestNodeUpsert {
        node_id: id.to_string(),
        parent_id: None,
        kind: "chapter".to_string(),
        slug: slug.to_string(),
        title: slug.to_string(),
        sort_order: sort,
        word_count: 100,
        html_sha256: Some(hash.to_string()),
        html_bytes: Some(20),
        content_kind: None,
        pages_sha256: None,
        page_count: None,
        reading_mode: None,
        cover_offset: None,
        published_at: Some(1_800_000_000_000),
        updated_at: 1_800_000_000_000,
    }
}

fn sample_snap_node(
    id: &str,
    slug: &str,
    sort: u32,
    hash: &str,
    source: &str,
) -> SnapshotNodeSummary {
    SnapshotNodeSummary {
        node_id: id.to_string(),
        parent_id: None,
        kind: "chapter".to_string(),
        slug: slug.to_string(),
        title: slug.to_string(),
        sort_order: sort,
        word_count: 100,
        html_sha256: Some(hash.to_string()),
        html_bytes: Some(20),
        content_kind: "prose".to_string(),
        pages_sha256: None,
        page_count: 0,
        reading_mode: None,
        cover_offset: None,
        published_at: Some(1_800_000_000_000),
        updated_at: 1_800_000_000_000,
        source: source.to_string(),
    }
}

#[test]
fn five_guard_rebase_analyzer_covers_clean_and_all_refusal_guards() {
    let h1 = "a".repeat(64);
    let h2 = "b".repeat(64);
    let h3 = "c".repeat(64);

    let mut base_nodes = BTreeMap::new();
    base_nodes.insert("ch_1".to_string(), sample_node("ch_1", "ch-1", 0, &h1));
    let cache = LocalBaseCache {
        state: "published".to_string(),
        active_release_id: Some("rel_1".to_string()),
        metadata: Some(sample_meta("Book")),
        kalem_nodes: base_nodes.clone(),
    };

    let local_ops = PublishPreflightOps {
        upserts: vec![sample_node("ch_2", "ch-2", 1, &h2)],
        moves: Vec::new(),
        deletes: Vec::new(),
    };

    let clean_remote = SiteSnapshotResponse {
        site_id: "site_1".to_string(),
        site_generation: 2,
        state: "published".to_string(),
        active_release_id: Some("rel_2".to_string()),
        previous_release_id: Some("rel_1".to_string()),
        last_commit_release_kalem: Some("rel_2".to_string()),
        custom_domain: None,
        metadata: Some(sample_meta("Book")),
        nodes: vec![
            sample_snap_node("ch_1", "ch-1", 0, &h1, "kalem"),
            sample_snap_node("ch_3", "ch-3", 2, &h3, "kalem"),
        ],
        assets: Vec::new(),
        studio_node_count: 0,
    };
    assert!(matches!(
        analyze_stale_base_rebase(&cache, &clean_remote, &local_ops, ScopeKind::Chapter, 5000),
        RebaseOutcome::Clean(_)
    ));

    let mut offline_remote = clean_remote.clone();
    offline_remote.state = "unpublished".to_string();
    assert!(matches!(
        analyze_stale_base_rebase(
            &cache,
            &offline_remote,
            &local_ops,
            ScopeKind::Chapter,
            5000
        ),
        RebaseOutcome::Refused(RebaseRefusal::RemoteOfflineOrTakenDown { .. })
    ));

    let mut cold_cache = cache.clone();
    cold_cache.active_release_id = None;
    assert!(matches!(
        analyze_stale_base_rebase(
            &cold_cache,
            &clean_remote,
            &local_ops,
            ScopeKind::Chapter,
            5000
        ),
        RebaseOutcome::Refused(RebaseRefusal::UnhydratedLocalCache)
    ));

    let mut meta_remote = clean_remote.clone();
    meta_remote.metadata = Some(sample_meta("Renamed Remotely"));
    assert!(matches!(
        analyze_stale_base_rebase(&cache, &meta_remote, &local_ops, ScopeKind::Chapter, 5000),
        RebaseOutcome::Refused(RebaseRefusal::MetadataChanged)
    ));

    let mut clash_remote = clean_remote.clone();
    clash_remote
        .nodes
        .push(sample_snap_node("ch_2", "ch-2", 5, &h3, "kalem"));
    assert!(matches!(
        analyze_stale_base_rebase(&cache, &clash_remote, &local_ops, ScopeKind::Chapter, 5000),
        RebaseOutcome::Refused(RebaseRefusal::StructuralClash(_))
    ));

    let mut studio_collide = clean_remote.clone();
    studio_collide.nodes.push(sample_snap_node(
        "m_aaaaaaaaaaaaaaaa",
        "ch-2",
        9,
        &h3,
        "studio",
    ));
    studio_collide.studio_node_count = 1;
    assert!(matches!(
        analyze_stale_base_rebase(
            &cache,
            &studio_collide,
            &local_ops,
            ScopeKind::Chapter,
            5000
        ),
        RebaseOutcome::Refused(RebaseRefusal::DryRunConflict(_))
    ));

    let built_patch = build_minimal_ops(Some("rel_1"), &base_nodes, &base_nodes, false);
    assert_eq!(built_patch.mode, ReleaseMode::Patch);
    let built_full = build_minimal_ops(None, &BTreeMap::new(), &base_nodes, false);
    assert_eq!(built_full.mode, ReleaseMode::Full);
}
