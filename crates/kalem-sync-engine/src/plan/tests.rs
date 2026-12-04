use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::crypto::derive::{blob_key, content_key, ident_key, name_key};
use crate::crypto::secret::ProjectKey;
use crate::local::{AdoptedFile, LocalEntry, LocalView};
use crate::meta::{FileMeta, TombMeta};
use crate::model::{B3, DeviceId, Ident, IdentOf, Key, Millis, Stamp, Version};
use crate::sched::SchedOrigin;
use crate::state::{Applying, Base, Entry, SyncState};
use zeroize::Zeroizing;
mod adoption;
mod bulk;
mod claims;
mod doubts;
mod eol_exile;
mod file_states;
mod first_sync;
mod holds_waits;
mod meets;
mod merges;
mod odd_keys;
mod placements;
mod plan_key;
mod spell;
mod stash;

fn vault() -> VaultKeys {
    let pk = ProjectKey::from_bytes(Zeroizing::new([0x5au8; 32]));
    VaultKeys {
        rpid: "a".repeat(26),
        content: content_key(&pk),
        name: name_key(&pk),
        blob: blob_key(&pk),
        ident: ident_key(&pk),
    }
}

fn scope(path: &str) -> bool {
    path.starts_with("manuscript/")
        || path.starts_with("trash/")
        || path.starts_with("research/")
        || path.starts_with("codex/")
}

fn line(_path: &str, bytes: &[u8]) -> Option<Ident> {
    let text = std::str::from_utf8(bytes).unwrap_or("");
    for raw in text.lines() {
        let cut = raw.split(" #").next().unwrap_or(raw);
        let cut = cut.trim();
        if let Some(rest) = cut.strip_prefix("id:") {
            let value = rest.trim().trim_matches('"').trim_matches('\'');
            return Ident::parse(value);
        }
        if let Some(rest) = cut.strip_prefix("\"id\":") {
            let value = rest.trim().trim_matches('"').trim_matches('\'');
            return Ident::parse(value);
        }
    }
    None
}

fn config() -> Config {
    Config::new(1, "1.0.0".to_owned(), scope, line, 1_000_000, None)
}

fn device(text: &str) -> DeviceId {
    DeviceId::parse(text).expect("a test device")
}

fn stamp(counter: u64) -> Stamp {
    Stamp {
        counter,
        device: device("abcdefgh"),
    }
}

fn other_stamp(counter: u64) -> Stamp {
    Stamp {
        counter,
        device: device("bbbbbbbb"),
    }
}

fn state_with(entries: Vec<(Key, Entry)>) -> SyncState {
    SyncState {
        device: device("abcdefgh"),
        lamport: 10,
        lease: 64,
        cursor: None,
        entries: entries.into_iter().collect(),
        pending: BTreeMap::new(),
        applying: BTreeMap::new(),
        strays: BTreeMap::new(),
        parked: BTreeMap::new(),
        pause: None,
        bulk_keep: BTreeSet::new(),
        opaque_hold: BTreeSet::new(),
        first_sync: None,
        first_sync_cleanup: Default::default(),
        remote_missing: Default::default(),
        adopted_reports: BTreeMap::new(),
        eol_forms: BTreeMap::new(),
        activity: Default::default(),
        history: Default::default(),
        provisional: false,
    }
}

fn live_entry(
    path: &str,
    version: &str,
    counter: u64,
    content: &[u8],
    ident: Option<&str>,
) -> Entry {
    Entry {
        path: path.to_owned(),
        version: Version::new(version.to_owned()),
        stamp: stamp(counter),
        base: Base::Live {
            blake3: B3::of(content),
            size: content.len() as u64,
        },
        ident: ident.and_then(Ident::parse),
        sealed_size: None,
    }
}

fn tomb_entry(path: &str, version: &str, counter: u64, ident: Option<&str>) -> Entry {
    Entry {
        path: path.to_owned(),
        version: Version::new(version.to_owned()),
        stamp: stamp(counter),
        base: Base::Tomb,
        ident: ident.and_then(Ident::parse),
        sealed_size: None,
    }
}

