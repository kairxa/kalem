mod round;
pub use round::plan;

pub mod applying;
pub mod batch;
pub mod bulk;
pub mod clash;
pub mod first;
pub mod layout;
pub mod opaque;
pub mod scope;
pub mod sender;
#[cfg(test)]
mod tests;
pub mod types;
pub mod verify;

pub use types::{
    Ask, Config, FirstSyncAnswer, Hold, Home, KeyKind, Notice, Plan, PlanCtx, Push, PushReason,
    RemoteObject, RemoteView, Resend,
};

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::crypto::ids::bid;
use crate::crypto::unicode::fold_path;
use crate::local::{ApplyBatch, ApplyOp, Expect, LocalView};
use crate::model::{B3, Ident, IdentOf, Key, Version};
use crate::paths::{free_name, is_folder_file};
use crate::remote::{Body, Cond};
use crate::sched::SchedOrigin;
use crate::state::{Base, Entry, Pause, Pending, PendingHold, SyncState};
use crate::vault::VaultKeys;

use self::layout::{collisions, dir_collision, file_collision, settled};
use self::types::{LayoutObject, OpKeys, OpOwners, PlaceKind};

use self::adopt::adoption_new_key;
pub use self::adopt::strip_adopted_id;
use self::applying::plan_applying;
use self::claims::plan_claim_renames;
#[cfg(test)]
pub(crate) use self::first::first_sync_reopens;
use self::first::plan_first_sync;
pub use self::first::{keep_both_is_forward, keep_them_reid};
use self::holds::{held_lands_theirs, hold_of, name_frozen_wait, name_wait};
use self::key::{adopt_file, adopt_tomb, layout_name_with_s, plan_key};
pub use self::layout::layout as layout_view;
use self::merges::plan_merges;
pub use self::opaque::{opaque_set, opaque_set_keyless};
use self::placements::{batch_lands_at, plan_placements};
pub(crate) use self::r5::eol_forms_of;
use self::r5::plan_r5;
#[cfg(any(test, feature = "sim"))]
pub(crate) use self::r5::{eol_to_crlf, eol_to_lf};
use self::receive::{merge_fields, never_moves};
pub(crate) use self::verify::{is_doubt, r1_gate};
mod adopt;
mod claims;
mod holds;
mod key;
mod merges;
mod placements;
mod r5;
mod receive;

fn remote_path_moved(remote: &str, entry: &str, local: &LocalView) -> bool {
    if remote == entry {
        return false;
    }
    if local.case_insensitive {
        return !same_path(remote, entry, true);
    }
    if !same_path(remote, entry, true) {
        return true;
    }
    !respell_single_spelling(remote, entry, local)
}

fn respell_single_spelling(remote: &str, entry: &str, local: &LocalView) -> bool {
    let remote_parts: Vec<&str> = remote.split('/').collect();
    let entry_parts: Vec<&str> = entry.split('/').collect();
    if remote_parts.len() != entry_parts.len() {
        return false;
    }
    let mut differed = false;
    for i in 0..remote_parts.len().saturating_sub(1) {
        if remote_parts[i] == entry_parts[i] {
            continue;
        }
        if fold_path(remote_parts[i]) != fold_path(entry_parts[i]) {
            return false;
        }
        differed = true;
        let remote_prefix = remote_parts[..=i].join("/");
        let entry_prefix = entry_parts[..=i].join("/");
        let under = |prefix: &str| {
            local.files.keys().any(|path| {
                path.len() > prefix.len()
                    && path.starts_with(prefix)
                    && path.as_bytes().get(prefix.len()) == Some(&b'/')
            })
        };
        if under(&remote_prefix) == under(&entry_prefix) {
            return false;
        }
    }
    differed
}

#[must_use]
pub fn same_path(a: &str, b: &str, case_insensitive: bool) -> bool {
    a == b || case_insensitive && disk_path(a, true) == disk_path(b, true)
}

fn disk_path(path: &str, case_insensitive: bool) -> Cow<'_, str> {
    if case_insensitive && let Some((dirs, name)) = path.rsplit_once('/') {
        let mut folded = dirs.split('/').map(fold_path).collect::<Vec<_>>().join("/");
        if !folded.is_empty() {
            folded.push('/');
        }
        folded.push_str(name);
        return Cow::Owned(folded);
    }
    Cow::Borrowed(path)
}

fn is_same(
    local_path: &str,
    local_hash: Option<B3>,
    entry: &Entry,
    case_insensitive: bool,
) -> bool {
    if !same_path(local_path, &entry.path, case_insensitive) {
        return false;
    }
    match entry.base {
        Base::Live { blake3, .. } => local_hash == Some(blake3),
        Base::Tomb => false,
    }
}

