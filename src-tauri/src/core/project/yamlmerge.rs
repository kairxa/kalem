use std::collections::BTreeMap;

use serde_json::Value as JsonValue;

use super::format::{from_yaml, to_yaml, top_level_line, trailing_comment};
use super::plot::{Sub, indent_of, is_note, parse_subs};

pub(super) fn bare(l: &str) -> &str {
    l.trim_end_matches(['\n', '\r'])
}

pub(super) fn line_ending(lines: &[&str]) -> &'static str {
    match lines.first() {
        Some(l) if l.ends_with("\r\n") => "\r\n",
        _ => "\n",
    }
}

fn dedent(l: &str, n: usize) -> &str {
    let cut = indent_of(l).min(n);
    &l[cut..]
}

fn value_of(lines: &[&str], indent: usize) -> Option<JsonValue> {
    let text: String = lines
        .iter()
        .map(|l| format!("{}\n", bare(dedent(l, indent))))
        .collect();
    let map: BTreeMap<String, JsonValue> = from_yaml(text.as_bytes()).ok()?;
    map.into_values().next()
}

pub(super) struct Nested<'a> {
    pub key: &'a str,
    pub known: &'a [&'a str],
    pub inner: &'a [Nested<'a>],
    pub items: bool,
}

fn comment_of<'l>(line: &'l str, key: &str) -> &'l str {
    let t = bare(line).trim_start_matches(' ');
    t.get(key.len() + 1..).map_or("", trailing_comment)
}

fn carry_comment(old: &str, new: &str, key: &str, nl: &str) -> String {
    let comment = comment_of(old, key);
    if comment.is_empty() || !comment_of(new, key).is_empty() {
        return new.to_string();
    }
    format!("{}{comment}{nl}", bare(new))
}

pub(super) fn merge_map(
    old: &[&str],
    new: &[&str],
    known: &[&str],
    nested: &[Nested],
    nl: &str,
) -> Option<Vec<String>> {
    let (indent, old_subs, tail) = parse_subs(old)?;
    let (from, new_subs, _) = parse_subs(new)?;
    let keep = |l: &str| format!("{}{nl}", bare(l));
    let fresh = |l: &str| format!("{}{}{nl}", " ".repeat(indent), bare(dedent(l, from)));
    let mut out = Vec::new();
    let mut used = vec![false; new_subs.len()];
    for o in &old_subs {
        let Some(k) = new_subs.iter().position(|n| n.key == o.key) else {
            if !known.contains(&o.key.as_str()) {
                out.extend(o.notes.iter().chain(&o.lines).map(|l| keep(l)));
            }
            continue;
        };
        used[k] = true;
        let n = &new_subs[k];
        out.extend(o.notes.iter().map(|l| keep(l)));
        let before = value_of(&o.lines, indent);
        if before.is_some() && before == value_of(&n.lines, from) {
            out.extend(o.lines.iter().map(|l| keep(l)));
        } else if let Some(inner) = nested.iter().find(|x| x.key == o.key).and_then(|x| {
            if x.items {
                merge_items(o, n, x.known, nl)
            } else {
                merge_nested(o, n, x.known, x.inner, nl)
            }
        }) {
            if head_only(o).is_some() {
                out.push(keep(o.lines[0]));
            } else {
                let comment = comment_of(o.lines[0], &o.key);
                out.push(format!("{}{}:{comment}{nl}", " ".repeat(indent), o.key));
            }
            out.extend(inner);
        } else if let ([was], [now]) = (&o.lines[..], &n.lines[..]) {
            out.push(carry_comment(was, &fresh(now), &o.key, nl));
        } else {
            out.extend(n.lines.iter().map(|l| fresh(l)));
        }
    }
    for (k, n) in new_subs.iter().enumerate() {
        if !used[k] {
            out.extend(n.notes.iter().chain(&n.lines).map(|l| fresh(l)));
        }
    }
    out.extend(tail.iter().map(|l| keep(l)));
    Some(out)
}

fn head_only(s: &Sub) -> Option<()> {
    let first = bare(s.lines[0]).trim_start();
    let rest = first.get(s.key.len() + 1..)?.trim();
    (rest.is_empty() || rest.starts_with('#')).then_some(())
}

fn merge_nested(
    old: &Sub,
    new: &Sub,
    known: &[&str],
    inner: &[Nested],
    nl: &str,
) -> Option<Vec<String>> {
    head_only(old)?;
    head_only(new)?;
    if old.lines.len() < 2 || new.lines.len() < 2 {
        return None;
    }
    merge_map(&old.lines[1..], &new.lines[1..], known, inner, nl)
}

struct Items<'a> {
    indent: usize,
    lead: Vec<&'a str>,
    items: Vec<Vec<&'a str>>,
}

