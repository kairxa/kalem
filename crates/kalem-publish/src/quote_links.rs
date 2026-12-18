use std::collections::BTreeMap;
use std::path::Path;

use kalem_core::publish_model::{
    PublishDeleteQuoteLinkOutcome, PublishQuoteLinkInput, PublishQuoteLinkItem,
    PublishQuoteLinkOutcome, PublishQuoteLinkResult, PublishQuoteLinksListOutcome, PublishUiError,
};
use kalem_publish_client::errors::{PublishApiError, PublishErrorCode};
use kalem_publish_client::quote_extract::{CANONICAL_QUOTE_EXTRACT_V, find_canonical_quote_span};
use kalem_publish_client::wire::{
    CreateQuoteLinkRequest, CreateQuoteLinkResponse, QuoteLinkItemWire,
    contract_supports_quote_links,
};
use zeroize::Zeroizing;

use crate::browser::{check_quote_link_urls, is_valid_base32_id};
use crate::engine::{api_error_to_ui, refresh_snapshot, ui_error};
use crate::http::PublishHttp;
use crate::publish_html::PublishPlan;
use crate::state::{self, LocalPublishState};

#[must_use]
pub fn doc_chapter_id_map(
    plan: &PublishPlan,
    local_state: Option<&LocalPublishState>,
) -> BTreeMap<String, String> {
    let Some(st) = local_state else {
        return BTreeMap::new();
    };
    if st.state != "published" {
        return BTreeMap::new();
    }
    plan.doc_to_chapter
        .iter()
        .filter(|(_, ch_id)| {
            st.live_nodes
                .get(ch_id.as_str())
                .is_some_and(|n| n.html_sha256.is_some())
        })
        .map(|(doc_id, ch_id)| (doc_id.clone(), ch_id.clone()))
        .collect()
}

pub fn ensure_contract_019(http: &PublishHttp) -> Result<(), PublishUiError> {
    let meta = http
        .get_meta()
        .map_err(|e| api_error_to_ui(&e, Vec::new()))?;
    if !contract_supports_quote_links(&meta.contract) {
        return Err(ui_error(
            "quote_links_unsupported",
            "This Publish server does not support hosted quote links yet.",
            false,
        ));
    }
    Ok(())
}

fn validate_and_map_item(
    slug: &str,
    wire: QuoteLinkItemWire,
) -> Result<PublishQuoteLinkItem, PublishUiError> {
    if !check_quote_link_urls(
        slug,
        &wire.quote_id,
        &wire.node_id,
        &wire.url,
        &wire.chapter_url,
        &wire.image_url,
    ) {
        return Err(ui_error(
            "invalid_response",
            "Server returned an invalid quote link URL.",
            false,
        ));
    }
    Ok(PublishQuoteLinkItem {
        quote_id: wire.quote_id,
        node_id: wire.node_id,
        theme_id: wire.theme_id,
        quote_text: wire.quote_text,
        show_colophon: wire.show_colophon,
        url: wire.url,
        image_url: wire.image_url,
        chapter_url: wire.chapter_url,
        created_at: wire.created_at,
        updated_at: wire.updated_at,
    })
}

fn validate_and_map_create_resp(
    slug: &str,
    expected_node_id: &str,
    expected_quote_text: &str,
    wire: CreateQuoteLinkResponse,
) -> Result<PublishQuoteLinkResult, PublishUiError> {
    if wire.node_id != expected_node_id || wire.quote_text != expected_quote_text {
        return Err(ui_error(
            "invalid_response",
            "Server returned a quote link for a different passage.",
            false,
        ));
    }
    let reused = wire.reused;
    let item = validate_and_map_item(
        slug,
        QuoteLinkItemWire {
            quote_id: wire.quote_id,
            node_id: wire.node_id,
            theme_id: wire.theme_id,
            quote_text: wire.quote_text,
            show_colophon: wire.show_colophon,
            url: wire.url,
            image_url: wire.image_url,
            chapter_url: wire.chapter_url,
            created_at: wire.created_at,
            updated_at: wire.updated_at,
        },
    )?;
    Ok(PublishQuoteLinkResult { item, reused })
}

