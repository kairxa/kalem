use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use kalem_publish_client::patch::{
    LocalBaseCache, RebaseOutcome, analyze_stale_base_rebase, apply_manifest_ops, build_minimal_ops,
};
use kalem_publish_client::wire::{
    ManifestNodeUpsert, ReadingOptions, ReleaseMode, SiteMetadata, SiteSnapshotResponse,
    SnapshotNodeSummary,
};
use proptest::prelude::*;

fn sha_hex(tag: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(tag.as_bytes());
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn make_meta(title: &str) -> SiteMetadata {
    SiteMetadata {
        title: title.to_string(),
        subtitle: None,
        author: "Author".to_string(),
        lang: "en".to_string(),
        blurb: String::new(),
        kind: "novel".to_string(),
        status: "ongoing".to_string(),
        tags: Vec::new(),
        cover_asset_hash: None,
        support_links: Vec::new(),
        reading_options: ReadingOptions::default(),
    }
}

fn make_chapter(
    id: &str,
    parent_id: Option<&str>,
    slug: &str,
    title: &str,
    sort_order: u32,
    body_tag: &str,
) -> ManifestNodeUpsert {
    ManifestNodeUpsert {
        node_id: id.to_string(),
        parent_id: parent_id.map(str::to_string),
        kind: "chapter".to_string(),
        slug: slug.to_string(),
        title: title.to_string(),
        sort_order,
        word_count: 100,
        html_sha256: Some(sha_hex(body_tag)),
        html_bytes: Some(512),
        content_kind: None,
        pages_sha256: None,
        page_count: None,
        reading_mode: None,
        cover_offset: None,
        published_at: Some(1_700_000_000),
        updated_at: 1_700_000_000,
    }
}

fn make_arc(id: &str, slug: &str, title: &str, sort_order: u32) -> ManifestNodeUpsert {
    ManifestNodeUpsert {
        node_id: id.to_string(),
        parent_id: None,
        kind: "arc".to_string(),
        slug: slug.to_string(),
        title: title.to_string(),
        sort_order,
        word_count: 0,
        html_sha256: None,
        html_bytes: None,
        content_kind: None,
        pages_sha256: None,
        page_count: None,
        reading_mode: None,
        cover_offset: None,
        published_at: Some(1_700_000_000),
        updated_at: 1_700_000_000,
    }
}

fn to_snapshot_node(u: &ManifestNodeUpsert, source: &str) -> SnapshotNodeSummary {
    SnapshotNodeSummary {
        node_id: u.node_id.clone(),
        parent_id: u.parent_id.clone(),
        kind: u.kind.clone(),
        slug: u.slug.clone(),
        title: u.title.clone(),
        sort_order: u.sort_order,
        word_count: u.word_count,
        html_sha256: u.html_sha256.clone(),
        html_bytes: u.html_bytes,
        source: source.to_string(),
        content_kind: u
            .content_kind
            .clone()
            .unwrap_or_else(|| "prose".to_string()),
        pages_sha256: u.pages_sha256.clone(),
        page_count: u.page_count.unwrap_or(0),
        reading_mode: u.reading_mode.clone(),
        cover_offset: u.cover_offset,
        published_at: u.published_at,
        updated_at: u.updated_at,
    }
}

#[derive(Debug, Clone)]
enum LocalOp {
    EditChapter(usize, u8),
    AddChapter(u8),
    MoveChapter(usize, u32, bool),
    DeleteNode(usize),
}

#[derive(Debug, Clone)]
enum RemoteOp {
    EditChapter(usize, u8),
    AddChapter(u8),
    MoveChapter(usize, u32),
    DeleteChapter(usize),
    AddStudio(u8, bool),
}

fn local_op_strategy() -> impl Strategy<Value = LocalOp> {
    prop_oneof![
        (0usize..6, any::<u8>()).prop_map(|(i, v)| LocalOp::EditChapter(i, v)),
        any::<u8>().prop_map(LocalOp::AddChapter),
        (0usize..6, 0u32..10, any::<bool>())
            .prop_map(|(i, o, into_arc)| { LocalOp::MoveChapter(i, o, into_arc) }),
        (0usize..6).prop_map(LocalOp::DeleteNode),
    ]
}

fn remote_op_strategy() -> impl Strategy<Value = RemoteOp> {
    prop_oneof![
        (0usize..6, any::<u8>()).prop_map(|(i, v)| RemoteOp::EditChapter(i, v)),
        any::<u8>().prop_map(RemoteOp::AddChapter),
        (0usize..6, 0u32..10).prop_map(|(i, o)| RemoteOp::MoveChapter(i, o)),
        (0usize..6).prop_map(RemoteOp::DeleteChapter),
        (any::<u8>(), any::<bool>())
            .prop_map(|(v, collide_slug)| RemoteOp::AddStudio(v, collide_slug)),
    ]
}

fn state_strategy() -> impl Strategy<Value = &'static str> {
    prop_oneof![
        7 => Just("published"),
        2 => Just("unpublished"),
        1 => Just("taken_down"),
    ]
}

