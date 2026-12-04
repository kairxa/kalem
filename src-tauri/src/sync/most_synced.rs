use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::Arc;

use kalem_sync_engine::model::{Key, WallMillis};
use kalem_sync_engine::state::{ACTIVITY_DAYS, VaultActivity, activity_day};

use crate::core::fs::ProjectFs;
use crate::core::project::Shared;
use crate::core::project::format::FOLDER_FILE;
use crate::core::sync_model::{SyncMostSynced, SyncMostSyncedRow};

use super::store::{self, Bindings, SyncPaths};
use super::worker::Handle;

pub const TOP_LIMIT: usize = 3;
const LABEL_BYTES: usize = 256;

pub struct OpenVault {
    pub rpid: String,
    pub title: Option<String>,
    pub shared: Arc<Shared>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    StaleBinding,
    AccountChanged,
}

#[derive(Debug)]
pub struct Read {
    list: SyncMostSynced,
    session: (u64, Option<String>),
}

impl Read {
    #[cfg(test)]
    pub(crate) fn list(&self) -> &SyncMostSynced {
        &self.list
    }
}

pub fn still_current(current: Option<&Handle>, read: Read) -> Result<SyncMostSynced, Refused> {
    match current {
        Some(handle) if handle.account_session() == read.session => Ok(read.list),
        _ => Err(Refused::AccountChanged),
    }
}

pub fn for_session(
    handle: &Handle,
    open: Option<Arc<Shared>>,
    nonce: Option<&str>,
    wall: WallMillis,
) -> Result<Read, Refused> {
    let session = handle.account_session();
    let Some(account) = session.1.clone() else {
        return Ok(Read {
            list: SyncMostSynced::default(),
            session,
        });
    };
    let driven = open.as_ref().and_then(|shared| handle.driven_vault(shared));
    if nonce.is_some_and(|nonce| driven.as_ref().is_none_or(|vault| vault.nonce != nonce)) {
        return Err(Refused::StaleBinding);
    }
    let open = open
        .zip(driven)
        .filter(|(_, vault)| vault.account == account)
        .map(|(shared, vault)| OpenVault {
            rpid: vault.rpid,
            title: shared.try_sync_title(),
            shared,
        });
    let scope = if nonce.is_some() {
        Scope::OpenBook
    } else {
        Scope::Account
    };
    let list = most_synced(
        handle.store_fs(),
        handle.paths(),
        &account,
        open.as_ref(),
        scope,
        wall,
    );
    #[cfg(test)]
    crate::sync::command_timing_tests::at_phase(
        crate::sync::command_timing_tests::Phase::MostSynced,
    );
    if handle.account_session() != session {
        return Err(Refused::AccountChanged);
    }
    Ok(Read { list, session })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    OpenBook,
    Account,
}

struct Counted<'a> {
    rpid: &'a str,
    path: &'a str,
    shortened: bool,
    count: u32,
}

#[must_use]
pub fn most_synced(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    open: Option<&OpenVault>,
    scope: Scope,
    wall: WallMillis,
) -> SyncMostSynced {
    let rpids = match scope {
        Scope::OpenBook => open.map(|book| vec![book.rpid.clone()]).unwrap_or_default(),
        Scope::Account => store::vault_ids(fs, paths, account),
    };
    let vaults: Vec<(String, VaultActivity)> = rpids
        .into_iter()
        .filter_map(|rpid| {
            let path = paths.vault(account, &rpid)?;
            let activity = store::read_activity(fs, &path);
            Some((rpid, activity))
        })
        .collect();
    let today = activity_day(wall);
    let first = today.saturating_sub(ACTIVITY_DAYS - 1);
    let today_rows = top(&vaults, today, today);
    let week_rows = top(&vaults, first, today);
    let names = Names::resolve(fs, paths, account, open, &vaults, [&today_rows, &week_rows]);
    SyncMostSynced {
        today: names.rows(&today_rows),
        week: names.rows(&week_rows),
    }
}

fn top(vaults: &[(String, VaultActivity)], from: u64, to: u64) -> Vec<Counted<'_>> {
    let mut totals: BTreeMap<(&str, &Key), Counted<'_>> = BTreeMap::new();
    for (rpid, activity) in vaults {
        for (day, rows) in activity.days() {
            if !(from..=to).contains(&day) {
                continue;
            }
            for row in rows {
                totals
                    .entry((rpid.as_str(), &row.key))
                    .and_modify(|counted| {
                        counted.count = counted.count.saturating_add(row.count);
                        counted.path = &row.path;
                        counted.shortened = row.shortened;
                    })
                    .or_insert(Counted {
                        rpid,
                        path: &row.path,
                        shortened: row.shortened,
                        count: row.count,
                    });
            }
        }
    }
    let mut items: Vec<Counted<'_>> = totals.into_values().collect();
    items.sort_by(|a, b| {
        (Reverse(a.count), a.rpid, a.path).cmp(&(Reverse(b.count), b.rpid, b.path))
    });
    items.truncate(TOP_LIMIT);
    items
}

struct Names {
    books: BTreeMap<String, String>,
    open_rpid: Option<String>,
    titles: BTreeMap<String, String>,
}

