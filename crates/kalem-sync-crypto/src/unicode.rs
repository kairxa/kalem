use unicode_normalization::UnicodeNormalization;

use super::unicode_tables as tables;

pub use tables::UNICODE_VERSION;

fn in_ranges(ranges: &[(u32, u32)], cp: u32) -> bool {
    let i = ranges.partition_point(|&(lo, _)| lo <= cp);
    i > 0 && cp <= ranges[i - 1].1
}

fn in_map<'a>(map: &[(u32, &'a str)], cp: u32) -> Option<&'a str> {
    map.binary_search_by_key(&cp, |&(from, _)| from)
        .ok()
        .map(|i| map[i].1)
}

#[derive(Clone, Copy)]
enum Form {
    Nfc,
    Nfd,
    Nfkc,
}

fn normalize(run: &str, form: Form) -> String {
    match form {
        Form::Nfc => run.nfc().collect(),
        Form::Nfd => run.nfd().collect(),
        Form::Nfkc => run.nfkc().collect(),
    }
}

fn pinned(s: &str, form: Form) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = String::new();
    for ch in s.chars() {
        if in_ranges(tables::ASSIGNED, ch as u32) {
            run.push(ch);
        } else {
            out.push_str(&normalize(&run, form));
            run.clear();
            out.push(ch);
        }
    }
    out.push_str(&normalize(&run, form));
    out
}

#[must_use]
pub fn pinned_nfc(s: &str) -> String {
    pinned(s, Form::Nfc)
}

#[must_use]
pub fn pinned_nfd(s: &str) -> String {
    pinned(s, Form::Nfd)
}

fn full_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let cp = ch as u32;
        match in_map(tables::FOLD_C, cp).or_else(|| in_map(tables::FOLD_F, cp)) {
            Some(to) => out.push_str(to),
            None => out.push(ch),
        }
    }
    out
}

fn simple_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        let cp = ch as u32;
        match in_map(tables::FOLD_C, cp).or_else(|| in_map(tables::FOLD_S, cp)) {
            Some(to) => out.push_str(to),
            None => out.push(ch),
        }
    }
    out
}

#[must_use]
pub fn fold(s: &str) -> Option<String> {
    for ch in s.chars() {
        if !in_ranges(tables::ASSIGNED, ch as u32) {
            return None;
        }
    }
    let folded = normalize(&full_fold(&normalize(s, Form::Nfkc)), Form::Nfkc);
    let mut out: Vec<char> = Vec::new();
    let mut space = false;
    for ch in folded.chars() {
        if tables::WHITE_SPACE.binary_search(&(ch as u32)).is_ok() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
        }
        space = false;
        out.push(ch);
    }
    if out.len() < 3 || out.len() > 64 {
        return None;
    }
    for ch in &out {
        if in_ranges(tables::CONTROL, *ch as u32) {
            return None;
        }
    }
    Some(out.into_iter().collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginKind {
    Username,
    Number,
}

#[must_use]
pub fn fold_login(kind: LoginKind, value: &str) -> Option<String> {
    if kind == LoginKind::Number {
        return if value.len() == 16 && value.bytes().all(|b| b.is_ascii_digit()) {
            Some(value.to_owned())
        } else {
            None
        };
    }
    let folded = fold(value)?;
    let stripped: String = folded.chars().filter(|&c| c != ' ' && c != '-').collect();
    if stripped.len() == 16 && stripped.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(folded)
}

#[must_use]
pub fn skeleton(folded: &str) -> String {
    let mut out = String::with_capacity(folded.len());
    for ch in pinned_nfd(folded).chars() {
        let cp = ch as u32;
        if in_ranges(tables::DEFAULT_IGNORABLE, cp) {
            continue;
        }
        match in_map(tables::CONFUSABLES, cp) {
            Some(to) => out.push_str(to),
            None => out.push(ch),
        }
    }
    pinned_nfd(&full_fold(&out))
}

#[must_use]
pub fn fold_path(path: &str) -> String {
    simple_fold(&pinned_nfc(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_basics() {
        assert_eq!(fold("Pena Biru").as_deref(), Some("pena biru"));
        assert_eq!(fold("Straße").as_deref(), Some("strasse"));
        assert_eq!(fold("  ab  "), None);
        assert_eq!(fold("ab\tcd").as_deref(), Some("ab cd"));
    }

    #[test]
    fn simple_fold_keeps_what_full_changes() {
        assert_eq!(fold_path("Straße.md"), "straße.md");
        assert_eq!(fold("Straße").as_deref(), Some("strasse"));
        assert_eq!(fold_path("Ａ"), "ａ");
    }
}