struct LoadedQuoteSource {
    html_sha256: String,
    canonical_text: String,
    from_cache: bool,
}

fn has_pending_publish_journal(project_root: &Path) -> bool {
    matches!(state::read_pending(project_root), Ok(Some(_)) | Err(_))
}

struct SourceFetchOpts {
    force_fetch: bool,
    allow_cache_write: bool,
}

fn load_or_fetch_canonical_source(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    site_id: &str,
    node_id: &str,
    local_state: &mut LocalPublishState,
    opts: SourceFetchOpts,
) -> Result<LoadedQuoteSource, PublishUiError> {
    if !opts.force_fetch
        && let Some(node) = local_state.live_nodes.get(node_id)
        && let Some(html_sha) = node.html_sha256.as_ref()
        && node.cached_canonical_quote_version == Some(CANONICAL_QUOTE_EXTRACT_V)
        && let Some(text) = node.cached_canonical_quote_text.as_ref()
    {
        return Ok(LoadedQuoteSource {
            html_sha256: html_sha.clone(),
            canonical_text: text.clone(),
            from_cache: true,
        });
    }

    let source = http
        .get_quote_source(token, site_id, node_id)
        .map_err(|e| api_error_to_ui(&e, Vec::new()))?;
    if source.extract_version != CANONICAL_QUOTE_EXTRACT_V || source.node_id != node_id {
        return Err(ui_error(
            "invalid_response",
            "Server returned an unsupported quote source version.",
            false,
        ));
    }

    if opts.allow_cache_write
        && let Some(node) = local_state.live_nodes.get_mut(node_id)
        && node.html_sha256.as_deref() == Some(source.html_sha256.as_str())
    {
        node.cached_canonical_quote_text = Some(source.canonical_text.clone());
        node.cached_canonical_quote_version = Some(source.extract_version);
        if let Err(e) = state::write_state(project_root, local_state) {
            kalem_core::log(&format!(
                "publish: failed to persist canonical quote cache: {e}"
            ));
        }
    }
    Ok(LoadedQuoteSource {
        html_sha256: source.html_sha256,
        canonical_text: source.canonical_text,
        from_cache: false,
    })
}

struct QuoteLinkSource<'a> {
    node_id: &'a str,
    html_sha256: &'a str,
    canonical_text: &'a str,
}

fn submit_quote_link_attempt(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    slug: &str,
    site_id: &str,
    source: &QuoteLinkSource<'_>,
    input: &PublishQuoteLinkInput,
) -> Result<PublishQuoteLinkResult, PublishApiError> {
    let Some(span) = find_canonical_quote_span(source.canonical_text, &input.quote_text) else {
        return Err(PublishApiError::Api {
            status: 409,
            code: PublishErrorCode::QuoteNotPublished,
            details: None,
            retry_after_secs: None,
        });
    };

    let req = CreateQuoteLinkRequest {
        node_id: source.node_id.to_string(),
        expected_html_sha256: source.html_sha256.to_string(),
        extract_version: CANONICAL_QUOTE_EXTRACT_V,
        start: span.start_utf16,
        length: span.length_utf16,
        expected_quote_sha256: span.quote_sha256,
        theme_id: input.theme_id.clone(),
        show_colophon: input.show_colophon,
    };
    let resp = http.create_quote_link(token, site_id, &req)?;
    validate_and_map_create_resp(slug, source.node_id, &span.quote_text, resp)
        .map_err(|e| PublishApiError::InvalidResponse(e.message))
}

struct QuoteRetryCtx<'a> {
    project_root: &'a Path,
    site_id: &'a str,
    slug: &'a str,
    node_id: &'a str,
    refresh_first: bool,
    allow_cache_write: bool,
}