fn is_held(
    local_path: &str,
    local: &LocalView,
    state: &SyncState,
    key: &Key,
    ctx: &PlanCtx,
    holder_map: &BTreeMap<Ident, String>,
) -> bool {
    if ctx.repeating.contains(local_path) {
        return true;
    }
    if state
        .parked
        .contains_key(&(key.clone(), crate::model::Lane::Writes))
    {
        return true;
    }
    let Some(entry) = local.files.get(local_path) else {
        return false;
    };
    if entry.blake3.is_none() {
        return true;
    }
    if scope::is_non_holder(local_path, &entry.ident, holder_map) {
        return true;
    }
    if matches!(entry.ident, IdentOf::Unparseable { ident: Some(_) }) {
        return true;
    }
    if matches!(entry.ident, IdentOf::Unparseable { ident: None })
        && state.entries.values().any(|held| {
            held.ident.is_some()
                && same_path(&held.path, local_path, local.case_insensitive)
                && !matches!(held.base, Base::Tomb)
        })
    {
        return true;
    }
    matches!(entry.ident, IdentOf::NoId)
        && state.entries.get(key).is_some_and(|held| {
            held.ident.is_some() && same_path(&held.path, local_path, local.case_insensitive)
        })
}

#[must_use]
pub fn send_check(
    path: &str,
    bytes: Option<&[u8]>,
    ident: Option<&Ident>,
    config: &Config,
) -> bool {
    let Some(content) = bytes else {
        return false;
    };
    match ident {
        Some(wanted) => (config.id_line)(path, content).as_ref() == Some(wanted),
        None => {
            if (config.scope)(path) {
                (config.id_line)(path, content).is_none()
            } else {
                true
            }
        }
    }
}

fn deferred_by(
    key: &Key,
    state: &SyncState,
    local: &LocalView,
    ctx: &PlanCtx,
    holder_map: &BTreeMap<Ident, String>,
    entry_paths: &BTreeSet<String>,
) -> Option<String> {
    let vanish_first = ctx.vanish_seen.get(key).copied().unwrap_or(ctx.scan_index);
    for (path, entry) in &local.files {
        if entry_paths.contains(path)
            || (local.case_insensitive
                && entry_paths
                    .iter()
                    .any(|at| same_path(at, path, local.case_insensitive)))
        {
            continue;
        }
        let unknown = entry.blake3.is_none()
            || matches!(
                entry.ident,
                IdentOf::NoId | IdentOf::Unparseable { ident: None }
            );
        if !unknown {
            continue;
        }
        if scope::is_non_holder(path, &entry.ident, holder_map) {
            continue;
        }
        if let Some(size) = state.strays.get(path)
            && *size == entry.size
        {
            continue;
        }
        let first = ctx
            .unknown_seen
            .get(path)
            .copied()
            .unwrap_or(ctx.scan_index);
        let within = first.abs_diff(vanish_first) <= 1;
        if within {
            return Some(path.clone());
        }
    }
    None
}

fn has_fence_below(after: &[u8]) -> bool {
    after.split(|b| *b == b'\n').any(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        line == b"---" || line == b"..."
    })
}

#[allow(clippy::too_many_arguments)]
fn new_key_can_push(
    new_key: &Key,
    new_path: &str,
    local: &LocalView,
    state: &SyncState,
    remote: &RemoteView,
    ctx: &PlanCtx,
    holder_map: &BTreeMap<Ident, String>,
    verdicts: &BTreeMap<String, scope::ScopeVerdict>,
    vault: &VaultKeys,
    config: &Config,
) -> bool {
    if verdicts.get(new_path) != Some(&scope::ScopeVerdict::Sync) {
        return false;
    }
    if is_held(new_path, local, state, new_key, ctx, holder_map) {
        return false;
    }
    if state
        .parked
        .contains_key(&(new_key.clone(), crate::model::Lane::Writes))
    {
        return false;
    }
    if let Some(object) = remote.objects.get(new_key)
        && r1_gate(new_key, state, object, vault, config, false).is_some()
    {
        return false;
    }
    true
}

struct KeyDecision {
    copies: Vec<ApplyOp>,
    renames: Vec<(Key, String, String, B3)>,
    removes: Vec<ApplyOp>,
    writes: Vec<(Key, String, Body, Expect)>,
    pushes: Vec<Push>,
    adopts: Vec<(Key, Entry)>,
    pendings: Vec<(Key, Pending)>,
    holds: Vec<(Key, Hold)>,
    notices: Vec<Notice>,
    ask: Option<Ask>,
    key_change: bool,
    opaque_gain: bool,
    reid_drop: Option<Key>,
}

