use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value as JsonValue;

use super::{
    Item, Plan, Progress, asset_image, natural_cmp, plain_segment, read_capped, strip_number,
    through_link,
};
use crate::assets::{MAX_INPUT, image_spans};
use crate::fs::{Entry, ProjectFs, io_err};
use crate::model::{ImportIssueKind, ImportStage};
use crate::project::format::{Front, from_yaml};
use crate::{Error, Result};

pub const MAX_MD: u64 = 10 * 1024 * 1024;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff"];

fn ext_of(name: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_markdown(name: &str) -> bool {
    matches!(ext_of(name).as_str(), "md" | "markdown")
}

fn is_image(name: &str) -> bool {
    IMAGE_EXTS.contains(&ext_of(name).as_str())
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

struct Listing {
    kept: Vec<Entry>,
    links: Vec<String>,
}

fn entries(fs: &dyn ProjectFs, dir: &Path) -> Result<Listing> {
    let mut out = Listing {
        kept: Vec::new(),
        links: Vec::new(),
    };
    for e in fs.list(dir).map_err(|e| io_err(dir, e))? {
        if hidden(&e.name) {
            continue;
        }
        if fs.is_link(&dir.join(&e.name)).unwrap_or(true) {
            out.links.push(e.name);
        } else {
            out.kept.push(e);
        }
    }
    out.kept.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    out.links.sort_by(|a, b| natural_cmp(a, b));
    Ok(out)
}

struct Cx<'a, 'p> {
    fs: &'a dyn ProjectFs,
    source: &'a Path,
    by_name: BTreeMap<String, Vec<String>>,
    plan: Plan,
    done: u32,
    total: u32,
    progress: Progress<'p>,
}

pub fn read(fs: &dyn ProjectFs, source: &Path, progress: Progress) -> Result<Plan> {
    let mut cx = Cx {
        fs,
        source,
        by_name: BTreeMap::new(),
        plan: Plan::default(),
        done: 0,
        total: 0,
        progress,
    };
    cx.index(source, "")?;
    (cx.progress)(ImportStage::Reading, 0, cx.total);
    cx.plan.manuscript = cx.folder(source, "")?;
    Ok(cx.plan)
}

impl Cx<'_, '_> {
    fn skip_links(&mut self, rel: &str, links: Vec<String>) {
        for name in links {
            self.plan.issue(
                ImportIssueKind::Skipped,
                &join(rel, &name),
                Some("link".into()),
            );
        }
    }

    fn index(&mut self, dir: &Path, rel: &str) -> Result<()> {
        for e in entries(self.fs, dir)?.kept {
            let r = join(rel, &e.name);
            if e.is_dir {
                self.index(&dir.join(&e.name), &r)?;
            } else if e.is_file && is_markdown(&e.name) {
                self.total += 1;
            } else if e.is_file && is_image(&e.name) {
                self.by_name
                    .entry(e.name.to_lowercase())
                    .or_default()
                    .push(r);
            }
        }
        Ok(())
    }

    fn has_markdown(&self, dir: &Path) -> bool {
        let kept = entries(self.fs, dir).map_or_else(|_| Vec::new(), |l| l.kept);
        kept.iter().any(|e| {
            if e.is_dir {
                self.has_markdown(&dir.join(&e.name))
            } else {
                is_markdown(&e.name)
            }
        })
    }

    fn folder(&mut self, dir: &Path, rel: &str) -> Result<Vec<Item>> {
        let mut out = Vec::new();
        let listing = entries(self.fs, dir)?;
        self.skip_links(rel, listing.links);
        for e in listing.kept {
            let path = dir.join(&e.name);
            let r = join(rel, &e.name);
            if e.is_dir {
                let inner = entries(self.fs, &path)?;
                let empty = inner.kept.is_empty() && inner.links.is_empty();
                if empty || self.has_markdown(&path) {
                    let kids = self.folder(&path, &r)?;
                    out.push(Item::folder(&strip_number(&e.name), Front::default(), kids));
                } else {
                    self.non_binder(&path, &r)?;
                }
            } else if e.is_file && is_markdown(&e.name) {
                self.done += 1;
                (self.progress)(ImportStage::Reading, self.done, self.total);
                if let Some(item) = self.doc(&path, &r, &e)? {
                    out.push(item);
                }
            } else if !is_image(&e.name) {
                self.plan
                    .issue(ImportIssueKind::Skipped, &r, Some(ext_of(&e.name)));
            }
        }
        Ok(out)
    }

    fn non_binder(&mut self, dir: &Path, rel: &str) -> Result<()> {
        let listing = entries(self.fs, dir)?;
        self.skip_links(rel, listing.links);
        for e in listing.kept {
            let r = join(rel, &e.name);
            if e.is_dir {
                self.non_binder(&dir.join(&e.name), &r)?;
            } else if !is_image(&e.name) {
                self.plan
                    .issue(ImportIssueKind::Skipped, &r, Some(ext_of(&e.name)));
            }
        }
        Ok(())
    }

    fn doc(&mut self, path: &Path, rel: &str, e: &Entry) -> Result<Option<Item>> {
        if e.size > MAX_MD {
            self.plan.issue(
                ImportIssueKind::TooLarge,
                rel,
                Some(format!("{} MB", e.size / 1024 / 1024)),
            );
            return Ok(None);
        }
        let bytes = match read_capped(self.fs, path, MAX_MD) {
            Ok(Some(b)) => b,
            Ok(None) => {
                self.plan.issue(
                    ImportIssueKind::TooLarge,
                    rel,
                    Some(format!("{} MB", MAX_MD / 1024 / 1024)),
                );
                return Ok(None);
            }
            Err(err) => {
                self.plan
                    .issue(ImportIssueKind::Unreadable, rel, Some(err.to_string()));
                return Ok(None);
            }
        };
        let (text, enc) = decode(&bytes);
        if let Some(enc) = enc {
            self.plan
                .issue(ImportIssueKind::Encoding, rel, Some(enc.into()));
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let stem = e.name.rsplit_once('.').map_or(e.name.as_str(), |(s, _)| s);
        let (front, body) = match split_front(&text) {
            Front_::None => (Front::default(), text.as_str()),
            Front_::Map(map, body) => {
                let (front, note_errs) = map_front(map);
                for msg in note_errs {
                    self.plan.issue(ImportIssueKind::Malformed, rel, Some(msg));
                }
                (front, body)
            }
            Front_::Bad => {
                self.plan.issue(
                    ImportIssueKind::Malformed,
                    rel,
                    Some("the frontmatter doesn't parse: kept in the text".into()),
                );
                (Front::default(), text.as_str())
            }
        };
        let title = front
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| strip_number(stem));
        let dir_rel = rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
        let body = self.images(body.trim_start_matches('\n'), rel, &dir_rel);
        let links = wiki_links(&body);
        if links > 0 {
            self.plan
                .issue(ImportIssueKind::WikiLinks, rel, Some(links.to_string()));
        }
        Ok(Some(Item::doc(&title, front, body)))
    }

    fn images(&mut self, body: &str, rel: &str, dir_rel: &str) -> String {
        let mut body = body.to_string();
        for span in image_spans(&body.clone()).into_iter().rev() {
            if let Some(md) = self.inline_image(&span.alt, &span.dest, rel, dir_rel) {
                body.replace_range(span.start..span.end, &md);
            }
        }
        let mut out = String::with_capacity(body.len());
        let mut rest = body.as_str();
        while let Some(at) = rest.find("![[") {
            let Some(len) = rest[at + 3..].find("]]") else {
                break;
            };
            let inner = &rest[at + 3..at + 3 + len];
            out.push_str(&rest[..at]);
            let whole = &rest[at..at + 3 + len + 2];
            let (name, caption) = inner.split_once('|').unwrap_or((inner, ""));
            let md = (is_image(name) && !inner.contains('\n'))
                .then(|| self.embed(name.trim(), caption.trim(), rel, dir_rel))
                .flatten();
            out.push_str(md.as_deref().unwrap_or(whole));
            rest = &rest[at + 3 + len + 2..];
        }
        out.push_str(rest);
        out
    }

    fn inline_image(&mut self, alt: &str, dest: &str, rel: &str, dir_rel: &str) -> Option<String> {
        let d = dest.split(['?', '#']).next().unwrap_or("");
        let has_scheme = d.find(':').is_some_and(|c| {
            d[..c]
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "+.-".contains(ch))
        });
        if d.is_empty() || has_scheme || d.starts_with('/') {
            return None;
        }
        let decoded = percent_decode(d).unwrap_or_else(|| d.to_string());
        let Some(target) = join_rel(dir_rel, &decoded) else {
            self.plan
                .issue(ImportIssueKind::ImageMissing, rel, Some(dest.into()));
            return None;
        };
        self.add(alt, &target, rel, dest)
    }

    fn embed(&mut self, name: &str, caption: &str, rel: &str, dir_rel: &str) -> Option<String> {
        let file = name.rsplit('/').next().unwrap_or(name).to_lowercase();
        let found = self.by_name.get(&file).and_then(|paths| {
            paths
                .iter()
                .min_by_key(|p| distance(dir_rel, p.rsplit_once('/').map_or("", |(d, _)| d)))
                .cloned()
        });
        let Some(target) = found else {
            self.plan
                .issue(ImportIssueKind::ImageMissing, rel, Some(name.into()));
            return None;
        };
        let caption = if caption.chars().all(|c| c.is_ascii_digit() || c == 'x') {
            ""
        } else {
            caption
        };
        let alt = caption
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]");
        self.add(&alt, &target, rel, name)
    }

    fn add(&mut self, alt: &str, target: &str, rel: &str, written: &str) -> Option<String> {
        let segs: Vec<&str> = target.split('/').collect();
        let path = segs
            .iter()
            .fold(self.source.to_path_buf(), |p, s| p.join(s));
        if !segs.iter().all(|s| plain_segment(s)) || through_link(self.fs, self.source, &segs) {
            self.plan
                .issue(ImportIssueKind::ImageMissing, rel, Some(written.into()));
            return None;
        }
        let bytes = match read_capped(self.fs, &path, MAX_INPUT) {
            Ok(Some(b)) => b,
            Ok(None) => {
                self.plan
                    .issue(ImportIssueKind::TooLarge, rel, Some(written.into()));
                return None;
            }
            Err(_) => {
                self.plan
                    .issue(ImportIssueKind::ImageMissing, rel, Some(written.into()));
                return None;
            }
        };
        let name = target.rsplit('/').next().unwrap_or(target);
        match self.plan.images.add(name, &bytes) {
            Ok(file) => Some(asset_image(alt, &file)),
            Err(e) => {
                let why = match e {
                    Error::Invalid(m) => m,
                    other => other.to_string(),
                };
                self.plan.issue(
                    ImportIssueKind::ImageUnsupported,
                    rel,
                    Some(format!("{written}: {why}")),
                );
                None
            }
        }
    }
}