fn view(files: Vec<(&str, &[u8], IdentOf)>) -> (LocalView, BTreeMap<String, Vec<u8>>) {
    let mut entries = BTreeMap::new();
    let mut bytes = BTreeMap::new();
    for (path, content, ident) in files {
        entries.insert(
            path.to_owned(),
            LocalEntry {
                size: content.len() as u64,
                blake3: Some(B3::of(content)),
                ident,
            },
        );
        bytes.insert(path.to_owned(), content.to_vec());
    }
    (
        LocalView {
            files: entries,
            stashes: BTreeMap::new(),
            project_id: None,
            complete: true,
            case_insensitive: false,
            adopted: Vec::new(),
        },
        bytes,
    )
}

fn remote_file(
    path: &str,
    version: &str,
    counter: u64,
    base: Option<Stamp>,
    content: &[u8],
    ident: Option<&str>,
) -> RemoteObject {
    RemoteObject::File {
        version: Version::new(version.to_owned()),
        meta: FileMeta {
            path: path.to_owned(),
            stamp: other_stamp(counter),
            base,
            size: content.len() as u64,
            blake3: B3::of(content),
            deflate: false,
            blob: None,
            ident: ident.and_then(Ident::parse),
            rule: 1,
        },
        content: content.to_vec(),
    }
}

fn remote_tomb(
    path: &str,
    version: &str,
    counter: u64,
    base: Stamp,
    ident: Option<&str>,
) -> RemoteObject {
    RemoteObject::Tomb {
        version: Version::new(version.to_owned()),
        meta: TombMeta {
            path: path.to_owned(),
            stamp: other_stamp(counter),
            base: Some(base),
            ident: ident.and_then(Ident::parse),
            rule: 1,
        },
    }
}

fn ctx() -> PlanCtx {
    PlanCtx::default()
}

fn run(
    state: &SyncState,
    local: &LocalView,
    remote: &RemoteView,
    ctx: &PlanCtx,
    bytes: &BTreeMap<String, Vec<u8>>,
) -> Plan {
    plan(state, local, remote, &vault(), &config(), ctx, bytes)
}

fn has_push(plan: &Plan, reason: PushReason) -> bool {
    plan.push.iter().any(|p| p.reason == reason)
}

fn has_op(plan: &Plan, name: &str) -> bool {
    plan.apply.ops.iter().any(|op| match op {
        ApplyOp::Copy { .. } => name == "copy",
        ApplyOp::Rename { .. } => name == "rename",
        ApplyOp::Remove { .. } => name == "remove",
        ApplyOp::Write { .. } => name == "write",
    })
}

fn assert_copy(plan: &Plan, origin: crate::local::CopyOrigin, bytes: &[u8]) {
    let copies: Vec<_> = plan
        .apply
        .ops
        .iter()
        .filter_map(|op| match op {
            ApplyOp::Copy { bytes, origin, .. } => Some((*origin, bytes.bytes())),
            _ => None,
        })
        .collect();
    assert_eq!(copies, [(origin, bytes)]);
}

fn stale_by_construction(plan: &Plan, local: &LocalView) -> Option<String> {
    let mut disk: BTreeMap<String, Option<B3>> = local
        .files
        .iter()
        .map(|(path, found)| (path.clone(), found.blake3))
        .collect();
    for op in &plan.apply.ops {
        match op {
            ApplyOp::Copy { .. } => {}
            ApplyOp::Rename { from, to, expect } => {
                if disk.get(from) != Some(&Some(*expect)) {
                    return Some(format!("the rename finds no bytes at {from}"));
                }
                if disk.contains_key(to) {
                    return Some(format!("the rename's target {to} is taken"));
                }
                let moved = disk.remove(from).flatten();
                disk.insert(to.clone(), moved);
            }
            ApplyOp::Remove { path, expect, .. } => {
                if disk.remove(path) != Some(Some(*expect)) {
                    return Some(format!("the remove finds no bytes at {path}"));
                }
            }
            ApplyOp::Write { path, expect, .. } => {
                let found = match expect {
                    Expect::Absent => !disk.contains_key(path),
                    Expect::Is(hash) => disk.get(path) == Some(&Some(*hash)),
                };
                if !found {
                    return Some(format!("the write at {path} expects {expect:?}"));
                }
                disk.insert(path.clone(), None);
            }
        }
    }
    None
}

