use std::env;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use kalem_core::model::{CodexKind, MetaPatch, NodeKind};
use kalem_core::project::Project;
use kalem_core::publish_model::{
    PublishAuthMode, PublishCreateSiteInput, PublishRollbackOutcome, PublishRunInput,
    PublishRunOutcome,
};
use kalem_net::secret_store::MemorySecrets;
use kalem_publish::auth;
use kalem_publish::config;
use kalem_publish::engine::{
    create_site_remote, ensure_contract_012, run_publish_snapshot, validate_create_site_input,
    yaml_block_for_new_site,
};
use kalem_publish::http::PublishHttp;
use kalem_publish::publish_html::PublishProjectSnapshot;
use kalem_publish::rebase::run_rollback;
use kalem_publish_client::errors::{PublishApiError, PublishErrorCode};
use serde_json::json;
use zeroize::Zeroizing;

fn write_private_token(path: &Path, token: &str) {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path).expect("open private token file");
    file.write_all(token.as_bytes()).expect("write token");
}

const CANARY_CODEX: &str = "CANARY_PUB_CODEX_6N1X";
const CANARY_RESEARCH: &str = "CANARY_PUB_RESEARCH_4T7W";
const CANARY_UNSELECTED: &str = "CANARY_PUB_UNSELECTED_8Q2M";
const CANARY_COMPILE_OFF: &str = "CANARY_PUB_NOCOMPILE_3R9V";