fn join(rel: &str, name: &str) -> String {
    if rel.is_empty() {
        name.to_string()
    } else {
        format!("{rel}/{name}")
    }
}

fn join_rel(dir: &str, path: &str) -> Option<String> {
    let mut segs: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for s in path.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                segs.pop()?;
            }
            s if plain_segment(s) => segs.push(s),
            _ => return None,
        }
    }
    (!segs.is_empty()).then(|| segs.join("/"))
}

fn distance(a: &str, b: &str) -> usize {
    let sa: Vec<&str> = a.split('/').filter(|s| !s.is_empty()).collect();
    let sb: Vec<&str> = b.split('/').filter(|s| !s.is_empty()).collect();
    let common = sa.iter().zip(&sb).take_while(|(x, y)| x == y).count();
    sa.len() + sb.len() - 2 * common
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(s.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn wiki_links(body: &str) -> usize {
    let mut n = 0;
    let mut rest = body;
    while let Some(at) = rest.find("[[") {
        let after = &rest[at + 2..];
        let Some(end) = after.find("]]") else {
            break;
        };
        let embed = at > 0 && rest.as_bytes()[at - 1] == b'!';
        if !embed && !after[..end].contains('\n') {
            n += 1;
        }
        rest = &after[end + 2..];
    }
    n
}

pub fn decode(bytes: &[u8]) -> (String, Option<&'static str>) {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return (String::from_utf8_lossy(rest).into_owned(), None);
    }
    if bytes.starts_with(b"\xFF\xFE") {
        let (t, _, _) = encoding_rs::UTF_16LE.decode(bytes);
        return (t.trim_start_matches('\u{feff}').to_string(), Some("UTF-16"));
    }
    if bytes.starts_with(b"\xFE\xFF") {
        let (t, _, _) = encoding_rs::UTF_16BE.decode(bytes);
        return (t.trim_start_matches('\u{feff}').to_string(), Some("UTF-16"));
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), None),
        Err(_) => {
            let (t, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            (t.into_owned(), Some("Windows-1252"))
        }
    }
}