fn retry_quote_link_with_fresh_source(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    ctx: &QuoteRetryCtx<'_>,
    local_state: &mut LocalPublishState,
    input: &PublishQuoteLinkInput,
) -> PublishQuoteLinkOutcome {
    if ctx.refresh_first && ctx.allow_cache_write {
        match refresh_snapshot(http, token, ctx.project_root, ctx.site_id) {
            Ok(st) => *local_state = st,
            Err(e) => {
                return PublishQuoteLinkOutcome::Error {
                    error: api_error_to_ui(&e, Vec::new()),
                };
            }
        }
    }
    let fresh = match load_or_fetch_canonical_source(
        http,
        token,
        ctx.project_root,
        ctx.site_id,
        ctx.node_id,
        local_state,
        SourceFetchOpts {
            force_fetch: true,
            allow_cache_write: ctx.allow_cache_write,
        },
    ) {
        Ok(src) => src,
        Err(error) => return PublishQuoteLinkOutcome::Error { error },
    };
    match submit_quote_link_attempt(
        http,
        token,
        ctx.slug,
        ctx.site_id,
        &QuoteLinkSource {
            node_id: ctx.node_id,
            html_sha256: &fresh.html_sha256,
            canonical_text: &fresh.canonical_text,
        },
        input,
    ) {
        Ok(result) => PublishQuoteLinkOutcome::Created { result },
        Err(e) => PublishQuoteLinkOutcome::Error {
            error: api_error_to_ui(&e, Vec::new()),
        },
    }
}

pub fn create_quote_link_for_doc(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    project_root: &Path,
    site_id: &str,
    slug: &str,
    plan: &PublishPlan,
    input: &PublishQuoteLinkInput,
) -> PublishQuoteLinkOutcome {
    let mut local_state = match state::read_state(project_root) {
        Ok(Some(st)) if st.site_id == site_id => st,
        Ok(_) => {
            return PublishQuoteLinkOutcome::Error {
                error: ui_error(
                    "quote_not_published",
                    "Publish this chapter before creating a hosted quote link.",
                    false,
                ),
            };
        }
        Err(e) => {
            return PublishQuoteLinkOutcome::Error {
                error: ui_error("corrupt_state", &e.to_string(), false),
            };
        }
    };

    let doc_map = doc_chapter_id_map(plan, Some(&local_state));
    let Some(node_id) = doc_map.get(&input.doc_id).cloned() else {
        return PublishQuoteLinkOutcome::Error {
            error: ui_error(
                "quote_not_published",
                "Publish this chapter before creating a hosted quote link.",
                false,
            ),
        };
    };

    if let Err(error) = ensure_contract_019(http) {
        return PublishQuoteLinkOutcome::Error { error };
    }

    let allow_cache_write = !has_pending_publish_journal(project_root);
    let source = match load_or_fetch_canonical_source(
        http,
        token,
        project_root,
        site_id,
        &node_id,
        &mut local_state,
        SourceFetchOpts {
            force_fetch: false,
            allow_cache_write,
        },
    ) {
        Ok(src) => src,
        Err(error) => return PublishQuoteLinkOutcome::Error { error },
    };

    match submit_quote_link_attempt(
        http,
        token,
        slug,
        site_id,
        &QuoteLinkSource {
            node_id: &node_id,
            html_sha256: &source.html_sha256,
            canonical_text: &source.canonical_text,
        },
        input,
    ) {
        Ok(result) => PublishQuoteLinkOutcome::Created { result },
        Err(PublishApiError::Api {
            code: PublishErrorCode::QuoteNotPublished,
            ..
        }) if source.from_cache => retry_quote_link_with_fresh_source(
            http,
            token,
            &QuoteRetryCtx {
                project_root,
                site_id,
                slug,
                node_id: &node_id,
                refresh_first: false,
                allow_cache_write,
            },
            &mut local_state,
            input,
        ),
        Err(PublishApiError::Api {
            code: PublishErrorCode::StaleBase,
            ..
        }) => retry_quote_link_with_fresh_source(
            http,
            token,
            &QuoteRetryCtx {
                project_root,
                site_id,
                slug,
                node_id: &node_id,
                refresh_first: true,
                allow_cache_write,
            },
            &mut local_state,
            input,
        ),
        Err(e) => PublishQuoteLinkOutcome::Error {
            error: api_error_to_ui(&e, Vec::new()),
        },
    }
}