impl Names {
    fn resolve(
        fs: &dyn ProjectFs,
        paths: &SyncPaths,
        account: &str,
        open: Option<&OpenVault>,
        vaults: &[(String, VaultActivity)],
        windows: [&[Counted<'_>]; 2],
    ) -> Self {
        let shown: BTreeSet<&str> = windows
            .iter()
            .flat_map(|rows| rows.iter().map(|row| row.rpid))
            .collect();
        let mut books = BTreeMap::new();
        let mut unnamed = Vec::new();
        for rpid in &shown {
            let noted = || {
                vaults
                    .iter()
                    .find(|(id, _)| id == rpid)
                    .and_then(|(_, activity)| activity.title().map(str::to_owned))
            };
            let title = match open {
                Some(book) if book.rpid == *rpid => book.title.clone().or_else(noted),
                _ => noted(),
            };
            match title {
                Some(title) => {
                    books.insert((*rpid).to_owned(), bounded(&title));
                }
                None => unnamed.push(*rpid),
            }
        }
        if !unnamed.is_empty() {
            books.extend(folder_names(fs, paths, account, &unnamed));
        }
        let open_rpid = open.map(|book| book.rpid.clone());
        let mut titles = BTreeMap::new();
        if let Some(book) = open {
            let wanted: Vec<String> = windows
                .iter()
                .flat_map(|rows| rows.iter())
                .filter(|row| row.rpid == book.rpid && !row.shortened)
                .map(|row| row.path.to_owned())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            let found = if wanted.is_empty() {
                None
            } else {
                book.shared.try_sync_titles(&wanted)
            };
            if let Some(found) = found {
                for (path, title) in wanted.into_iter().zip(found) {
                    if let Some(title) = title.filter(|title| !title.trim().is_empty()) {
                        titles.insert(path, bounded(&title));
                    }
                }
            }
        }
        Self {
            books,
            open_rpid,
            titles,
        }
    }

    fn rows(&self, counted: &[Counted<'_>]) -> Vec<SyncMostSyncedRow> {
        let mut rows: Vec<(String, String, String, u32)> = counted
            .iter()
            .map(|row| {
                let book = self.books.get(row.rpid).cloned().unwrap_or_default();
                let title = (self.open_rpid.as_deref() == Some(row.rpid) && !row.shortened)
                    .then(|| self.titles.get(row.path).cloned())
                    .flatten();
                let file = title.unwrap_or_else(|| file_display_name(row.path));
                (row.path.to_owned(), book, file, row.count)
            })
            .collect();
        qualify_duplicate_labels(&mut rows);
        rows.into_iter()
            .map(|(_, book, file, count)| SyncMostSyncedRow { book, file, count })
            .collect()
    }
}

fn folder_names(
    fs: &dyn ProjectFs,
    paths: &SyncPaths,
    account: &str,
    rpids: &[&str],
) -> BTreeMap<String, String> {
    let Some(file) = paths.bindings(account) else {
        return BTreeMap::new();
    };
    let Ok(bindings) = Bindings::read(fs, &file) else {
        return BTreeMap::new();
    };
    bindings
        .bindings
        .iter()
        .filter(|(_, binding)| rpids.contains(&binding.rpid.as_str()))
        .filter_map(|(root, binding)| {
            let name = Path::new(root).file_name()?.to_string_lossy().into_owned();
            Some((binding.rpid.clone(), bounded(&name)))
        })
        .collect()
}

fn bounded(text: &str) -> String {
    let mut end = text.len().min(LABEL_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn file_display_name(path: &str) -> String {
    let (dirs, file) = path_parts(path);
    let name = match dirs.last() {
        Some(folder) if file == FOLDER_FILE => folder,
        _ => file,
    };
    bounded(name)
}

fn path_parts(path: &str) -> (Vec<&str>, &str) {
    let mut parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let file = parts.pop().unwrap_or(path);
    (parts, file)
}

fn qualify_duplicate_labels(rows: &mut [(String, String, String, u32)]) {
    let mut grouped = vec![false; rows.len()];
    for i in 0..rows.len() {
        if grouped[i] {
            continue;
        }
        let group: Vec<usize> = (i..rows.len())
            .filter(|&j| rows[j].1 == rows[i].1 && rows[j].2 == rows[i].2)
            .collect();
        for &j in &group {
            grouped[j] = true;
        }
        if group.len() < 2 {
            continue;
        }
        let paths: Vec<&str> = group.iter().map(|&j| rows[j].0.as_str()).collect();
        let hints = distinguishing_hints(&paths);
        for (&j, hint) in group.iter().zip(hints) {
            if let Some(hint) = hint {
                let qualified = format!("{} ({hint})", rows[j].2);
                rows[j].2 = bounded(&qualified);
            }
        }
    }
}

fn distinguishing_hints(paths: &[&str]) -> Vec<Option<String>> {
    let split: Vec<(Vec<&str>, &str)> = paths.iter().map(|path| path_parts(path)).collect();
    let max_depth = split.iter().map(|(dirs, _)| dirs.len()).max().unwrap_or(0);
    for depth in 1..=max_depth {
        let candidates: Vec<String> = split
            .iter()
            .map(|(dirs, _)| dirs[dirs.len().saturating_sub(depth)..].join("/"))
            .collect();
        if candidates.iter().all(|c| !c.is_empty()) && all_distinct(&candidates) {
            return candidates.into_iter().map(Some).collect();
        }
    }
    let files: Vec<String> = split.iter().map(|(_, file)| (*file).to_owned()).collect();
    if all_distinct(&files) {
        return files.into_iter().map(Some).collect();
    }
    let full: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
    if all_distinct(&full) {
        return full.into_iter().map(Some).collect();
    }
    vec![None; paths.len()]
}

fn all_distinct(items: &[String]) -> bool {
    let mut seen = HashSet::with_capacity(items.len());
    items.iter().all(|item| seen.insert(item.as_str()))
}

#[cfg(test)]
#[path = "most_synced_tests.rs"]
mod tests;
