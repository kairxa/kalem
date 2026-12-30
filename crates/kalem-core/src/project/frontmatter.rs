#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Split<'a> {
    pub prefix: &'a [u8],
    pub yaml: &'a [u8],
    pub body: &'a [u8],
    pub has_frontmatter: bool,
    pub newline: &'static str,
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use super::format::{
    AUTHOR_NOTE_AFTER_KEY, AUTHOR_NOTE_BEFORE_KEY, COMIC_FORMAT_KEY, COMPILE_KEY, FIRST_FOLIO_KEY,
    FIRST_PAGE_SIDE_KEY, Flow, Front, PAGE_TARGET_KEY, TYPE_KEY, entry_end, from_yaml, to_yaml,
    top_level_line,
};

const INLINE_EXTRA_KEYS: &[&str] = &[
    TYPE_KEY,
    COMPILE_KEY,
    COMIC_FORMAT_KEY,
    FIRST_PAGE_SIDE_KEY,
    FIRST_FOLIO_KEY,
    PAGE_TARGET_KEY,
];

const DOUBLE_QUOTED_EXTRA_KEYS: &[&str] = &[AUTHOR_NOTE_BEFORE_KEY, AUTHOR_NOTE_AFTER_KEY];

pub fn parse(bytes: &[u8]) -> Result<(Split<'_>, Front), String> {
    let s = split(bytes);
    match from_yaml::<Front>(s.yaml) {
        Ok(front) => Ok((s, front)),
        Err(_) if s.has_frontmatter && is_plain_yaml(s.yaml) => {
            Ok((plain(bytes), Front::default()))
        }
        Err(m) => Err(m),
    }
}

pub fn split_doc(bytes: &[u8]) -> Split<'_> {
    parse(bytes).map_or_else(|_| split(bytes), |(s, _)| s)
}

fn is_plain_yaml(yaml: &[u8]) -> bool {
    matches!(from_yaml::<serde_json::Value>(yaml), Ok(v) if !v.is_object() && !v.is_null())
}

fn plain(bytes: &[u8]) -> Split<'_> {
    let bom = if bytes.starts_with(BOM) { 3 } else { 0 };
    Split {
        prefix: &bytes[..bom],
        yaml: &[],
        body: &bytes[bom..],
        has_frontmatter: false,
        newline: "\n",
    }
}

pub fn split(bytes: &[u8]) -> Split<'_> {
    let bom = if bytes.starts_with(BOM) { 3 } else { 0 };
    let rest = &bytes[bom..];
    let none = Split {
        prefix: &bytes[..bom],
        yaml: &[],
        body: rest,
        has_frontmatter: false,
        newline: "\n",
    };
    let (open_len, newline) = if rest.starts_with(b"---\n") {
        (4, "\n")
    } else if rest.starts_with(b"---\r\n") {
        (5, "\r\n")
    } else {
        return none;
    };
    let mut pos = open_len;
    while pos < rest.len() || pos == open_len {
        let end = rest[pos..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(rest.len(), |i| pos + i + 1);
        let line = trim_newline(&rest[pos..end]);
        if line == b"---" || line == b"..." {
            let fm_end = bom + end;
            return Split {
                prefix: &bytes[..fm_end],
                yaml: &rest[open_len..pos],
                body: &bytes[fm_end..],
                has_frontmatter: true,
                newline,
            };
        }
        if end == pos {
            break;
        }
        pos = end;
    }
    none
}