pub fn list_quote_links_for_site(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    site_id: &str,
    slug: &str,
) -> PublishQuoteLinksListOutcome {
    if let Err(error) = ensure_contract_019(http) {
        return PublishQuoteLinksListOutcome::Error { error };
    }
    let resp = match http.list_quote_links(token, site_id) {
        Ok(r) => r,
        Err(e) => {
            return PublishQuoteLinksListOutcome::Error {
                error: api_error_to_ui(&e, Vec::new()),
            };
        }
    };
    let mut items = Vec::with_capacity(resp.quote_links.len());
    for wire in resp.quote_links {
        match validate_and_map_item(slug, wire) {
            Ok(item) => items.push(item),
            Err(error) => return PublishQuoteLinksListOutcome::Error { error },
        }
    }
    PublishQuoteLinksListOutcome::Loaded { items }
}

pub fn delete_quote_link_for_site(
    http: &PublishHttp,
    token: &Zeroizing<String>,
    site_id: &str,
    quote_id: &str,
) -> PublishDeleteQuoteLinkOutcome {
    if !is_valid_base32_id(quote_id) {
        return PublishDeleteQuoteLinkOutcome::Error {
            error: ui_error("invalid", "Invalid quote link identifier.", false),
        };
    }
    if let Err(error) = ensure_contract_019(http) {
        return PublishDeleteQuoteLinkOutcome::Error { error };
    }
    match http.delete_quote_link(token, site_id, quote_id) {
        Ok(()) => PublishDeleteQuoteLinkOutcome::Deleted,
        Err(PublishApiError::Api {
            status: 404,
            code: PublishErrorCode::NotFound,
            ..
        }) => PublishDeleteQuoteLinkOutcome::Deleted,
        Err(e) => PublishDeleteQuoteLinkOutcome::Error {
            error: api_error_to_ui(&e, Vec::new()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    use super::*;
    use crate::publish_html::PUBLISH_COMPILER_VERSION;
    use crate::state::LiveNodeCache;
    use kalem_publish_client::sha256_hex;

    fn start_mock_server(
        responses: Vec<(u16, String)>,
    ) -> (String, Arc<Mutex<Vec<String>>>, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = Arc::new(Mutex::new(Vec::new()));
        let captured_bg = Arc::clone(&captured);
        let handle = thread::spawn(move || {
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                captured_bg
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf[..n]).to_string());
                let status_line = match status {
                    200 => "200 OK",
                    201 => "201 Created",
                    204 => "204 No Content",
                    404 => "404 Not Found",
                    409 => "409 Conflict",
                    _ => "500 Internal Server Error",
                };
                let resp = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), captured, handle)
    }

    fn meta_json(contract: &str) -> String {
        format!(
            r#"{{"api":1,"contract":"{contract}","minClient":"0.1.0","blockedClients":[],"limits":{{"free":{{"maxSites":1,"maxStorageBytes":1000,"maxHeldBytes":1000,"maxHtmlBytes":1000,"maxAssetBytes":1000,"maxNodesPerSite":10,"maxAssetsPerSite":10,"maxPagesPerChapter":10,"maxPageBytes":1000,"maxExtraPages":5,"maxCommitsPerDay":5,"maxPreflightsPerDay":5,"maxBlobPutsPerDay":5,"maxCustomDomainsPerSite":0}},"paid":{{"maxSites":5,"maxStorageBytes":5000,"maxHeldBytes":5000,"maxHtmlBytes":1000,"maxAssetBytes":1000,"maxNodesPerSite":50,"maxAssetsPerSite":50,"maxPagesPerChapter":50,"maxPageBytes":1000,"maxExtraPages":10,"maxCommitsPerDay":50,"maxPreflightsPerDay":50,"maxBlobPutsPerDay":50,"maxCustomDomainsPerSite":1}}}}}}"#
        )
    }

    fn seed_local_state(root: &Path, site_id: &str, html_sha: &str) -> PublishPlan {
        let mut live_nodes = BTreeMap::new();
        live_nodes.insert(
            "ch_1".to_string(),
            LiveNodeCache {
                node_id: "ch_1".to_string(),
                parent_id: None,
                kind: "chapter".to_string(),
                slug: "ch-1".to_string(),
                title: "Chapter One".to_string(),
                sort_order: 0,
                word_count: 10,
                html_sha256: Some(html_sha.to_string()),
                html_bytes: Some(64),
                published_at: Some(100),
                updated_at: 100,
                asset_hashes: Vec::new(),
                cached_plain_text: None,
                cached_canonical_quote_text: None,
                cached_canonical_quote_version: None,
            },
        );
        let st = LocalPublishState {
            schema_v: 1,
            compiler_version: PUBLISH_COMPILER_VERSION,
            site_id: site_id.to_string(),
            site_generation: 1,
            state: "published".to_string(),
            active_release_id: Some("rel_1".to_string()),
            previous_release_id: None,
            last_commit_release_kalem: Some("rel_1".to_string()),
            custom_domain: None,
            last_synced_at: 100,
            etag: None,
            studio_node_count: 0,
            live_metadata: None,
            live_nodes,
            live_assets: BTreeMap::new(),
        };
        state::write_state(root, &st).unwrap();
        let mut doc_to_chapter = HashMap::new();
        doc_to_chapter.insert("scene_1".to_string(), "ch_1".to_string());
        PublishPlan {
            doc_to_chapter,
            ..PublishPlan::default()
        }
    }

    #[test]
    fn unpublished_canary_never_crosses_network() {
        let tmp = tempfile::tempdir().unwrap();
        let site_id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let sha = sha256_hex(b"<p>Published line only.</p>");
        let plan = seed_local_state(tmp.path(), site_id, &sha);
        let source_body = format!(
            r#"{{"nodeId":"ch_1","htmlSha256":"{sha}","canonicalText":"Published line only.","extractVersion":1}}"#
        );
        let (base, captured, handle) =
            start_mock_server(vec![(200, meta_json("0.19")), (200, source_body)]);
        let http = PublishHttp::new(base);
        let token = Zeroizing::new("kp1_test_token".to_string());
        let canary = "SECRET_UNPUBLISHED_CANARY_999";

        let out = create_quote_link_for_doc(
            &http,
            &token,
            tmp.path(),
            site_id,
            "my-novel",
            &plan,
            &PublishQuoteLinkInput {
                doc_id: "scene_1".to_string(),
                quote_text: canary.to_string(),
                theme_id: "paper".to_string(),
                show_colophon: true,
            },
        );
        handle.join().unwrap();

        match out {
            PublishQuoteLinkOutcome::Error { error } => {
                assert_eq!(error.code, "quote_not_published")
            }
            other => panic!("expected quote_not_published, got {other:?}"),
        }
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 2);
        for req in reqs.iter() {
            assert!(!req.contains(canary), "canary leaked on wire: {req}");
        }
    }

    #[test]
    fn rejects_server_below_contract_019() {
        let tmp = tempfile::tempdir().unwrap();
        let site_id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let sha = sha256_hex(b"<p>Published line.</p>");
        let plan = seed_local_state(tmp.path(), site_id, &sha);
        let (base, _, handle) = start_mock_server(vec![(200, meta_json("0.18"))]);
        let http = PublishHttp::new(base);
        let token = Zeroizing::new("kp1_test_token".to_string());

        let out = create_quote_link_for_doc(
            &http,
            &token,
            tmp.path(),
            site_id,
            "my-novel",
            &plan,
            &PublishQuoteLinkInput {
                doc_id: "scene_1".to_string(),
                quote_text: "Published line.".to_string(),
                theme_id: "paper".to_string(),
                show_colophon: true,
            },
        );
        handle.join().unwrap();

        match out {
            PublishQuoteLinkOutcome::Error { error } => {
                assert_eq!(error.code, "quote_links_unsupported")
            }
            other => panic!("expected quote_links_unsupported, got {other:?}"),
        }
    }

    #[test]
    fn rejects_spoofed_urls_from_server() {
        let tmp = tempfile::tempdir().unwrap();
        let site_id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let sha = sha256_hex(b"<p>Published line.</p>");
        let plan = seed_local_state(tmp.path(), site_id, &sha);
        let source_body = format!(
            r#"{{"nodeId":"ch_1","htmlSha256":"{sha}","canonicalText":"Published line.","extractVersion":1}}"#
        );
        let spoofed_resp = r#"{"quoteId":"bbbbbbbbbbbbbbbbbbbbbbbbba","nodeId":"ch_1","themeId":"paper","quoteText":"Published line.","showColophon":true,"url":"https://evil.example/q/bbbbbbbbbbbbbbbbbbbbbbbbba","imageUrl":"https://my-novel.kalem.page/_quotes/bbbbbbbbbbbbbbbbbbbbbbbbba.png","chapterUrl":"https://my-novel.kalem.page/c/ch_1","createdAt":100,"updatedAt":100,"reused":false}"#
            .to_string();
        let (base, _, handle) = start_mock_server(vec![
            (200, meta_json("0.19")),
            (200, source_body),
            (201, spoofed_resp),
        ]);
        let http = PublishHttp::new(base);
        let token = Zeroizing::new("kp1_test_token".to_string());

        let out = create_quote_link_for_doc(
            &http,
            &token,
            tmp.path(),
            site_id,
            "my-novel",
            &plan,
            &PublishQuoteLinkInput {
                doc_id: "scene_1".to_string(),
                quote_text: "Published line.".to_string(),
                theme_id: "paper".to_string(),
                show_colophon: true,
            },
        );
        handle.join().unwrap();

        match out {
            PublishQuoteLinkOutcome::Error { error } => assert_eq!(error.code, "invalid_response"),
            other => panic!("expected invalid_response, got {other:?}"),
        }
    }

    #[test]
    fn quote_source_newer_hash_preserves_local_snapshot_hash_and_clash_detection() {
        use kalem_publish_client::patch::{
            LocalBaseCache, RebaseOutcome, RebaseRefusal, analyze_stale_base_rebase,
        };
        use kalem_publish_client::wire::{
            ManifestNodeUpsert, PublishPreflightOps, ScopeKind, SiteSnapshotResponse,
        };

        let tmp = tempfile::tempdir().unwrap();
        let site_id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let sha_v1 = sha256_hex(b"<p>Version one line.</p>");
        let sha_v2 = sha256_hex(b"<p>Version two line.</p>");
        let sha_local = sha256_hex(b"<p>Local draft line.</p>");
        let plan = seed_local_state(tmp.path(), site_id, &sha_v1);

        let source_v2 = format!(
            r#"{{"nodeId":"ch_1","htmlSha256":"{sha_v2}","canonicalText":"Version two line.","extractVersion":1}}"#
        );
        let (base, _, handle) = start_mock_server(vec![(200, meta_json("0.19")), (200, source_v2)]);
        let http = PublishHttp::new(base);
        let token = Zeroizing::new("kp1_test_token".to_string());

        let out = create_quote_link_for_doc(
            &http,
            &token,
            tmp.path(),
            site_id,
            "my-novel",
            &plan,
            &PublishQuoteLinkInput {
                doc_id: "scene_1".to_string(),
                quote_text: "Not present".to_string(),
                theme_id: "paper".to_string(),
                show_colophon: true,
            },
        );
        handle.join().unwrap();
        assert!(matches!(out, PublishQuoteLinkOutcome::Error { .. }));

        let after = state::read_state(tmp.path()).unwrap().unwrap();
        let node = after.live_nodes.get("ch_1").unwrap();
        assert_eq!(node.html_sha256.as_deref(), Some(sha_v1.as_str()));
        assert!(node.cached_canonical_quote_text.is_none());

        let local_cache = LocalBaseCache {
            state: after.state.clone(),
            active_release_id: after.active_release_id.clone(),
            metadata: None,
            kalem_nodes: after
                .live_nodes
                .values()
                .map(|n| {
                    (
                        n.node_id.clone(),
                        ManifestNodeUpsert {
                            node_id: n.node_id.clone(),
                            parent_id: n.parent_id.clone(),
                            kind: n.kind.clone(),
                            slug: n.slug.clone(),
                            title: n.title.clone(),
                            sort_order: n.sort_order,
                            word_count: n.word_count,
                            html_sha256: n.html_sha256.clone(),
                            html_bytes: n.html_bytes,
                            content_kind: None,
                            pages_sha256: None,
                            page_count: None,
                            reading_mode: None,
                            cover_offset: None,
                            published_at: n.published_at,
                            updated_at: n.updated_at,
                        },
                    )
                })
                .collect(),
        };
        let remote: SiteSnapshotResponse = serde_json::from_str(&format!(
            r#"{{"siteId":"{site_id}","siteGeneration":2,"state":"published","activeReleaseId":"rel_2","previousReleaseId":"rel_1","lastCommitReleaseKalem":"rel_2","nodes":[{{"nodeId":"ch_1","parentId":null,"kind":"chapter","slug":"ch-1","title":"Chapter One","sortOrder":0,"wordCount":10,"htmlSha256":"{sha_v2}","htmlBytes":64,"publishedAt":200,"updatedAt":200,"source":"kalem"}}],"assets":[],"studioNodeCount":0}}"#
        ))
        .unwrap();
        let ops = PublishPreflightOps {
            upserts: vec![ManifestNodeUpsert {
                node_id: "ch_1".to_string(),
                parent_id: None,
                kind: "chapter".to_string(),
                slug: "ch-1".to_string(),
                title: "Chapter One".to_string(),
                sort_order: 0,
                word_count: 10,
                html_sha256: Some(sha_local),
                html_bytes: Some(64),
                content_kind: None,
                pages_sha256: None,
                page_count: None,
                reading_mode: None,
                cover_offset: None,
                published_at: None,
                updated_at: 250,
            }],
            moves: Vec::new(),
            deletes: Vec::new(),
        };
        let rebase = analyze_stale_base_rebase(&local_cache, &remote, &ops, ScopeKind::Book, 50);
        assert!(matches!(
            rebase,
            RebaseOutcome::Refused(RebaseRefusal::StructuralClash(_))
        ));
    }

    #[test]
    fn refreshes_stale_cached_canonical_text_and_handles_delete_404_idempotently() {
        let tmp = tempfile::tempdir().unwrap();
        let site_id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let quote_id = "bbbbbbbbbbbbbbbbbbbbbbbbba";
        let sha_v1 = sha256_hex(b"<p>Old line.</p>");
        let sha_v2 = sha256_hex(b"<p>Newly published line.</p>");
        let plan = seed_local_state(tmp.path(), site_id, &sha_v1);
        let mut st = state::read_state(tmp.path()).unwrap().unwrap();
        let node = st.live_nodes.get_mut("ch_1").unwrap();
        node.cached_canonical_quote_text = Some("Old line.".to_string());
        node.cached_canonical_quote_version = Some(CANONICAL_QUOTE_EXTRACT_V);
        state::write_state(tmp.path(), &st).unwrap();

        let source_v2 = format!(
            r#"{{"nodeId":"ch_1","htmlSha256":"{sha_v2}","canonicalText":"Newly published line.","extractVersion":1}}"#
        );
        let created_resp = format!(
            r#"{{"quoteId":"{quote_id}","nodeId":"ch_1","themeId":"paper","quoteText":"Newly published line.","showColophon":true,"url":"https://my-novel.kalem.page/q/{quote_id}","imageUrl":"https://my-novel.kalem.page/_quotes/{quote_id}.png","chapterUrl":"https://my-novel.kalem.page/c/ch_1","createdAt":100,"updatedAt":100,"reused":false}}"#
        );
        let (base, _, handle) = start_mock_server(vec![
            (200, meta_json("0.19")),
            (200, source_v2),
            (201, created_resp),
            (200, meta_json("0.19")),
            (404, r#"{"error":"not_found"}"#.to_string()),
        ]);
        let http = PublishHttp::new(base);
        let token = Zeroizing::new("kp1_test_token".to_string());

        let out = create_quote_link_for_doc(
            &http,
            &token,
            tmp.path(),
            site_id,
            "my-novel",
            &plan,
            &PublishQuoteLinkInput {
                doc_id: "scene_1".to_string(),
                quote_text: "Newly published line.".to_string(),
                theme_id: "paper".to_string(),
                show_colophon: true,
            },
        );
        match out {
            PublishQuoteLinkOutcome::Created { result } => {
                assert_eq!(result.item.quote_id, quote_id);
                assert!(!result.reused);
            }
            other => panic!("expected Created, got {other:?}"),
        }

        let del = delete_quote_link_for_site(&http, &token, site_id, quote_id);
        handle.join().unwrap();
        assert!(matches!(del, PublishDeleteQuoteLinkOutcome::Deleted));
    }

    #[test]
    fn preserves_state_under_pending_journal_and_retries_stale_base() {
        let tmp = tempfile::tempdir().unwrap();
        let site_id = "aaaaaaaaaaaaaaaaaaaaaaaaaa";
        let quote_id = "ccccccccccccccccccccccccca";
        let sha_v1 = sha256_hex(b"<p>Shared line.</p>");
        let sha_v2 = sha256_hex(b"<p>Shared line. Extra.</p>");
        let plan = seed_local_state(tmp.path(), site_id, &sha_v1);
        let pending_file = state::pending_path(tmp.path());
        std::fs::create_dir_all(pending_file.parent().unwrap()).unwrap();
        std::fs::write(&pending_file, b"{corrupt").unwrap();

        let src_v1 = format!(
            r#"{{"nodeId":"ch_1","htmlSha256":"{sha_v1}","canonicalText":"Shared line.","extractVersion":1}}"#
        );
        let src_v2 = format!(
            r#"{{"nodeId":"ch_1","htmlSha256":"{sha_v2}","canonicalText":"Shared line. Extra.","extractVersion":1}}"#
        );
        let created = format!(
            r#"{{"quoteId":"{quote_id}","nodeId":"ch_1","themeId":"paper","quoteText":"Shared line.","showColophon":true,"url":"https://my-novel.kalem.page/q/{quote_id}","imageUrl":"https://my-novel.kalem.page/_quotes/{quote_id}.png","chapterUrl":"https://my-novel.kalem.page/c/ch_1","createdAt":100,"updatedAt":100,"reused":false}}"#
        );
        let (base, _, handle) = start_mock_server(vec![
            (200, meta_json("0.19")),
            (200, src_v1),
            (409, r#"{"error":"stale_base"}"#.to_string()),
            (200, src_v2),
            (201, created),
        ]);
        let http = PublishHttp::new(base);
        let token = Zeroizing::new("kp1_test_token".to_string());

        let out = create_quote_link_for_doc(
            &http,
            &token,
            tmp.path(),
            site_id,
            "my-novel",
            &plan,
            &PublishQuoteLinkInput {
                doc_id: "scene_1".to_string(),
                quote_text: "Shared line.".to_string(),
                theme_id: "paper".to_string(),
                show_colophon: true,
            },
        );
        handle.join().unwrap();
        assert!(matches!(out, PublishQuoteLinkOutcome::Created { .. }));
        let st_after = state::read_state(tmp.path()).unwrap().unwrap();
        let node = st_after.live_nodes.get("ch_1").unwrap();
        assert_eq!(node.html_sha256.as_deref(), Some(sha_v1.as_str()));
        assert!(node.cached_canonical_quote_text.is_none());
    }
}