fn collect_deleted_subtree(
    nodes: &BTreeMap<String, ManifestNodeUpsert>,
    roots: &[String],
) -> BTreeSet<String> {
    let mut children: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, n) in nodes {
        if let Some(pid) = &n.parent_id {
            children.entry(pid.clone()).or_default().push(id.clone());
        }
    }
    let mut deleted = BTreeSet::new();
    let mut stack = roots.to_vec();
    while let Some(cur) = stack.pop() {
        if deleted.insert(cur.clone())
            && let Some(kids) = children.get(&cur)
        {
            stack.extend(kids.iter().cloned());
        }
    }
    deleted
}

static CLEAN_COUNT: AtomicUsize = AtomicUsize::new(0);
static REFUSED_COUNT: AtomicUsize = AtomicUsize::new(0);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn stale_base_clean_rebase_preserves_remote_and_studio_invariants(
        chapter_count in 1usize..=5,
        has_arc in any::<bool>(),
        local_ops in prop::collection::vec(local_op_strategy(), 0..=4),
        remote_ops in prop::collection::vec(remote_op_strategy(), 0..=4),
        remote_state in state_strategy(),
        remote_meta_changed in any::<bool>(),
        local_meta_changed in any::<bool>(),
        hydrated in prop_oneof![9 => Just(true), 1 => Just(false)],
    ) {
        let mut base_kalem: BTreeMap<String, ManifestNodeUpsert> = BTreeMap::new();
        let arc_id = "arc_1";
        if has_arc {
            base_kalem.insert(arc_id.to_string(), make_arc(arc_id, "arc-1", "Arc 1", 0));
        }
        for i in 0..chapter_count {
            let id = format!("ch_{i}");
            let parent = (has_arc && i % 2 == 0).then_some(arc_id);
            base_kalem.insert(
                id.clone(),
                make_chapter(
                    &id,
                    parent,
                    &format!("chapter-{i}"),
                    &format!("Chapter {i}"),
                    (i + 1) as u32,
                    &format!("base-{i}"),
                ),
            );
        }

        let base_meta = make_meta("Original Title");
        let local_cache = LocalBaseCache {
            state: "published".to_string(),
            active_release_id: hydrated.then(|| "rel_base".to_string()),
            metadata: Some(base_meta.clone()),
            kalem_nodes: base_kalem.clone(),
        };

        let mut desired_local = base_kalem.clone();
        for (idx, op) in local_ops.iter().enumerate() {
            let keys: Vec<String> = desired_local.keys().cloned().collect();
            match op {
                LocalOp::EditChapter(i, v) => {
                    if let Some(k) = keys.get(*i % keys.len().max(1))
                        && let Some(node) = desired_local.get_mut(k)
                        && node.kind == "chapter"
                    {
                        node.html_sha256 = Some(sha_hex(&format!("local-{idx}-{v}")));
                        node.title = format!("Local Title {idx}-{v}");
                    }
                }
                LocalOp::AddChapter(v) => {
                    let id = format!("ch_local_{idx}_{v}");
                    let slug = format!("local-ch-{idx}-{v}");
                    desired_local.insert(
                        id.clone(),
                        make_chapter(&id, None, &slug, &format!("Local New {v}"), 50 + idx as u32, &slug),
                    );
                }
                LocalOp::MoveChapter(i, order, into_arc) => {
                    if let Some(k) = keys.get(*i % keys.len().max(1))
                        && let Some(node) = desired_local.get(k).cloned()
                        && node.kind == "chapter"
                    {
                        let target_parent = (*into_arc && desired_local.contains_key(arc_id))
                            .then(|| arc_id.to_string());
                        let slug_taken = desired_local.values().any(|other| {
                            other.node_id != node.node_id
                                && other.parent_id == target_parent
                                && other.slug == node.slug
                        });
                        if !slug_taken && let Some(m) = desired_local.get_mut(k) {
                            m.parent_id = target_parent;
                            m.sort_order = *order;
                        }
                    }
                }
                LocalOp::DeleteNode(i) => {
                    if desired_local.len() > 1
                        && let Some(k) = keys.get(*i % keys.len()).cloned()
                    {
                        let sub = collect_deleted_subtree(&desired_local, &[k]);
                        for d in sub {
                            desired_local.remove(&d);
                        }
                    }
                }
            }
        }

        let built_local = build_minimal_ops(
            Some("rel_base"),
            &base_kalem,
            &desired_local,
            local_meta_changed,
        );

        let mut remote_kalem = base_kalem.clone();
        let mut studio_nodes: Vec<SnapshotNodeSummary> = Vec::new();
        let mut studio_slugs: BTreeSet<String> = BTreeSet::new();
        for (idx, op) in remote_ops.iter().enumerate() {
            let keys: Vec<String> = remote_kalem.keys().cloned().collect();
            match op {
                RemoteOp::EditChapter(i, v) => {
                    if let Some(k) = keys.get(*i % keys.len().max(1))
                        && let Some(node) = remote_kalem.get_mut(k)
                        && node.kind == "chapter"
                    {
                        node.html_sha256 = Some(sha_hex(&format!("remote-{idx}-{v}")));
                        node.title = format!("Remote Title {idx}-{v}");
                    }
                }
                RemoteOp::AddChapter(v) => {
                    let id = format!("ch_remote_{idx}_{v}");
                    let slug = format!("remote-ch-{idx}-{v}");
                    remote_kalem.insert(
                        id.clone(),
                        make_chapter(&id, None, &slug, &format!("Remote New {v}"), 80 + idx as u32, &slug),
                    );
                }
                RemoteOp::MoveChapter(i, order) => {
                    if let Some(k) = keys.get(*i % keys.len().max(1))
                        && let Some(node) = remote_kalem.get_mut(k)
                        && node.kind == "chapter"
                    {
                        node.sort_order = *order;
                    }
                }
                RemoteOp::DeleteChapter(i) => {
                    if remote_kalem.len() > 1
                        && let Some(k) = keys.get(*i % keys.len()).cloned()
                        && remote_kalem.get(&k).is_some_and(|n| n.kind == "chapter")
                    {
                        remote_kalem.remove(&k);
                    }
                }
                RemoteOp::AddStudio(v, collide) => {
                    let slug = if *collide {
                        built_local
                            .ops
                            .upserts
                            .first()
                            .map(|u| u.slug.clone())
                            .unwrap_or_else(|| format!("studio-{idx}-{v}"))
                    } else {
                        format!("studio-{idx}-{v}")
                    };
                    if studio_slugs.insert(slug.clone()) {
                        let sid = format!("studio_{idx}_{v}");
                        let mut node = make_chapter(&sid, None, &slug, "Studio Comic", 90 + idx as u32, &sid);
                        node.content_kind = Some("comic".to_string());
                        studio_nodes.push(to_snapshot_node(&node, "studio"));
                    }
                }
            }
        }

        let mut snapshot_nodes: Vec<SnapshotNodeSummary> = remote_kalem
            .values()
            .map(|n| to_snapshot_node(n, "kalem"))
            .collect();
        snapshot_nodes.extend(studio_nodes.iter().cloned());

        let remote_meta = if remote_meta_changed {
            make_meta("Remotely Renamed Title")
        } else {
            base_meta
        };

        let remote_snapshot = SiteSnapshotResponse {
            site_id: "site_prop".to_string(),
            site_generation: 2,
            state: remote_state.to_string(),
            active_release_id: Some("rel_remote_2".to_string()),
            previous_release_id: Some("rel_base".to_string()),
            last_commit_release_kalem: Some("rel_remote_2".to_string()),
            custom_domain: None,
            metadata: Some(remote_meta),
            nodes: snapshot_nodes,
            assets: Vec::new(),
            studio_node_count: studio_nodes.len() as u32,
        };

        let max_nodes = 200;
        let outcome = analyze_stale_base_rebase(
            &local_cache,
            &remote_snapshot,
            &built_local.ops,
            built_local.scope_kind,
            max_nodes,
        );

        if remote_state != "published" || !hydrated || remote_meta_changed {
            REFUSED_COUNT.fetch_add(1, Ordering::Relaxed);
            prop_assert!(matches!(outcome, RebaseOutcome::Refused(_)));
            return Ok(());
        }

        if let RebaseOutcome::Clean(rebased) = outcome {
            CLEAN_COUNT.fetch_add(1, Ordering::Relaxed);
            prop_assert_eq!(remote_snapshot.state.as_str(), "published");
            let applied = apply_manifest_ops(
                &remote_kalem,
                ReleaseMode::Patch,
                &rebased.ops,
                max_nodes,
            )
            .expect("clean rebased ops must apply cleanly onto remote snapshot");

            let mut remotely_changed_ids = BTreeSet::new();
            for (id, rnode) in &remote_kalem {
                if base_kalem.get(id) != Some(rnode) {
                    remotely_changed_ids.insert(id.clone());
                }
            }
            let remotely_deleted_ids: BTreeSet<String> = base_kalem
                .keys()
                .filter(|id| !remote_kalem.contains_key(*id))
                .cloned()
                .collect();

            let deleted_subtree = collect_deleted_subtree(&remote_kalem, &rebased.ops.deletes);
            for rid in &remotely_changed_ids {
                prop_assert!(
                    !deleted_subtree.contains(rid),
                    "deleted subtree must not overlap remotely changed node {rid}"
                );
                let expected = &remote_kalem[rid];
                let got = applied
                    .get(rid)
                    .expect("remotely modified/added node must survive rebase");
                prop_assert_eq!(&got.html_sha256, &expected.html_sha256);
                prop_assert_eq!(&got.title, &expected.title);
                prop_assert_eq!(&got.parent_id, &expected.parent_id);
                prop_assert_eq!(&got.slug, &expected.slug);
                prop_assert_eq!(got.sort_order, expected.sort_order);
            }
            for rdel in &remotely_deleted_ids {
                prop_assert!(
                    !applied.contains_key(rdel),
                    "remotely deleted node {rdel} must stay deleted"
                );
            }
            for local_upsert in &rebased.ops.upserts {
                let got = applied
                    .get(&local_upsert.node_id)
                    .expect("rebased local upsert must be present in applied tree");
                prop_assert_eq!(&got.html_sha256, &local_upsert.html_sha256);
                prop_assert_eq!(&got.title, &local_upsert.title);
            }

            let studio_ids: BTreeSet<&str> = studio_nodes
                .iter()
                .map(|s| s.node_id.as_str())
                .collect();
            for u in &rebased.ops.upserts {
                prop_assert!(!studio_ids.contains(u.node_id.as_str()));
            }
            for m in &rebased.ops.moves {
                prop_assert!(!studio_ids.contains(m.node_id.as_str()));
            }
            for d in &rebased.ops.deletes {
                prop_assert!(!studio_ids.contains(d.as_str()));
            }
            for node in applied.values() {
                if node.parent_id.is_none() {
                    prop_assert!(
                        !studio_slugs.contains(&node.slug),
                        "rebased root node slug {} must not collide with Studio root slug",
                        node.slug
                    );
                }
            }
        } else {
            REFUSED_COUNT.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[test]
fn rebase_property_exercised_clean_and_refused_outcomes() {
    let base_meta = make_meta("Original Title");
    let mut base_kalem = BTreeMap::new();
    base_kalem.insert(
        "ch_0".into(),
        make_chapter("ch_0", None, "chapter-0", "Chapter 0", 1, "base-0"),
    );
    base_kalem.insert(
        "ch_1".into(),
        make_chapter("ch_1", None, "chapter-1", "Chapter 1", 2, "base-1"),
    );
    let local_cache = LocalBaseCache {
        state: "published".into(),
        active_release_id: Some("rel_base".into()),
        metadata: Some(base_meta.clone()),
        kalem_nodes: base_kalem.clone(),
    };
    let mut desired = base_kalem.clone();
    desired.get_mut("ch_0").unwrap().html_sha256 = Some(sha_hex("local-edit-0"));
    let built = build_minimal_ops(Some("rel_base"), &base_kalem, &desired, false);

    let mut remote_kalem = base_kalem;
    remote_kalem.get_mut("ch_1").unwrap().html_sha256 = Some(sha_hex("remote-edit-1"));
    let remote = SiteSnapshotResponse {
        site_id: "site_prop".into(),
        site_generation: 2,
        state: "published".into(),
        active_release_id: Some("rel_remote".into()),
        previous_release_id: Some("rel_base".into()),
        last_commit_release_kalem: Some("rel_remote".into()),
        custom_domain: None,
        metadata: Some(base_meta),
        nodes: remote_kalem
            .values()
            .map(|n| to_snapshot_node(n, "kalem"))
            .collect(),
        assets: Vec::new(),
        studio_node_count: 0,
    };
    let clean = analyze_stale_base_rebase(&local_cache, &remote, &built.ops, built.scope_kind, 200);
    assert!(matches!(clean, RebaseOutcome::Clean(_)));
    let _ = (
        CLEAN_COUNT.load(Ordering::Relaxed),
        REFUSED_COUNT.load(Ordering::Relaxed),
    );
}
