use super::*;

pub(super) fn trim_newline(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

pub(super) fn split_frontmatter(bytes: &[u8]) -> Option<(&[u8], &'static str)> {
    let skip = if bytes.starts_with(b"\xEF\xBB\xBF") {
        3
    } else {
        0
    };
    let rest = &bytes[skip..];
    let (open_len, newline) = if rest.starts_with(b"---\n") {
        (4, "\n")
    } else if rest.starts_with(b"---\r\n") {
        (5, "\r\n")
    } else {
        return None;
    };
    let mut pos = open_len;
    while pos <= rest.len() {
        let end = rest[pos..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(rest.len(), |i| pos + i + 1);
        if end == pos {
            break;
        }
        let line = trim_newline(&rest[pos..end]);
        if line == b"---" || line == b"..." {
            return Some((&rest[open_len..pos], newline));
        }
        pos = end;
    }
    None
}

pub(super) fn looks_like_mapping(yaml: &[u8]) -> bool {
    yaml.split(|b| *b == b'\n').any(|line| {
        let line = trim_newline(line);
        !line.is_empty()
            && !line.starts_with(b" ")
            && !line.starts_with(b"\t")
            && !line.starts_with(b"#")
            && !line.starts_with(b"-")
            && line.contains(&b':')
    })
}

fn is_blank_yaml(yaml: &[u8]) -> bool {
    yaml.split(|b| *b == b'\n').all(|line| {
        let line = trim_newline(line);
        line.is_empty() || line.starts_with(b"#")
    })
}

fn has_tab_indent(yaml: &[u8]) -> bool {
    yaml.split(|b| *b == b'\n').any(|line| {
        let trimmed = trim_newline(line);
        let spaces = trimmed
            .iter()
            .take_while(|b| **b == b' ' || **b == b'\t')
            .count();
        trimmed[..spaces].contains(&b'\t')
    })
}

pub(super) fn id_value(line: &[u8]) -> Option<&[u8]> {
    for key in [
        b"id:".as_slice(),
        b"\"id\":".as_slice(),
        b"'id':".as_slice(),
    ] {
        if let Some(value) = line.strip_prefix(key) {
            return Some(value);
        }
    }
    None
}

fn cut_comment(value: &[u8]) -> &[u8] {
    value
        .windows(2)
        .position(|pair| pair == b" #")
        .map_or(value, |i| &value[..i])
}

fn trim_spaces(value: &[u8]) -> &[u8] {
    let mut value = value;
    while value.first().is_some_and(|b| *b == b' ' || *b == b'\t') {
        value = &value[1..];
    }
    while value.last().is_some_and(|b| *b == b' ' || *b == b'\t') {
        value = &value[..value.len() - 1];
    }
    value
}

const REFUSED: [&[u8]; 4] = [b"null", b"Null", b"NULL", b"~"];

fn is_quoted(value: &[u8]) -> bool {
    value.len() >= 2
        && ((value[0] == b'"' && value[value.len() - 1] == b'"')
            || (value[0] == b'\'' && value[value.len() - 1] == b'\''))
}

fn strip_quotes(value: &[u8]) -> &[u8] {
    if is_quoted(value) {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn is_valid_id(value: &[u8]) -> bool {
    Ident::parse(std::str::from_utf8(value).unwrap_or("")).is_some()
}

fn read_lenient(value: &[u8]) -> Option<String> {
    let value = trim_spaces(cut_comment(trim_spaces(value)));
    let quoted = is_quoted(value);
    let value = strip_quotes(value);
    if !quoted && REFUSED.contains(&value) {
        return None;
    }
    is_valid_id(value).then(|| {
        std::str::from_utf8(value)
            .expect("a valid id is UTF-8")
            .to_owned()
    })
}

pub(super) fn id_line(path: &str, bytes: &[u8]) -> Option<String> {
    let yaml = if path.rsplit('/').next().unwrap_or(path) == "_folder.yaml" {
        bytes
    } else {
        split_frontmatter(bytes)?.0
    };
    let mut found = None;
    for line in yaml.split(|b| *b == b'\n') {
        let line = trim_newline(line);
        if id_value(line).is_none() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(line);
    }
    read_lenient(id_value(found?)?)
}

fn strip_tag(value: &[u8]) -> &[u8] {
    if value.first().is_some_and(|b| *b == b'!' || *b == b'&') {
        let end = value
            .iter()
            .position(|b| *b == b' ' || *b == b'\t')
            .unwrap_or(value.len());
        trim_spaces(&value[end..])
    } else {
        value
    }
}

fn unescape_double(middle: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(middle.len());
    let mut chars = middle.iter();
    while let Some(b) = chars.next() {
        if *b != b'\\' {
            out.push(*b);
            continue;
        }
        match chars.next() {
            Some(b'\\') => out.push(b'\\'),
            Some(b'"') => out.push(b'"'),
            Some(b'n') => out.push(b'\n'),
            Some(b't') => out.push(b'\t'),
            Some(b'r') => out.push(b'\r'),
            Some(b'0') => out.push(0),
            _ => return None,
        }
    }
    Some(out)
}

fn read_scalar(value: &[u8]) -> Option<String> {
    let value = trim_spaces(cut_comment(trim_spaces(value)));
    let value = strip_tag(value);
    if value.first().is_some_and(|b| *b == b'"') {
        let middle = value
            .strip_suffix(b"\"")
            .and_then(|v| v.strip_prefix(b"\""))?;
        let unescaped = unescape_double(middle)?;
        return is_valid_id(&unescaped).then(|| {
            std::str::from_utf8(&unescaped)
                .expect("a valid id is UTF-8")
                .to_owned()
        });
    }
    if value.first().is_some_and(|b| *b == b'\'') {
        let middle = value
            .strip_suffix(b"'")
            .and_then(|v| v.strip_prefix(b"'"))?;
        let mut out = Vec::with_capacity(middle.len());
        let mut chars = middle.iter();
        while let Some(b) = chars.next() {
            if *b == b'\'' {
                if chars.next() != Some(&b'\'') {
                    return None;
                }
                out.push(b'\'');
            } else {
                out.push(*b);
            }
        }
        return is_valid_id(&out).then(|| {
            std::str::from_utf8(&out)
                .expect("a valid id is UTF-8")
                .to_owned()
        });
    }
    if REFUSED.contains(&value) {
        return None;
    }
    is_valid_id(value).then(|| {
        std::str::from_utf8(value)
            .expect("a valid id is UTF-8")
            .to_owned()
    })
}

pub(super) fn parser_id(yaml: &[u8]) -> Option<String> {
    yaml.split(|b| *b == b'\n')
        .map(trim_newline)
        .find_map(id_value)
        .and_then(read_scalar)
}

pub(super) enum Parsed {
    Ok(Option<String>),
    Plain,
    Fail,
}

pub(super) fn parse_doc(bytes: &[u8]) -> Parsed {
    if std::str::from_utf8(bytes).is_err() {
        return Parsed::Fail;
    }
    let Some((yaml, _)) = split_frontmatter(bytes) else {
        return Parsed::Ok(None);
    };
    if has_tab_indent(yaml) {
        return Parsed::Fail;
    }
    if is_blank_yaml(yaml) {
        return Parsed::Ok(None);
    }
    if looks_like_mapping(yaml) {
        Parsed::Ok(parser_id(yaml))
    } else {
        Parsed::Plain
    }
}

pub(super) fn parse_folder(bytes: &[u8]) -> Parsed {
    if std::str::from_utf8(bytes).is_err() {
        return Parsed::Fail;
    }
    if is_blank_yaml(bytes) || has_tab_indent(bytes) || !looks_like_mapping(bytes) {
        return Parsed::Fail;
    }
    Parsed::Ok(parser_id(bytes))
}