fn trim_newline(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

pub fn has_id_key(yaml: &[u8]) -> bool {
    yaml.split(|&b| b == b'\n')
        .any(|l| l.starts_with(b"id:") || l.starts_with(b"\"id\":") || l.starts_with(b"'id':"))
}

pub fn insert_id(file: &[u8], id: &str) -> Vec<u8> {
    let s = split_doc(file);
    let mut out = Vec::with_capacity(file.len() + 32);
    if s.has_frontmatter {
        let bom = if file.starts_with(BOM) { 3 } else { 0 };
        let open = bom + 3 + s.newline.len();
        out.extend_from_slice(&file[..open]);
        out.extend_from_slice(format!("id: {id}{}", s.newline).as_bytes());
        out.extend_from_slice(&file[open..]);
    } else {
        out.extend_from_slice(s.prefix);
        out.extend_from_slice(format!("---\nid: {id}\n---\n").as_bytes());
        out.extend_from_slice(s.body);
    }
    out
}

pub const FRONT_ORDER: &[&str] = &[
    "id",
    "title",
    "label",
    "status",
    "synopsis",
    AUTHOR_NOTE_BEFORE_KEY,
    AUTHOR_NOTE_AFTER_KEY,
    "keywords",
    "target",
    "meta",
    "trashed_from",
];

pub fn edit_doc_lines(file: &[u8], old: &Front, new: &Front) -> Option<Vec<u8>> {
    edit_doc_lines_in(file, old, new, FRONT_ORDER)
}

pub fn edit_doc_lines_in(file: &[u8], old: &Front, new: &Front, order: &[&str]) -> Option<Vec<u8>> {
    let s = split_doc(file);
    if !s.has_frontmatter {
        return None;
    }
    let bom = if file.starts_with(BOM) { 3 } else { 0 };
    let start = bom + 3 + s.newline.len();
    let yaml = edit_yaml_lines_in(
        std::str::from_utf8(s.yaml).ok()?,
        s.newline,
        old,
        new,
        order,
    )?;
    let mut bytes = file[..start].to_vec();
    bytes.extend_from_slice(yaml.as_bytes());
    bytes.extend_from_slice(&file[start + s.yaml.len()..]);
    let (s_back, back) = parse(&bytes).ok()?;
    (back == *new && s_back.body == s.body).then_some(bytes)
}

pub fn reserialize_verified(block: &[u8], body: &[u8], new: &Front) -> Option<Vec<u8>> {
    let candidate = [block, body].concat();
    let (s_back, back) = parse(&candidate).ok()?;
    (back == *new && s_back.body == body).then_some(candidate)
}

pub fn edit_yaml_lines(yaml: &str, newline: &str, old: &Front, new: &Front) -> Option<String> {
    edit_yaml_lines_in(yaml, newline, old, new, FRONT_ORDER)
}

fn edit_yaml_lines_in(
    yaml: &str,
    newline: &str,
    old: &Front,
    new: &Front,
    order: &[&str],
) -> Option<String> {
    let mut rest = new.clone();
    for &key in INLINE_EXTRA_KEYS.iter().chain(DOUBLE_QUOTED_EXTRA_KEYS) {
        match old.extra.get(key) {
            Some(v) => rest.extra.insert(key.into(), v.clone()),
            None => rest.extra.remove(key),
        };
    }
    rest.title.clone_from(&old.title);
    rest.label.clone_from(&old.label);
    rest.status.clone_from(&old.status);
    rest.synopsis.clone_from(&old.synopsis);
    rest.keywords.clone_from(&old.keywords);
    rest.target = old.target;
    rest.meta.clone_from(&old.meta);
    rest.trashed_from.clone_from(&old.trashed_from);
    if rest != *old {
        return None;
    }
    let text = |v: &Option<String>| v.clone().map(JsonValue::String);
    let list = |v: &Vec<String>| (!v.is_empty()).then(|| JsonValue::from(v.clone()));
    let tops = [
        ("title", text(&old.title), text(&new.title)),
        ("label", text(&old.label), text(&new.label)),
        ("status", text(&old.status), text(&new.status)),
        ("synopsis", text(&old.synopsis), text(&new.synopsis)),
        ("keywords", list(&old.keywords), list(&new.keywords)),
        (
            "target",
            old.target.map(Into::into),
            new.target.map(Into::into),
        ),
        (
            "trashed_from",
            text(&old.trashed_from),
            text(&new.trashed_from),
        ),
    ];
    let mut lines: Vec<String> = yaml.split_inclusive('\n').map(str::to_string).collect();
    for (key, before, after) in tops {
        if before != after {
            set_top(&mut lines, newline, key, after.as_ref(), order)?;
        }
    }
    if old.meta != new.meta {
        set_meta(&mut lines, newline, &old.meta, &new.meta, order)?;
    }
    for &key in DOUBLE_QUOTED_EXTRA_KEYS {
        let (before, after) = (old.extra.get(key), new.extra.get(key));
        if before != after {
            let line = match after {
                Some(v) => Some(render_double_quoted(key, v)?),
                None => None,
            };
            let order_keys: Vec<&str> = if order.contains(&key) {
                order.to_vec()
            } else {
                order.iter().copied().chain([key]).collect()
            };
            set_top_line_mode(&mut lines, newline, key, line, &order_keys, true)?;
        }
    }
    for &key in INLINE_EXTRA_KEYS {
        let (before, after) = (old.extra.get(key), new.extra.get(key));
        if before != after {
            let line = match after {
                Some(v) => Some(render(key, v)?),
                None => None,
            };
            let keys: Vec<String> = lines
                .iter()
                .filter_map(|l| top_level_key(l))
                .map(str::to_string)
                .collect();
            let extra_order: Vec<&str> = keys.iter().map(String::as_str).chain([key]).collect();
            set_top_line(&mut lines, newline, key, line, &extra_order)?;
        }
    }
    Some(lines.concat())
}

fn render_double_quoted(key: &str, value: &JsonValue) -> Option<String> {
    let text = value.as_str()?;
    let quoted = to_yaml(&serde_saphyr::DoubleQuoted(text));
    let line = quoted.strip_suffix('\n').unwrap_or(&quoted);
    (!line.contains('\n')).then(|| format!("{key}: {line}"))
}

fn render(key: &str, value: &JsonValue) -> Option<String> {
    let mut m = std::collections::BTreeMap::new();
    m.insert(key, Flow(value));
    let y = to_yaml(&m);
    let line = y.strip_suffix('\n').unwrap_or(&y);
    (!line.contains('\n')).then(|| line.to_string())
}

fn top_level_key(line: &str) -> Option<&str> {
    if line.starts_with([' ', '\t', '#', '-']) {
        return None;
    }
    let (key, _) = line.split_once(':')?;
    (!key.is_empty() && !key.contains([' ', '"', '\''])).then_some(key)
}

fn ending(line: &str) -> &str {
    &line[line.trim_end_matches(['\n', '\r']).len()..]
}

fn find_top(lines: &[String], key: &str) -> Result<Option<(usize, usize)>, ()> {
    match top_level_line(lines, key) {
        None => Ok(None),
        Some(Err(())) => Err(()),
        Some(Ok(i)) => Ok(Some((i, entry_end(lines, i)))),
    }
}

fn insert_at(lines: &[String], key: &str, order: &[&str]) -> Option<usize> {
    let pos = order.iter().position(|k| *k == key)?;
    for k in order[..pos].iter().rev() {
        if let Some((_, end)) = find_top(lines, k).ok()? {
            return Some(end);
        }
    }
    Some(0)
}

fn insert_lines(lines: &mut Vec<String>, newline: &str, at: usize, new: Vec<String>) {
    if at > 0 && !lines[at - 1].ends_with('\n') {
        lines[at - 1].push_str(newline);
    }
    lines.splice(at..at, new);
}

fn set_top(
    lines: &mut Vec<String>,
    newline: &str,
    key: &str,
    value: Option<&JsonValue>,
    order: &[&str],
) -> Option<()> {
    let line = match value {
        Some(v) => Some(render(key, v)?),
        None => None,
    };
    set_top_line(lines, newline, key, line, order)
}

pub fn set_top_line(
    lines: &mut Vec<String>,
    newline: &str,
    key: &str,
    line: Option<String>,
    order: &[&str],
) -> Option<()> {
    set_top_line_mode(lines, newline, key, line, order, false)
}

fn set_top_line_mode(
    lines: &mut Vec<String>,
    newline: &str,
    key: &str,
    line: Option<String>,
    order: &[&str],
    allow_block_replace: bool,
) -> Option<()> {
    match (find_top(lines, key).ok()?, line) {
        (Some((i, end)), line) => {
            let value = lines[i][key.len() + 1..].trim();
            if !allow_block_replace && (end > i + 1 || value.starts_with(['|', '>'])) {
                return None;
            }
            match line {
                Some(l) => {
                    let nl = match ending(&lines[i]) {
                        "" => newline,
                        e => e,
                    };
                    lines.splice(i..end, [format!("{l}{nl}")]);
                }
                None => {
                    lines.drain(i..end);
                }
            }
        }
        (None, Some(l)) => {
            let at = insert_at(lines, key, order)?;
            insert_lines(lines, newline, at, vec![format!("{l}{newline}")]);
        }
        (None, None) => {}
    }
    Some(())
}

struct Child {
    key: String,
    start: usize,
    end: usize,
}

fn children(block: &[String], indent: &str) -> Vec<Child> {
    let mut out: Vec<Child> = Vec::new();
    for (i, l) in block.iter().enumerate() {
        let depth = l.len() - l.trim_start_matches(' ').len();
        let body = l.trim_start_matches(' ').trim_end_matches(['\n', '\r']);
        if depth > indent.len() && !body.is_empty() {
            if let Some(last) = out.last_mut().filter(|c| c.end == i) {
                last.end = i + 1;
            }
        } else if depth == indent.len() && !body.is_empty() && !body.starts_with('#') {
            let key = body.split_once(':').map_or(body, |(k, _)| k);
            out.push(Child {
                key: key.to_string(),
                start: i,
                end: i + 1,
            });
        }
    }
    out
}

fn plain_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

fn set_meta(
    lines: &mut Vec<String>,
    newline: &str,
    old: &BTreeMap<String, JsonValue>,
    new: &BTreeMap<String, JsonValue>,
    order: &[&str],
) -> Option<()> {
    let mut changed: Vec<&String> = old
        .keys()
        .chain(new.keys())
        .filter(|k| old.get(*k) != new.get(*k))
        .collect();
    changed.sort();
    changed.dedup();
    if !changed.iter().all(|k| plain_key(k)) {
        return None;
    }
    let Some((i, mut end)) = find_top(lines, "meta").ok()? else {
        if !old.is_empty() {
            return None;
        }
        let at = insert_at(lines, "meta", order)?;
        let mut block = vec![format!("meta:{newline}")];
        for (k, v) in new {
            block.push(format!("  {}{newline}", render(k, v)?));
        }
        insert_lines(lines, newline, at, block);
        return Some(());
    };
    let head = lines[i]["meta:".len()..].trim();
    if !head.is_empty() && !head.starts_with('#') {
        return None;
    }
    let indent = lines[i + 1..end]
        .iter()
        .find(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map_or("  ".to_string(), |l| {
            " ".repeat(l.len() - l.trim_start_matches(' ').len())
        });
    if indent.is_empty() {
        return None;
    }
    for key in changed {
        let kids = children(&lines[i + 1..end], &indent);
        let found = kids.iter().find(|c| c.key == *key);
        match (found, new.get(key)) {
            (Some(c), value) => {
                if c.end > c.start + 1 {
                    return None;
                }
                let at = i + 1 + c.start;
                match value {
                    Some(v) => {
                        let nl = match ending(&lines[at]) {
                            "" => newline,
                            e => e,
                        };
                        lines[at] = format!("{indent}{}{nl}", render(key, v)?);
                    }
                    None => {
                        lines.remove(at);
                        end -= 1;
                    }
                }
            }
            (None, Some(v)) => {
                let rel = kids
                    .iter()
                    .find(|c| c.key.as_str() > key.as_str())
                    .map(|c| c.start)
                    .or_else(|| kids.last().map(|c| c.end))
                    .unwrap_or(0);
                let line = format!("{indent}{}{newline}", render(key, v)?);
                insert_lines(lines, newline, i + 1 + rel, vec![line]);
                end += 1;
            }
            (None, None) => {}
        }
    }
    if children(&lines[i + 1..end], &indent).is_empty() {
        lines.drain(i..end);
    }
    Some(())
}

pub fn block(yaml: &str) -> Vec<u8> {
    format!("---\n{yaml}---\n").into_bytes()
}

pub fn edit_folder_lines(
    file: &[u8],
    old: &super::format::FolderFile,
    new: &super::format::FolderFile,
) -> Option<Vec<u8>> {
    if old.order != new.order {
        return None;
    }
    let text = std::str::from_utf8(file).ok()?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let out = edit_yaml_lines(text, nl, &old.front, &new.front)?;
    let back: super::format::FolderFile = super::format::from_yaml(out.as_bytes()).ok()?;
    (back == *new).then(|| out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(s: &str) -> (String, String, String) {
        let x = split(s.as_bytes());
        let f = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
        (f(x.prefix), f(x.yaml), f(x.body))
    }

    #[test]
    fn basic_split() {
        let (p, y, b) = parts("---\nid: a\n---\nHello\n");
        assert_eq!(
            (p.as_str(), y.as_str(), b.as_str()),
            ("---\nid: a\n---\n", "id: a\n", "Hello\n")
        );
    }

    #[test]
    fn crlf_split() {
        let (p, y, b) = parts("---\r\nid: a\r\n---\r\nHi\r\n");
        assert_eq!(p, "---\r\nid: a\r\n---\r\n");
        assert_eq!(y, "id: a\r\n");
        assert_eq!(b, "Hi\r\n");
    }

    #[test]
    fn empty_frontmatter_and_empty_body() {
        let (p, y, b) = parts("---\n---\n");
        assert_eq!((p.as_str(), y.as_str(), b.as_str()), ("---\n---\n", "", ""));
        let (p, y, b) = parts("---\nid: a\n---");
        assert_eq!(
            (p.as_str(), y.as_str(), b.as_str()),
            ("---\nid: a\n---", "id: a\n", "")
        );
    }

    #[test]
    fn no_frontmatter() {
        assert_eq!(
            parts("Just text\n---\n"),
            (String::new(), String::new(), "Just text\n---\n".into())
        );
        assert_eq!(parts("---not\n---\n").2, "---not\n---\n");
        assert_eq!(parts("---\nid: a\nbody").2, "---\nid: a\nbody");
        assert_eq!(parts("").2, "");
        assert_eq!(parts("---").2, "---");
    }

    #[test]
    fn bom_goes_to_prefix() {
        let (p, _, b) = parts("\u{feff}---\nid: a\n---\nX");
        assert_eq!(p, "\u{feff}---\nid: a\n---\n");
        assert_eq!(b, "X");
        let (p, _, b) = parts("\u{feff}X");
        assert_eq!((p.as_str(), b.as_str()), ("\u{feff}", "X"));
    }

    #[test]
    fn body_thematic_break_is_not_a_delimiter() {
        let (_, y, b) = parts("---\nid: a\n---\nOne\n---\nTwo\n");
        assert_eq!(y, "id: a\n");
        assert_eq!(b, "One\n---\nTwo\n");
    }

    #[test]
    fn insert_id_is_minimal() {
        assert_eq!(
            insert_id(b"---\ntitle: X # mine\n---\nBody", "abcdefgh"),
            b"---\nid: abcdefgh\ntitle: X # mine\n---\nBody"
        );
        assert_eq!(
            insert_id(b"Body\n", "abcdefgh"),
            b"---\nid: abcdefgh\n---\nBody\n"
        );
        assert_eq!(
            insert_id(b"---\r\ntitle: X\r\n---\r\nB", "abcdefgh"),
            b"---\r\nid: abcdefgh\r\ntitle: X\r\n---\r\nB"
        );
        assert_eq!(
            insert_id(b"---\n---\n", "abcdefgh"),
            b"---\nid: abcdefgh\n---\n"
        );
    }

    #[test]
    fn prose_between_scene_breaks_is_body() {
        let file = "---\nThe rain had stopped.\n---\nShe left.";
        let (s, front) = parse(file.as_bytes()).unwrap();
        assert!(!s.has_frontmatter);
        assert_eq!(s.body, file.as_bytes());
        assert_eq!(front, Front::default());
        assert_eq!(
            split_doc(b"---\n- a\n- b\n---\nx").body,
            b"---\n- a\n- b\n---\nx"
        );
        assert!(parse(b"---\n---\nBody").unwrap().0.has_frontmatter);
        assert!(parse(b"---\ntitle: [unclosed\n---\nx").is_err());
        assert_eq!(
            insert_id(file.as_bytes(), "abcdefgh"),
            format!("---\nid: abcdefgh\n---\n{file}").as_bytes()
        );
    }

    fn edit_lines(file: &[u8], edit: impl Fn(&mut Front)) -> Option<String> {
        let (_, old) = parse(file).unwrap();
        let mut new = old.clone();
        edit(&mut new);
        edit_doc_lines(file, &old, &new).map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn scalar_line_edits_are_minimal() {
        let f = b"---\nid: a\ntitle: T # mine\nstatus: draft\nmeta:\n  x: [1, 2]\n---\nBody";
        let set = |edit: &dyn Fn(&mut Front)| edit_lines(f, edit);
        assert_eq!(
            set(&|f| f.status = Some("done".into())).unwrap(),
            "---\nid: a\ntitle: T # mine\nstatus: done\nmeta:\n  x: [1, 2]\n---\nBody"
        );
        assert_eq!(
            set(&|f| f.status = None).unwrap(),
            "---\nid: a\ntitle: T # mine\nmeta:\n  x: [1, 2]\n---\nBody"
        );
        assert_eq!(
            set(&|f| f.label = Some("scene".into())).unwrap(),
            "---\nid: a\ntitle: T # mine\nlabel: scene\nstatus: draft\nmeta:\n  x: [1, 2]\n---\nBody"
        );
        assert_eq!(
            edit_lines(b"---\nstatus: draft\n---\nB", |f| f.label =
                Some("x".into()))
            .unwrap(),
            "---\nlabel: x\nstatus: draft\n---\nB"
        );
        assert_eq!(set(&|f| f.label = None).unwrap().as_bytes(), f);
        let crlf = edit_lines(b"---\r\nid: a\r\n---\r\nB", |f| {
            f.status = Some("todo".into())
        });
        assert_eq!(crlf.unwrap(), "---\r\nid: a\r\nstatus: todo\r\n---\r\nB");
        assert_eq!(
            edit_lines(b"---\nstatus: |\n  x\n---\n", |f| f.status =
                Some("a".into())),
            None
        );
        assert_eq!(
            edit_lines(b"---\nstatus: a\n  b\n---\n", |f| f.status = None),
            None
        );
        assert_eq!(edit_lines(b"Body", |f| f.status = Some("a".into())), None);
        assert!(
            edit_lines(f, |f| {
                f.extra.insert("type".into(), "comic".into());
                f.extra.insert("comic_format".into(), "manga".into());
                f.extra.insert("first_page_side".into(), "left".into());
                f.extra.insert("first_folio".into(), 3.into());
                f.extra.insert("page_target".into(), 24.into());
            })
            .is_some()
        );
        assert_eq!(
            edit_lines(f, |f| {
                f.extra.insert("unknown_extra".into(), "x".into());
            }),
            None
        );
    }

    #[test]
    fn id_key_detection() {
        assert!(has_id_key(b"title: a\nid:\n"));
        assert!(!has_id_key(b"title: a\nmeta:\n  id: x\n"));
    }

    #[test]
    fn author_notes_roundtrip_and_block_scalar_replace() {
        let src = "\u{feff}---\r\nid: a\r\ntitle: T # keep comment\r\nauthor_note_before: |\r\n  Old line 1\r\n  Old line 2\r\n---\r\nBody prose.\r\n";
        let (s, old) = parse(src.as_bytes()).unwrap();
        assert_eq!(
            old.author_note_before().as_deref(),
            Some("Old line 1\nOld line 2")
        );
        let mut next = old.clone();
        next.extra.insert(
            AUTHOR_NOTE_BEFORE_KEY.into(),
            JsonValue::String("Say \"hi\": #not-comment\n---\n...\nend".into()),
        );
        next.extra.insert(
            AUTHOR_NOTE_AFTER_KEY.into(),
            JsonValue::String("Thanks for reading!".into()),
        );
        let out = edit_doc_lines(src.as_bytes(), &old, &next).unwrap();
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(text.contains("title: T # keep comment"));
        let (s2, parsed) = parse(&out).unwrap();
        assert_eq!(parsed, next);
        assert_eq!(s2.body, s.body);

        let mut cleared = parsed.clone();
        cleared.extra.remove(AUTHOR_NOTE_BEFORE_KEY);
        let out2 = edit_doc_lines(&out, &parsed, &cleared).unwrap();
        let (s3, parsed2) = parse(&out2).unwrap();
        assert_eq!(parsed2, cleared);
        assert_eq!(s3.body, s.body);

        let non_str = b"---\nid: a\nauthor_note_before: [1, 2]\n---\nBody\n";
        let (_, old_ns) = parse(non_str).unwrap();
        assert_eq!(old_ns.author_note_before(), None);
        let patch = crate::model::MetaPatch {
            status: Some(Some("draft".into())),
            ..Default::default()
        };
        let mut updated = old_ns.clone();
        updated.apply(&patch);
        assert_eq!(
            updated.extra.get(AUTHOR_NOTE_BEFORE_KEY),
            Some(&serde_json::json!([1, 2]))
        );
    }
}