pub(crate) struct R1Hold {
    pending: Pending,
    holds: Vec<Hold>,
    kind: KeyKind,
    notice: &'static str,
}

fn blob_key(bid: &str) -> Option<Key> {
    Key::parse(&format!("b/{bid}"))
}

fn blob_is_parked(bytes: &[u8], state: &SyncState, vault: &VaultKeys, config: &Config) -> bool {
    !state.parked.is_empty()
        && bytes.len() as u64 >= config.blob_threshold
        && blob_key(&bid(&vault.blob, bytes)).is_some_and(|key| {
            state
                .parked
                .contains_key(&(key, crate::model::Lane::Writes))
        })
}

fn origin_at(ctx: &PlanCtx, path: &str) -> SchedOrigin {
    ctx.origins
        .get(path)
        .copied()
        .unwrap_or(SchedOrigin::Unknown)
}

pub(crate) fn held_rewrite_kind(origin: SchedOrigin) -> KeyKind {
    match origin {
        SchedOrigin::Kalem => KeyKind::HeldRewriteOwn,
        SchedOrigin::Other | SchedOrigin::Unknown => KeyKind::HeldRewrite,
    }
}

fn external_rewrite(
    key: &Key,
    path: &str,
    found: Option<&crate::local::LocalEntry>,
    state: &SyncState,
    vault: &VaultKeys,
    ctx: &PlanCtx,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) -> bool {
    let Some(found) = found else {
        return false;
    };
    if matches!(origin_at(ctx, path), SchedOrigin::Kalem)
        || !matches!(found.ident, IdentOf::Id(_))
        || vault.key_of(path, &found.ident) != *key
    {
        return false;
    }
    let Some(entry) = state.entries.iter().find_map(|(other, e)| {
        (other != key && e.path == path && matches!(e.base, Base::Live { .. }) && e.ident.is_some())
            .then_some(e)
    }) else {
        return false;
    };
    let IdentOf::Id(file_id) = &found.ident else {
        return true;
    };
    !proven_different_file(local_bytes.get(path), file_id, entry)
}

fn proven_different_file(bytes: Option<&Vec<u8>>, file_id: &Ident, entry: &Entry) -> bool {
    let Some(bytes) = bytes else {
        return false;
    };
    let Base::Live { blake3, .. } = entry.base else {
        return false;
    };
    let Some(entry_id) = entry.ident.as_ref() else {
        return false;
    };
    let Some((start, end)) = id_value_span(bytes) else {
        return false;
    };
    if &bytes[start..end] != file_id.as_str().as_bytes() {
        return false;
    }
    let mut rebuilt = Vec::with_capacity(bytes.len());
    rebuilt.extend_from_slice(&bytes[..start]);
    rebuilt.extend_from_slice(entry_id.as_str().as_bytes());
    rebuilt.extend_from_slice(&bytes[end..]);
    B3::of(&rebuilt) != blake3
}

fn id_value_spans(bytes: &[u8]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = 0;
    for part in bytes.split(|b| *b == b'\n') {
        let mut line = part;
        if line.last().is_some_and(|b| *b == b'\r') {
            line = &line[..line.len() - 1];
        }
        let offset = start;
        start += part.len() + 1;
        let mut value = None;
        for key in [
            b"id:".as_slice(),
            b"\"id\":".as_slice(),
            b"'id':".as_slice(),
        ] {
            if let Some(rest) = line.strip_prefix(key) {
                value = Some((rest, offset + line.len() - rest.len()));
                break;
            }
        }
        let Some((value, base)) = value else {
            continue;
        };
        let mut span = (base, base + value.len());
        if let Some(i) = value.windows(2).position(|pair| pair == b" #") {
            span.1 = base + i;
        }
        while span.1 > span.0 && matches!(bytes[span.1 - 1], b' ' | b'\t') {
            span.1 -= 1;
        }
        while span.0 < span.1 && matches!(bytes[span.0], b' ' | b'\t') {
            span.0 += 1;
        }
        if span.1 - span.0 >= 2
            && (bytes[span.0] == b'"' || bytes[span.0] == b'\'')
            && bytes[span.1 - 1] == bytes[span.0]
        {
            span.0 += 1;
            span.1 -= 1;
        }
        found.push(span);
    }
    found
}

fn id_value_span(bytes: &[u8]) -> Option<(usize, usize)> {
    match id_value_spans(bytes).as_slice() {
        [only] => Some(*only),
        _ => None,
    }
}