fn items_of<'a>(lines: &[&'a str]) -> Option<Items<'a>> {
    let mut indent = None;
    let mut lead = Vec::new();
    let mut items: Vec<Vec<&str>> = Vec::new();
    for l in lines {
        if is_note(l) {
            match items.last_mut() {
                Some(item) => item.push(l),
                None => lead.push(*l),
            }
            continue;
        }
        let ind = indent_of(l);
        let t = bare(&l[ind..]);
        let dash = t.starts_with("- ") || t == "-";
        match indent {
            None if dash => {
                indent = Some(ind);
                items.push(vec![*l]);
            }
            Some(i) if dash && ind == i => items.push(vec![*l]),
            Some(i) if ind > i => items.last_mut()?.push(l),
            _ => return None,
        }
    }
    Some(Items {
        indent: indent?,
        lead,
        items,
    })
}

fn item_map(lines: &[&str], indent: usize) -> Option<serde_json::Map<String, JsonValue>> {
    let text = outdented(lines, indent);
    match from_yaml::<Vec<JsonValue>>(text.as_bytes())
        .ok()?
        .as_mut_slice()
    {
        [JsonValue::Object(map)] => Some(std::mem::take(map)),
        _ => None,
    }
}

fn name_of(map: &serde_json::Map<String, JsonValue>) -> Option<&str> {
    map.get("name").and_then(JsonValue::as_str)
}

fn flow_with_extras(
    line: &str,
    indent: usize,
    unknown: &[(&String, &JsonValue)],
    comment: &str,
    nl: &str,
) -> Option<Vec<String>> {
    let open = line
        .strip_prefix("- {")?
        .trim_end()
        .strip_suffix('}')?
        .trim_end();
    let mut body = open.to_string();
    for (k, v) in unknown {
        let text = serde_json::to_string(v).ok()?;
        if k.is_empty() || k.contains([':', ',', '{', '}', '[', ']', '#', '"', '\'']) {
            return None;
        }
        body.push_str(&format!(", {k}: {text}"));
    }
    Some(vec![format!(
        "{}- {{{body} }}{comment}{nl}",
        " ".repeat(indent)
    )])
}

fn match_old_maps(
    old: &[Option<serde_json::Map<String, JsonValue>>],
    now: &[Option<serde_json::Map<String, JsonValue>>],
) -> Vec<Option<usize>> {
    let mut used = vec![false; old.len()];
    let mut out = vec![None; now.len()];
    for (k, n) in now.iter().enumerate() {
        let Some(name) = n.as_ref().and_then(name_of) else {
            continue;
        };
        if let Some(j) = old
            .iter()
            .enumerate()
            .position(|(j, o)| !used[j] && o.as_ref().and_then(name_of) == Some(name))
        {
            used[j] = true;
            out[k] = Some(j);
        }
    }
    if old.len() == now.len() {
        for (k, slot) in out.iter_mut().enumerate() {
            if slot.is_none() && !used[k] {
                used[k] = true;
                *slot = Some(k);
            }
        }
    }
    out
}