#[allow(non_camel_case_types)]
enum Front_<'a> {
    None,
    Map(serde_json::Map<String, JsonValue>, &'a str),
    Bad,
}

fn split_front(text: &str) -> Front_<'_> {
    let Some(rest) = text.strip_prefix("---\n") else {
        return Front_::None;
    };
    let mut end = None;
    let mut pos = 0;
    for line in rest.split_inclusive('\n') {
        let l = line.trim_end_matches('\n');
        if l == "---" || l == "..." {
            end = Some((pos, pos + line.len()));
            break;
        }
        pos += line.len();
    }
    let Some((yaml_end, body_start)) = end else {
        return Front_::None;
    };
    let yaml = &rest[..yaml_end];
    match from_yaml::<JsonValue>(yaml.as_bytes()) {
        Ok(JsonValue::Object(map)) => Front_::Map(map, &rest[body_start..]),
        Ok(JsonValue::Null) => Front_::Map(Default::default(), &rest[body_start..]),
        Ok(_) => Front_::None,
        Err(_) => Front_::Bad,
    }
}

fn scalar(v: &JsonValue) -> Option<String> {
    match v {
        JsonValue::String(s) => Some(s.trim().to_string()),
        JsonValue::Number(n) => Some(n.to_string()),
        JsonValue::Bool(b) => Some(b.to_string()),
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

fn map_front(map: serde_json::Map<String, JsonValue>) -> (Front, Vec<String>) {
    let mut f = Front::default();
    let mut issues = Vec::new();
    for (key, value) in map {
        match key.as_str() {
            "title" => f.title = scalar(&value),
            "tags" | "keywords" => {
                let list: Vec<String> = match &value {
                    JsonValue::Array(a) => a.iter().filter_map(scalar).collect(),
                    other => scalar(other)
                        .map(|s| s.split(',').map(str::to_string).collect())
                        .unwrap_or_default(),
                };
                for k in list {
                    let k = k.trim().trim_start_matches('#').trim().to_string();
                    if !k.is_empty() && !f.keywords.contains(&k) {
                        f.keywords.push(k);
                    }
                }
            }
            "summary" | "synopsis" | "description" => {
                if f.synopsis.is_none() {
                    f.synopsis = scalar(&value);
                }
            }
            "status" => f.status = scalar(&value),
            "label" => f.label = scalar(&value),
            "author_note_before" | "author_note_after" => {
                if let Some(raw) = value.as_str() {
                    match crate::project::format::normalize_author_note(raw) {
                        Ok(Some(valid)) => {
                            f.extra.insert(key, JsonValue::String(valid));
                        }
                        Ok(None) => {}
                        Err(_) => {
                            issues.push(format!(
                                "{key} exceeded the author's note limit and was omitted"
                            ));
                        }
                    }
                } else if !value.is_null() {
                    issues.push(format!("{key} was not text and was omitted"));
                }
            }
            "id" | "trashed_from" => {}
            _ => {
                f.extra.insert(key, value);
            }
        }
    }
    (f, issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings() {
        assert_eq!(decode(b"caf\xc3\xa9"), ("café".into(), None));
        assert_eq!(decode(b"\xEF\xBB\xBFx"), ("x".into(), None));
        assert_eq!(decode(b"caf\xe9"), ("café".into(), Some("Windows-1252")));
        assert_eq!(
            decode(b"\xFF\xFEc\x00a\x00f\x00\xe9\x00"),
            ("café".into(), Some("UTF-16"))
        );
    }

    #[test]
    fn frontmatter_mapping() {
        let Front_::Map(map, body) = split_front(
            "---\ntitle: Prolog\ntags: [hujan, \"#malam\"]\nsummary: Hujan pertama.\naliases: [a, b]\nid: x\n---\nBody\n",
        ) else {
            panic!()
        };
        assert_eq!(body, "Body\n");
        let (f, errs) = map_front(map);
        assert!(errs.is_empty());
        assert_eq!(f.title.as_deref(), Some("Prolog"));
        assert_eq!(f.keywords, ["hujan", "malam"]);
        assert_eq!(f.synopsis.as_deref(), Some("Hujan pertama."));
        assert!(f.extra.contains_key("aliases") && !f.extra.contains_key("id"));
        let Front_::Map(map, _) = split_front("---\nkeywords: \"a, #b ,\"\n---\n") else {
            panic!()
        };
        assert_eq!(map_front(map).0.keywords, ["a", "b"]);
        assert!(matches!(
            split_front("---\nkey: [unclosed\n---\nx"),
            Front_::Bad
        ));
        assert!(matches!(
            split_front("---\nJust prose.\n---\nx"),
            Front_::None
        ));
        assert!(matches!(split_front("No frontmatter"), Front_::None));
    }

    #[test]
    fn links_paths_and_distance() {
        assert_eq!(wiki_links("[[Pagi]] and ![[x.png]] and [[a|b]]"), 2);
        assert_eq!(
            join_rel("02 Bagian Satu", "../attachments/rain.png").as_deref(),
            Some("attachments/rain.png")
        );
        assert_eq!(join_rel("", "../x.png"), None);
        for hostile in [
            "..\\..\\secret.png",
            "sub\\..\\..\\secret.png",
            "C:\\secret.png",
            "C:secret.png",
            "a/C:/secret.png",
            "nul\0.png",
        ] {
            assert_eq!(join_rel("notes", hostile), None, "{hostile:?}");
        }
        let decoded = percent_decode("%5c..%5csecret.png").unwrap();
        assert_eq!(decoded, "\\..\\secret.png");
        assert_eq!(join_rel("notes", &decoded), None);
        assert_eq!(join_rel("a/b", "../../../x.png"), None);
        assert_eq!(distance("a/b", "a/c"), 2);
        assert_eq!(distance("a", "a"), 0);
    }
}
