use super::*;

pub(super) fn adoption_new_key(
    old_key: &Key,
    state: &SyncState,
    local: &LocalView,
    vault: &VaultKeys,
    holder_map: &BTreeMap<Ident, String>,
    local_bytes: &BTreeMap<String, Vec<u8>>,
) -> Option<Key> {
    let entry = state.entries.get(old_key)?;
    if entry.ident.is_some() {
        return None;
    }
    let Base::Live { blake3, .. } = entry.base else {
        return None;
    };
    for reported in &local.adopted {
        if !same_path(&reported.path, &entry.path, local.case_insensitive) {
            continue;
        }
        let Some(found) = local.files.get(&reported.path) else {
            continue;
        };
        let id = match &found.ident {
            IdentOf::Id(id) | IdentOf::Unparseable { ident: Some(id) } => id,
            IdentOf::Out | IdentOf::NoId | IdentOf::Unparseable { ident: None } => continue,
        };
        if id.as_str() != reported.id {
            continue;
        }
        if scope::is_non_holder(&reported.path, &found.ident, holder_map) {
            continue;
        }
        let key = vault.key_of(&reported.path, &found.ident);
        if key != *old_key {
            return Some(key);
        }
    }
    for (path, found) in &local.files {
        if !same_path(path, &entry.path, local.case_insensitive) {
            continue;
        }
        let id = match &found.ident {
            IdentOf::Id(id) | IdentOf::Unparseable { ident: Some(id) } => id,
            IdentOf::Out | IdentOf::NoId | IdentOf::Unparseable { ident: None } => continue,
        };
        if scope::is_non_holder(path, &found.ident, holder_map) {
            continue;
        }
        let key = vault.key_of(path, &found.ident);
        if key == *old_key {
            continue;
        }
        let Some(bytes) = local_bytes.get(path) else {
            continue;
        };
        if strip_adopted_id(path, bytes, id)
            .iter()
            .any(|stripped| B3::of(stripped) == blake3)
        {
            return Some(key);
        }
    }
    None
}

#[must_use]
pub fn strip_adopted_id(path: &str, bytes: &[u8], id: &Ident) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    if path.rsplit('/').next().unwrap_or(path) == "_folder.yaml" {
        let prefix = format!("id: {}\n", id.as_str());
        if let Some(rest) = bytes.strip_prefix(prefix.as_bytes()) {
            out.push(rest.to_vec());
        }
        return out;
    }
    let bom = if bytes.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let rest = &bytes[bom..];
    let block = format!("---\nid: {}\n---\n", id.as_str());
    if let Some(after) = rest.strip_prefix(block.as_bytes()) {
        let mut stripped = bytes[..bom].to_vec();
        stripped.extend_from_slice(after);
        out.push(stripped);
    }
    for newline in ["\n", "\r\n"] {
        let open = format!("---{newline}");
        let line = format!("id: {}{newline}", id.as_str());
        let Some(after_open) = rest.strip_prefix(open.as_bytes()) else {
            continue;
        };
        let Some(after_line) = after_open.strip_prefix(line.as_bytes()) else {
            continue;
        };
        if !has_fence_below(after_line) {
            continue;
        }
        let mut stripped = bytes[..bom].to_vec();
        stripped.extend_from_slice(open.as_bytes());
        stripped.extend_from_slice(after_line);
        out.push(stripped);
    }
    out
}