fn same(version: &str) -> RemoteObject {
    RemoteObject::Same {
        version: Version::new(version.to_owned()),
    }
}

fn s471_shape(
    minted: &str,
    origin: Option<SchedOrigin>,
) -> (
    SyncState,
    LocalView,
    BTreeMap<String, Vec<u8>>,
    PlanCtx,
    Key,
    Key,
) {
    let vault = vault();
    let synced = b"---\nid: simid01\n---\nbody\n";
    let broken = format!("---\nid: {minted}\n---\n~~~\nid: simid01\n~~~\nbody\nedit\n");
    let old_key = vault.key_of(
        "research/n.md",
        &IdentOf::Id(Ident::parse("simid01").expect("an id")),
    );
    let new_key = vault.key_of(
        "research/n.md",
        &IdentOf::Id(Ident::parse(minted).expect("an id")),
    );
    let state = state_with(vec![(
        old_key.clone(),
        live_entry("research/n.md", "1", 1, synced, Some("simid01")),
    )]);
    let (local, bytes) = view(vec![(
        "research/n.md",
        broken.as_bytes(),
        IdentOf::Id(Ident::parse(minted).expect("an id")),
    )]);
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(old_key.clone());
    if let Some(origin) = origin {
        ctx.origins.insert("research/n.md".to_owned(), origin);
    }
    (state, local, bytes, ctx, old_key, new_key)
}