fn merge_items(old: &Sub, new: &Sub, known: &[&str], nl: &str) -> Option<Vec<String>> {
    head_only(new)?;
    let now = items_of(new.lines.get(1..)?)?;
    let now_maps: Vec<_> = now
        .items
        .iter()
        .map(|it| item_map(it, now.indent))
        .collect();
    if head_only(old).is_some() {
        let was = items_of(old.lines.get(1..)?)?;
        let was_maps: Vec<_> = was
            .items
            .iter()
            .map(|it| item_map(it, was.indent))
            .collect();
        let matched = match_old_maps(&was_maps, &now_maps);
        let fresh = |l: &str| {
            format!(
                "{}{}{nl}",
                " ".repeat(was.indent),
                bare(dedent(l, now.indent))
            )
        };
        let mut out: Vec<String> = was
            .lead
            .iter()
            .map(|l| format!("{}{nl}", bare(l)))
            .collect();
        for (k, item) in now.items.iter().enumerate() {
            let merged = matched[k]
                .and_then(|j| merge_one(&was.items[j], was.indent, item, now.indent, known, nl));
            match merged {
                Some(lines) => out.extend(lines),
                None => out.extend(item.iter().map(|l| fresh(l))),
            }
        }
        return Some(out);
    }
    let old_indent = indent_of(old.lines[0]);
    let JsonValue::Array(arr) = value_of(&old.lines, old_indent)? else {
        return None;
    };
    let was_maps: Vec<_> = arr
        .into_iter()
        .map(|v| match v {
            JsonValue::Object(m) => Some(m),
            _ => None,
        })
        .collect();
    let matched = match_old_maps(&was_maps, &now_maps);
    let item_indent = old_indent + 2;
    let fresh = |l: &str| {
        format!(
            "{}{}{nl}",
            " ".repeat(item_indent),
            bare(dedent(l, now.indent))
        )
    };
    let mut out = Vec::new();
    for (k, item) in now.items.iter().enumerate() {
        let extras: Vec<(&String, &JsonValue)> = matched[k]
            .and_then(|j| was_maps[j].as_ref())
            .map(|m| {
                m.iter()
                    .filter(|(key, _)| !known.contains(&key.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        if !extras.is_empty()
            && let [one] = item.as_slice()
            && let Some(lines) =
                flow_with_extras(bare(&one[now.indent..]), item_indent, &extras, "", nl)
        {
            out.extend(lines);
            continue;
        }
        out.extend(item.iter().map(|l| fresh(l)));
    }
    Some(out)
}

fn merge_one(
    old: &[&str],
    oi: usize,
    new: &[&str],
    ni: usize,
    known: &[&str],
    nl: &str,
) -> Option<Vec<String>> {
    let was = item_map(old, oi)?;
    let now = item_map(new, ni)?;
    let unknown: Vec<(&String, &JsonValue)> = was
        .iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .collect();
    let mut plain = was.clone();
    plain.retain(|k, _| known.contains(&k.as_str()));
    if plain == now {
        return Some(old.iter().map(|l| format!("{}{nl}", bare(l))).collect());
    }
    let first = bare(old[0]);
    let flow_old = old.len() == 1 && first[oi..].starts_with("- {");
    let new_line = match new {
        [one] => Some(bare(&one[ni..])),
        _ => None,
    };
    if let (true, Some(line)) = (flow_old, new_line) {
        let comment = trailing_comment(&first[oi + 2..]);
        return flow_with_extras(line, oi, &unknown, comment, nl);
    }
    if flow_old {
        return None;
    }
    merge_item(old, oi, &to_yaml(&JsonValue::Object(now)), known, nl)
}

pub(super) struct Spans {
    pub head: Option<usize>,
    pub indent: usize,
    pub items: Vec<(usize, usize)>,
}

pub(super) fn seq_spans(lines: &[&str], key: &str) -> Option<Spans> {
    let head = match top_level_line(lines, key) {
        None => {
            return Some(Spans {
                head: None,
                indent: 2,
                items: Vec::new(),
            });
        }
        Some(Err(())) => return None,
        Some(Ok(i)) => i,
    };
    let rest = &bare(lines[head])[key.len() + 1..];
    let value = rest[..rest.len() - trailing_comment(rest).len()].trim();
    if value == "[]" {
        return Some(Spans {
            head: Some(head),
            indent: 2,
            items: Vec::new(),
        });
    }
    if !value.is_empty() {
        return None;
    }
    let mut indent = None;
    let mut items: Vec<(usize, usize)> = Vec::new();
    for (j, l) in lines.iter().enumerate().skip(head + 1) {
        if is_note(l) {
            continue;
        }
        let ind = indent_of(l);
        let t = bare(&l[ind..]);
        let dash = t.starts_with("- ") || t == "-";
        if ind == 0 && !dash {
            break;
        }
        match indent {
            None if dash => {
                indent = Some(ind);
                items.push((j, j + 1));
            }
            Some(i) if dash && ind == i => items.push((j, j + 1)),
            Some(i) if ind > i => items.last_mut()?.1 = j + 1,
            _ => return None,
        }
    }
    Some(Spans {
        head: Some(head),
        indent: indent.unwrap_or(2),
        items,
    })
}

pub(super) fn indented(text: &str, indent: usize, nl: &str) -> Vec<String> {
    text.split_inclusive('\n')
        .map(|l| format!("{}{}{nl}", " ".repeat(indent), bare(l)))
        .collect()
}

pub(super) fn outdented(lines: &[&str], indent: usize) -> String {
    lines
        .iter()
        .map(|l| format!("{}\n", bare(dedent(l, indent))))
        .collect()
}

pub(super) fn merge_item(
    old: &[&str],
    indent: usize,
    new_map: &str,
    known: &[&str],
    nl: &str,
) -> Option<Vec<String>> {
    let first = *old.first()?;
    let dash_alone = bare(&first[indent..]) == "-";
    let mut as_map: Vec<String> = Vec::new();
    if !dash_alone {
        let mut head = first.to_string();
        head.replace_range(indent..indent + 2, "  ");
        as_map.push(head);
    }
    as_map.extend(old[1..].iter().map(|l| l.to_string()));
    let as_map: Vec<&str> = as_map.iter().map(String::as_str).collect();
    let new: Vec<&str> = new_map.split_inclusive('\n').collect();
    let mut merged = merge_map(&as_map, &new, known, &[], nl)?;
    if dash_alone {
        merged.insert(0, format!("{}{nl}", bare(first)));
        return Some(merged);
    }
    let lead = " ".repeat(indent + 2);
    let top = merged.first_mut()?;
    let body = top.strip_prefix(&lead)?;
    if body.starts_with([' ', '#', '\r', '\n']) {
        return None;
    }
    *top = format!("{}- {body}", " ".repeat(indent));
    Some(merged)
}