fn parse_arg(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let api_base = parse_arg(&args, "--api-base").expect("--api-base required");
    assert!(
        api_base.starts_with("http://127.0.0.1:") || api_base.starts_with("http://localhost:"),
        "live_publish_driver only accepts loopback --api-base URLs"
    );
    let assertion = parse_arg(&args, "--assertion").expect("--assertion required");
    let work_dir = PathBuf::from(parse_arg(&args, "--work-dir").expect("--work-dir required"));
    let slug = parse_arg(&args, "--slug").unwrap_or_else(|| "cross-repo-book".into());
    let mode = parse_arg(&args, "--mode").unwrap_or_else(|| "publish-v1".into());
    let leak_canary = has_flag(&args, "--leak-canary");

    let proj_dir = work_dir.join("project");
    let app_data = work_dir.join("appdata");
    fs::create_dir_all(&app_data).expect("create appdata");

    let http = PublishHttp::new(api_base);
    let token_path = work_dir.join("token.txt");
    let meta_path = work_dir.join("driver-meta.json");

    if mode == "publish-v1" {
        assert!(
            !proj_dir.exists(),
            "publish-v1 requires a fresh work_dir without an existing project directory"
        );
        let mut project =
            Project::create(&proj_dir, "Harbour Fog Chronicles").expect("create project");
        let tree = project.binder_tree().expect("tree");
        let ms_id = tree.manuscript.id.clone();

        let ch1 = project
            .node_create(&ms_id, NodeKind::Folder, "Chapter One", None, None)
            .expect("ch1");
        let s1 = project
            .node_create(&ch1.id, NodeKind::Doc, "Opening Pier", None, None)
            .expect("s1");
        let s1_doc = project.doc_read(&s1.id).expect("read s1");
        let mut body1 =
            "PUBLIC_PROSE_V1_HARBOUR Beneath the {夜空|よぞら} lamps, the ferry waited.\n"
                .to_string();
        if leak_canary {
            body1.push_str(&format!("\nAccidental leak: {CANARY_CODEX}\n"));
        }
        project
            .doc_write(&s1.id, &body1, &s1_doc.hash)
            .expect("write s1");

        let s_hidden = project
            .node_create(&ch1.id, NodeKind::Doc, "Compile Off Note", None, None)
            .expect("s_hidden");
        let sh_doc = project.doc_read(&s_hidden.id).expect("read s_hidden");
        project
            .doc_write(
                &s_hidden.id,
                &format!("Hidden draft: {CANARY_COMPILE_OFF}\n"),
                &sh_doc.hash,
            )
            .expect("write s_hidden");
        project
            .doc_set_meta(
                &s_hidden.id,
                &MetaPatch {
                    compile: Some(Some(false)),
                    ..Default::default()
                },
            )
            .expect("set compile false");

        let ch2 = project
            .node_create(&ms_id, NodeKind::Folder, "Chapter Two Draft", None, None)
            .expect("ch2");
        let s2 = project
            .node_create(&ch2.id, NodeKind::Doc, "Unselected Scene", None, None)
            .expect("s2");
        let s2_doc = project.doc_read(&s2.id).expect("read s2");
        project
            .doc_write(
                &s2.id,
                &format!("Unselected chapter secret: {CANARY_UNSELECTED}\n"),
                &s2_doc.hash,
            )
            .expect("write s2");

        let codex = project
            .codex_create(CodexKind::Character, "Secret Character", &[], None)
            .expect("codex");
        let c_doc = project.doc_read(&codex.id).expect("read codex");
        project
            .doc_write(
                &codex.id,
                &format!("Codex secret: {CANARY_CODEX}\n"),
                &c_doc.hash,
            )
            .expect("write codex");

        fs::create_dir_all(proj_dir.join("research")).expect("research dir");
        fs::write(
            proj_dir.join("research/private.md"),
            format!("---\ntitle: Private Research\n---\n\nResearch secret: {CANARY_RESEARCH}\n"),
        )
        .expect("write research");

        ensure_contract_012(&http).expect("ensure_contract_012");
        let store = MemorySecrets::new("kalem-publish-driver");
        let raw_assert = Zeroizing::new(assertion);
        let acct = auth::exchange_assertion_and_store(
            &http,
            &store,
            &app_data,
            &raw_assert,
            None,
            PublishAuthMode::SyncLinked,
        )
        .expect("exchange_assertion_and_store");
        match http.auth_exchange(&raw_assert, None) {
            Err(PublishApiError::Api {
                status: 401,
                code: PublishErrorCode::InvalidAssertion,
                ..
            }) => {}
            Err(err) => panic!(
                "replaying a consumed Sync assertion MUST return 401 invalid_assertion, got: {err:?}"
            ),
            Ok(_) => panic!("replaying a consumed Sync assertion MUST fail, got Ok"),
        }
        let token = auth::load_token(&store)
            .expect("load token")
            .expect("stored token");
        write_private_token(&token_path, token.as_str());

        let create_input = PublishCreateSiteInput {
            slug: slug.clone(),
            title: "Harbour Fog Chronicles".into(),
            author: "Cross Repo Author".into(),
            lang: "en".into(),
            kind: "book".into(),
            subtitle: None,
            blurb: Some("Cross-repo verification book.".into()),
            status: None,
            tags: vec![],
            support_links: vec![],
            cover_path: None,
            chapter_ids: vec![ch1.id.clone()],
        };
        let validated =
            validate_create_site_input(&create_input).expect("validate_create_site_input");
        let site_summary =
            create_site_remote(&http, &token, &validated, &mut |_| {}).expect("create_site_remote");
        let block = yaml_block_for_new_site(&site_summary, &validated, &create_input);
        config::write_binding(
            &mut project,
            &block,
            Some(&validated.title),
            Some(&validated.author),
        )
        .expect("write_binding");
        let snap1 = PublishProjectSnapshot::from_project(&project).expect("snap1");
        let outcome = run_publish_snapshot(
            &http,
            &token,
            &snap1,
            &PublishRunInput {
                publish_node_ids: vec![ch1.id.clone()],
                remove_node_ids: vec![],
                confirm_bring_online: false,
            },
            5_000_000,
            &mut |_| {},
        );
        let (rel1, live_url) = match outcome {
            PublishRunOutcome::Published {
                release_id,
                live_url,
                ..
            } => (release_id, live_url),
            other => panic!("expected Published V1, got: {other:?}"),
        };
        let binding = config::read_binding(&snap1.project_file).expect("binding written");
        let meta = json!({
            "account_id": acct.account_id,
            "site_id": binding.site_id,
            "slug": binding.slug,
            "ch1_id": ch1.id,
            "s1_id": s1.id,
            "rel1": rel1,
            "live_url": live_url,
        });
        fs::write(&meta_path, serde_json::to_string_pretty(&meta).unwrap()).expect("write meta");
        println!("{}", serde_json::to_string(&meta).unwrap());
        project.close().expect("close");
        return;
    }

    let token = Zeroizing::new(fs::read_to_string(&token_path).expect("read token"));
    let meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&meta_path).expect("read meta"))
            .expect("parse meta");
    let site_id = meta["site_id"].as_str().expect("site_id").to_string();
    let ch1_id = meta["ch1_id"].as_str().expect("ch1_id").to_string();
    let s1_id = meta["s1_id"].as_str().expect("s1_id").to_string();

    let mut project = Project::open(&proj_dir).expect("reopen project");
    match mode.as_str() {
        "publish-v2" => {
            let cur = project.doc_read(&s1_id).expect("read s1");
            project
                .doc_write(
                    &s1_id,
                    "PUBLIC_PROSE_V2_REVISED The dawn ferry cleared the breakwater.\n",
                    &cur.hash,
                )
                .expect("write v2");
            let snap2 = PublishProjectSnapshot::from_project(&project).expect("snap2");
            let outcome = run_publish_snapshot(
                &http,
                &token,
                &snap2,
                &PublishRunInput {
                    publish_node_ids: vec![ch1_id],
                    remove_node_ids: vec![],
                    confirm_bring_online: false,
                },
                5_000_000,
                &mut |_| {},
            );
            match outcome {
                PublishRunOutcome::Published { release_id, .. } => {
                    println!(
                        "{}",
                        json!({ "mode": "publish-v2", "release_id": release_id })
                    );
                }
                other => panic!("expected Published V2, got: {other:?}"),
            }
        }
        "rollback" => {
            let snap = PublishProjectSnapshot::from_project(&project).expect("snap");
            let binding = config::read_binding(&snap.project_file).expect("binding");
            let rb = run_rollback(&http, &token, &proj_dir, &binding, true);
            match rb {
                PublishRollbackOutcome::RolledBack { release_id, .. } => {
                    println!(
                        "{}",
                        json!({ "mode": "rollback", "release_id": release_id })
                    );
                }
                other => panic!("expected RolledBack, got: {other:?}"),
            }
        }
        "unpublish" => {
            let site = http
                .unpublish_site(&token, &site_id)
                .expect("unpublish_site");
            println!("{}", json!({ "mode": "unpublish", "state": site.state }));
        }
        "republish" => {
            let snap = PublishProjectSnapshot::from_project(&project).expect("snap");
            let outcome = run_publish_snapshot(
                &http,
                &token,
                &snap,
                &PublishRunInput {
                    publish_node_ids: vec![ch1_id],
                    remove_node_ids: vec![],
                    confirm_bring_online: true,
                },
                5_000_000,
                &mut |_| {},
            );
            match outcome {
                PublishRunOutcome::Published { release_id, .. } => {
                    println!(
                        "{}",
                        json!({ "mode": "republish", "release_id": release_id })
                    );
                }
                other => panic!("expected Published on republish, got: {other:?}"),
            }
        }
        other => panic!("unknown mode: {other}"),
    }
    project.close().expect("close");
}