fn rule_b_plan(
    extra: Vec<(&str, Vec<u8>, IdentOf)>,
    extra_entries: Vec<(Key, Entry)>,
    bare: bool,
) -> (Key, Plan) {
    let vault = vault();
    let a_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("a1scene1").expect("an id")),
    );
    let b_key = vault.key_of(
        "x.md",
        &IdentOf::Id(Ident::parse("b1scene1").expect("an id")),
    );
    let (sib_id, our_id) = if a_key < b_key {
        ("a1scene1", "b1scene1")
    } else {
        ("b1scene1", "a1scene1")
    };
    let base = format!("---\nid: {our_id}\n---\nbody\n").into_bytes();
    let sib_content = format!("---\nid: {sib_id}\n---\nsib\n").into_bytes();
    let our_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(our_id).expect("an id")));
    let sib_key = vault.key_of("x.md", &IdentOf::Id(Ident::parse(sib_id).expect("an id")));
    let mut entries = vec![
        (
            our_key.clone(),
            live_entry("manuscript/ch1/x.md", "1", 1, &base, Some(our_id)),
        ),
        (
            sib_key.clone(),
            live_entry("manuscript/CH1/sib.md", "1", 1, &sib_content, Some(sib_id)),
        ),
    ];
    entries.extend(extra_entries);
    let state = state_with(entries);
    let mut files = vec![(
        "manuscript/CH1/sib.md",
        sib_content.clone(),
        IdentOf::Id(Ident::parse(sib_id).expect("an id")),
    )];
    files.extend(extra.into_iter().map(|(path, bytes, ident)| {
        let bytes = if bytes.is_empty() {
            base.clone()
        } else {
            bytes
        };
        (path, bytes, ident)
    }));
    let (local, bytes) = view(
        files
            .iter()
            .map(|(p, b, i)| (*p, b.as_slice(), i.clone()))
            .collect(),
    );
    let remote = RemoteView {
        objects: BTreeMap::from([
            (
                our_key.clone(),
                remote_file(
                    "manuscript/CH1/x.md",
                    "2",
                    2,
                    Some(stamp(1)),
                    &base,
                    Some(our_id),
                ),
            ),
            (
                sib_key.clone(),
                remote_file(
                    "manuscript/CH1/sib.md",
                    "1",
                    1,
                    None,
                    &sib_content,
                    Some(sib_id),
                ),
            ),
        ]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(our_key.clone());
    if bare {
        ctx.vanish_bare.insert(our_key.clone());
    }
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    (our_key, plan)
}

fn rule_c_plan(base: &[u8], remote: &[u8]) -> (Key, Plan) {
    rule_c_plan_with(base, remote, BTreeMap::new())
}

fn rule_c_plan_with(base: &[u8], remote: &[u8], forms: BTreeMap<B3, [B3; 2]>) -> (Key, Plan) {
    rule_c_plan_at("manuscript/a.md", base, remote, forms)
}

fn rule_c_plan_at(
    at: &str,
    base: &[u8],
    remote: &[u8],
    forms: BTreeMap<B3, [B3; 2]>,
) -> (Key, Plan) {
    rule_c_plan_on(at, base, remote, forms, false)
}

fn rule_c_plan_on(
    at: &str,
    base: &[u8],
    remote: &[u8],
    forms: BTreeMap<B3, [B3; 2]>,
    ci: bool,
) -> (Key, Plan) {
    let vault = vault();
    let key = vault.key_of(
        "manuscript/a.md",
        &IdentOf::Id(Ident::parse("s1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/a.md", "1", 1, base, Some("s1scene1")),
    )]);
    let (mut local, bytes) = view(vec![]);
    local.case_insensitive = ci;
    let remote = RemoteView {
        objects: BTreeMap::from([(
            key.clone(),
            remote_file(at, "2", 2, Some(stamp(1)), remote, Some("s1scene1")),
        )]),
        complete: true,
    };
    let mut ctx = ctx();
    ctx.vanish_candidates.insert(key.clone());
    ctx.eol_forms = forms;
    let plan = run(&state, &local, &remote, &ctx, &bytes);
    (key, plan)
}

fn mixed_base() -> (Vec<u8>, BTreeMap<B3, [B3; 2]>) {
    let mixed = b"---\nid: s1scene1\n---\none\r\ntwo\n".to_vec();
    let forms = crate::plan::eol_forms_of(&mixed).expect("mixed endings");
    (mixed.clone(), BTreeMap::from([(B3::of(&mixed), forms)]))
}

fn tombs(plan: &Plan, key: &Key) -> bool {
    plan.push
        .iter()
        .any(|p| &p.key == key && p.reason == PushReason::Delete)
}

fn exile_plan(files: Vec<(&str, &[u8], IdentOf)>, remote_tombed: bool, ci: bool) -> (Key, Plan) {
    let vault = vault();
    let base = b"---\nid: e1scene1\n---\nbody\n".to_vec();
    let key = vault.key_of(
        "manuscript/ch1/s.md",
        &IdentOf::Id(Ident::parse("e1scene1").expect("an id")),
    );
    let state = state_with(vec![(
        key.clone(),
        live_entry("manuscript/ch1/s.md", "1", 1, &base, Some("e1scene1")),
    )]);
    let (mut local, bytes) = view(files);
    local.case_insensitive = ci;
    let object = if remote_tombed {
        remote_tomb("manuscript/ch1/s.md", "2", 2, stamp(1), Some("e1scene1"))
    } else {
        remote_file("manuscript/ch1/s.md", "1", 1, None, &base, Some("e1scene1"))
    };
    let remote = RemoteView {
        objects: BTreeMap::from([(key.clone(), object)]),
        complete: true,
    };
    let plan = run(&state, &local, &remote, &ctx(), &bytes);
    (key, plan)
}

const EXILE_BASE: &[u8] = b"---\nid: e1scene1\n---\nbody\n";
