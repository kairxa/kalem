use serde::Serialize;

use super::{FieldsMap, TargetsFile, field_line, flow_map, flow_seq, to_yaml};

pub fn replace_order_line(file: &[u8], order: &[String]) -> Option<Vec<u8>> {
    replace_flow_line(file, "order", ('[', ']'), &to_yaml(&OrderOnly { order }))
}

pub fn replace_targets_line(file: &[u8], targets: &TargetsFile) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(file).ok()?;
    let yaml = to_yaml(&TargetsOnly { targets });
    let new = yaml.strip_suffix('\n').unwrap_or(&yaml);
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = lines
        .first()
        .filter(|l| l.ends_with("\r\n"))
        .map_or("\n", |_| "\r\n");
    let at = |key: &str| top_level_line(&lines, key);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match at("targets") {
        Some(Err(())) => return None,
        Some(Ok(i)) => {
            let end = entry_end(&lines, i);
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let comment = trailing_comment(&head["targets:".len()..]);
            let ending = &lines[end - 1][lines[end - 1].trim_end_matches(['\n', '\r']).len()..];
            out.splice(i..end, [format!("{new}{comment}{ending}")]);
        }
        None => {
            let after = ["lang", "title", "id", "format"]
                .iter()
                .find_map(|k| at(k).and_then(Result::ok));
            let i = after.map_or(0, |i| entry_end(&lines, i));
            if i > 0 && !out[i - 1].ends_with('\n') {
                out[i - 1].push_str(nl);
            }
            out.insert(i, format!("{new}{nl}"));
        }
    }
    Some(out.concat().into_bytes())
}

pub fn replace_fields_block(file: &[u8], old: &FieldsMap, new: &FieldsMap) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(file).ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = lines
        .first()
        .filter(|l| l.ends_with("\r\n"))
        .map_or("\n", |_| "\r\n");
    let key_line = |key: &str, start: usize, end: usize| -> Option<usize> {
        let prefix = format!("{}:", to_yaml(&key).trim_end());
        (start..end).find(|&i| {
            let l = lines[i].trim_start_matches(' ');
            l.len() < lines[i].len()
                && l.strip_prefix(prefix.as_str())
                    .is_some_and(|r| r.starts_with([' ', '\r', '\n']) || r.is_empty())
        })
    };
    let kept = |key: &str, start: usize, end: usize| -> Option<String> {
        let i = key_line(key, start, end)?;
        let indent = lines[i].len() - lines[i].trim_start_matches(' ').len();
        let continued = lines.get(i + 1).is_some_and(|n| {
            i + 1 < end && n.len() - n.trim_start_matches([' ', '\t']).len() > indent
        });
        (!continued).then(|| lines[i].trim_end_matches(['\n', '\r']).to_string())
    };
    let block = |start: usize, end: usize| -> Vec<String> {
        let starts: Vec<(usize, &str)> = old
            .0
            .iter()
            .filter_map(|(k, _)| key_line(k, start, end).map(|i| (i, k.as_str())))
            .collect();
        let mut comments: Vec<(Option<&str>, String)> = (start..end)
            .filter(|&i| lines[i].trim_start().starts_with('#'))
            .map(|i| {
                let below = starts
                    .iter()
                    .filter(|(s, _)| *s > i)
                    .min_by_key(|(s, _)| *s);
                let line = lines[i].trim_end_matches(['\n', '\r']);
                (below.map(|(_, k)| *k), format!("{line}{nl}"))
            })
            .collect();
        let mut out = Vec::new();
        for (k, v) in &new.0 {
            comments.retain(|(anchor, c)| {
                let here = *anchor == Some(k.as_str());
                if here {
                    out.push(c.clone());
                }
                !here
            });
            let same = old.get(k) == Some(v);
            let line = same
                .then(|| kept(k, start, end))
                .flatten()
                .unwrap_or_else(|| field_line(k, v));
            out.push(format!("{line}{nl}"));
        }
        out.extend(comments.into_iter().map(|(_, c)| c));
        out
    };
    let at = |key: &str| top_level_line(&lines, key);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match at("fields") {
        Some(Err(())) => return None,
        Some(Ok(i)) => {
            let end = entry_end(&lines, i);
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let comment = trailing_comment(&head["fields:".len()..]);
            let mut new_lines = vec![format!("fields:{comment}{nl}")];
            new_lines.extend(block(i + 1, end));
            out.splice(i..end, new_lines);
        }
        None => {
            let after = [
                "plotlines",
                "statuses",
                "labels",
                "targets",
                "lang",
                "title",
                "id",
            ]
            .iter()
            .find_map(|k| at(k).and_then(Result::ok));
            let i = after.map_or(lines.len(), |i| entry_end(&lines, i));
            if i > 0 && !out[i - 1].ends_with('\n') {
                out[i - 1].push_str(nl);
            }
            let mut new_lines = vec![format!("fields:{nl}")];
            new_lines.extend(block(0, 0));
            out.splice(i..i, new_lines);
        }
    }
    Some(out.concat().into_bytes())
}

pub fn top_level_line<S: AsRef<str>>(lines: &[S], key: &str) -> Option<Result<usize, ()>> {
    let prefix = format!("{key}:");
    let mut hits = lines
        .iter()
        .map(AsRef::as_ref)
        .enumerate()
        .filter(|(_, l)| {
            l.strip_prefix(prefix.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n']))
        });
    let first = hits.next()?.0;
    Some(if hits.next().is_some() {
        Err(())
    } else {
        Ok(first)
    })
}

pub fn entry_end<S: AsRef<str>>(lines: &[S], i: usize) -> usize {
    let mut end = i + 1;
    while lines
        .get(end)
        .is_some_and(|l| l.as_ref().starts_with([' ', '\t']))
    {
        end += 1;
    }
    end
}

pub fn trailing_comment(value: &str) -> &str {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    let mut chars = value.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match quote {
            Some('"') if c == '\\' => {
                let _ = chars.next();
                prev = ' ';
                continue;
            }
            Some('\'') if c == '\'' && chars.peek().is_some_and(|(_, next)| *next == '\'') => {
                let _ = chars.next();
                prev = '\'';
                continue;
            }
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '\'' | '"' if matches!(prev, ' ' | '\t' | ':' | ',' | '[' | '{' | '-') => {
                    quote = Some(c);
                }
                '[' | '{' => depth += 1,
                ']' | '}' => depth -= 1,
                '#' if depth == 0 && (prev == ' ' || prev == '\t') => {
                    let start = value[..i].trim_end().len();
                    return &value[start..];
                }
                _ => {}
            },
        }
        prev = c;
    }
    ""
}

fn replace_flow_line(
    file: &[u8],
    key: &str,
    brackets: (char, char),
    yaml: &str,
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(file).ok()?;
    let prefix = format!("{key}:");
    let mut out = String::with_capacity(text.len() + 16);
    let mut found = false;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        if let Some(value) = content.strip_prefix(prefix.as_str()) {
            let value = value.trim();
            if found || !(value.starts_with(brackets.0) && value.ends_with(brackets.1)) {
                return None;
            }
            found = true;
            out.push_str(yaml.strip_suffix('\n').unwrap_or(yaml));
            out.push_str(&line[content.len()..]);
        } else {
            out.push_str(line);
        }
    }
    found.then(|| out.into_bytes())
}

#[derive(Serialize)]
struct OrderOnly<'a> {
    #[serde(serialize_with = "flow_seq")]
    order: &'a [String],
}

#[derive(Serialize)]
struct TargetsOnly<'a> {
    #[serde(serialize_with = "flow_map")]
    targets: &'a TargetsFile,
}
