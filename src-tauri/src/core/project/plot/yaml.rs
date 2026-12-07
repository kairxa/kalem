use serde::{Serialize, Serializer};
use serde_json::{Map, Value as JsonValue};

use super::super::format::{
    Flow, entry_end, space_braces, to_yaml, top_level_line, trailing_comment,
};
use super::{
    BEAT_KEYS, COLUMN_KEYS, CUSTOM, KNOWN_PLOT_KEYS, beat_value, column_value, read_beat,
    read_columns, text,
};
use crate::core::model::PlotConfig;

struct Ordered<'a>(Vec<(&'a String, &'a JsonValue)>);

impl Serialize for Ordered<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.collect_map(self.0.iter().map(|(k, v)| (*k, Value(v))))
    }
}

struct Value<'a>(&'a JsonValue);

impl Serialize for Value<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        match self.0 {
            JsonValue::String(t) if t.contains('\'') => {
                serde_saphyr::DoubleQuoted(t.as_str()).serialize(s)
            }
            v => Flow(v).serialize(s),
        }
    }
}

pub(super) fn entry_line(value: &JsonValue, first: &[&str]) -> String {
    let Some(o) = value.as_object() else {
        return to_yaml(value).trim_end().to_string();
    };
    let head = first.iter().filter_map(|k| o.get_key_value(*k));
    let rest = o.iter().filter(|(k, _)| !first.contains(&k.as_str()));
    let yaml = to_yaml(&serde_saphyr::FlowMap(Ordered(head.chain(rest).collect())));
    space_braces(yaml.trim_end())
}

pub(in crate::core::project) fn rewrite_entry(
    raw: &[u8],
    key: &str,
    after: &[&str],
    build: impl FnOnce(&[&str], &str, &str) -> Option<Vec<String>>,
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(raw).ok()?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let nl = lines
        .first()
        .filter(|l| l.ends_with("\r\n"))
        .map_or("\n", |_| "\r\n");
    let at = |k: &str| top_level_line(&lines, k);
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    match at(key) {
        Some(Err(())) => return None,
        Some(Ok(i)) => {
            let end = entry_end(&lines, i);
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let comment = trailing_comment(&head[key.len() + 1..]);
            let new = build(&lines[i + 1..end], comment, nl).unwrap_or_default();
            out.splice(i..end, new);
        }
        None => {
            let Some(new) = build(&[], "", nl) else {
                return Some(raw.to_vec());
            };
            let i = after
                .iter()
                .find_map(|k| at(k).and_then(|r| r.ok()))
                .map_or(lines.len(), |i| entry_end(&lines, i));
            if i > 0 && !out[i - 1].ends_with('\n') {
                out[i - 1].push_str(nl);
            }
            out.splice(i..i, new);
        }
    }
    Some(out.concat().into_bytes())
}

pub(in crate::core::project) fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

pub(in crate::core::project) fn is_note(line: &str) -> bool {
    let t = line.trim_start();
    t.is_empty() || t.starts_with('#')
}

pub(super) struct Seq<'a> {
    pub(super) indent: usize,
    pub(super) items: Vec<Vec<&'a str>>,
    pub(super) notes: Vec<(Option<usize>, &'a str)>,
}

pub(super) fn parse_seq<'a>(lines: &[&'a str]) -> Option<Seq<'a>> {
    let first = lines.iter().find(|l| !is_note(l))?;
    let indent = indent_of(first);
    let is_dash = |l: &str| {
        indent_of(l) == indent && {
            let t = l.trim_start_matches(' ');
            t.starts_with("- ") || t.trim_end() == "-"
        }
    };
    let mut seq = Seq {
        indent,
        items: Vec::new(),
        notes: Vec::new(),
    };
    let mut pending = Vec::new();
    for l in lines {
        if is_note(l) {
            pending.push(*l);
        } else if is_dash(l) {
            let k = seq.items.len();
            seq.notes.extend(pending.drain(..).map(|n| (Some(k), n)));
            seq.items.push(vec![*l]);
        } else if indent_of(l) > indent && !seq.items.is_empty() {
            seq.items.last_mut()?.push(*l);
        } else {
            return None;
        }
    }
    seq.notes.extend(pending.into_iter().map(|n| (None, n)));
    Some(seq)
}

pub(super) struct Wanted {
    pub(super) key: String,
    pub(super) keep: Option<usize>,
    pub(super) line: String,
}

pub(super) fn merge_list(
    old: Option<&Seq>,
    old_keys: &[Option<String>],
    wanted: &[Wanted],
    indent: usize,
    nl: &str,
) -> Vec<String> {
    let line = |l: &str| format!("{}{nl}", l.trim_end_matches(['\n', '\r']));
    let old = old.filter(|s| s.items.len() == old_keys.len());
    let mut notes: Vec<(Option<usize>, &str)> = old.map(|s| s.notes.clone()).unwrap_or_default();
    let mut out = Vec::new();
    for w in wanted {
        let from = old_keys
            .iter()
            .position(|k| k.as_deref() == Some(w.key.as_str()));
        notes.retain(|(anchor, n)| {
            let here = from.is_some() && *anchor == from;
            if here {
                out.push(line(n));
            }
            !here
        });
        match (old, w.keep) {
            (Some(s), Some(k)) => out.extend(s.items[k].iter().map(|l| line(l))),
            _ => {
                let note = old.zip(from).map_or("", |(s, k)| {
                    trailing_comment(s.items[k][0].trim_end_matches(['\n', '\r']))
                });
                out.push(format!("{}- {}{note}{nl}", " ".repeat(indent), w.line));
            }
        }
    }
    out.extend(notes.into_iter().map(|(_, n)| line(n)));
    out
}

pub(in crate::core::project) struct Sub<'a> {
    pub(in crate::core::project) key: String,
    pub(in crate::core::project) notes: Vec<&'a str>,
    pub(in crate::core::project) lines: Vec<&'a str>,
}

pub(in crate::core::project) fn parse_subs<'a>(
    block: &[&'a str],
) -> Option<(usize, Vec<Sub<'a>>, Vec<&'a str>)> {
    let Some(first) = block.iter().find(|l| !is_note(l)) else {
        return Some((2, Vec::new(), block.to_vec()));
    };
    let indent = indent_of(first);
    let mut subs: Vec<Sub> = Vec::new();
    let mut pending = Vec::new();
    for l in block {
        if is_note(l) {
            let deeper = indent_of(l) > indent && !l.trim().is_empty();
            match subs.last_mut() {
                Some(s) if deeper && pending.is_empty() => s.lines.push(l),
                _ => pending.push(*l),
            }
        } else if indent_of(l) == indent {
            let t = l.trim_start_matches(' ');
            let key = t.split(':').next()?.trim().to_string();
            if key.is_empty() || key.starts_with(['-', '{', '[']) {
                return None;
            }
            subs.push(Sub {
                key,
                notes: std::mem::take(&mut pending),
                lines: vec![*l],
            });
        } else if indent_of(l) > indent {
            let s = subs.last_mut()?;
            s.lines.append(&mut pending);
            s.lines.push(l);
        } else {
            return None;
        }
    }
    Some((indent, subs, pending))
}

pub(super) fn plot_lines(
    old: &Map<String, JsonValue>,
    new: &PlotConfig,
    keep_beats: bool,
    unknown: &[(String, JsonValue)],
    block: &[&str],
    comment: &str,
    nl: &str,
) -> Option<Vec<String>> {
    if new.structure.is_none() && new.columns.is_empty() && unknown.is_empty() && !keep_beats {
        return None;
    }
    let line = |l: &str| format!("{}{nl}", l.trim_end_matches(['\n', '\r']));
    let (indent, subs, tail) = parse_subs(block).unwrap_or((2, Vec::new(), Vec::new()));
    let pad = " ".repeat(indent);
    let sub = |k: &str| subs.iter().find(|s| s.key == k);
    let mut out = vec![format!("plot:{comment}{nl}")];
    let notes = |out: &mut Vec<String>, s: Option<&Sub>| {
        out.extend(s.into_iter().flat_map(|s| &s.notes).map(|n| line(n)));
    };
    if let Some(s) = &new.structure {
        let old_sub = sub("structure");
        notes(&mut out, old_sub);
        let same = text(old.get("structure")).as_deref() == Some(s.template.as_str());
        match old_sub {
            Some(o) if same && o.lines.len() == 1 => out.push(line(o.lines[0])),
            _ => out.push(line(&format!(
                "{pad}structure: {}",
                to_yaml(&s.template).trim_end()
            ))),
        }
        if s.template == CUSTOM {
            let old_list = old.get("beats").and_then(JsonValue::as_array);
            let keys: Vec<Option<String>> = old_list
                .into_iter()
                .flatten()
                .map(|v| v.as_object().and_then(|o| text(o.get("id"))))
                .collect();
            let wanted = s
                .beats
                .iter()
                .map(|b| {
                    let at = keys.iter().position(|k| k.as_deref() == Some(&b.id));
                    let prev = at.and_then(|i| old_list.map(|l| &l[i]));
                    let same = prev.and_then(read_beat).as_ref() == Some(b);
                    Wanted {
                        key: b.id.clone(),
                        keep: if same { at } else { None },
                        line: entry_line(&beat_value(b, prev), BEAT_KEYS),
                    }
                })
                .collect::<Vec<_>>();
            out.extend(list_sub("beats", sub("beats"), &keys, &wanted, indent, nl));
        }
    }
    if keep_beats {
        match (sub("beats"), old.get("beats")) {
            (Some(s), _) => {
                notes(&mut out, Some(s));
                out.extend(s.lines.iter().map(|l| line(l)));
            }
            (None, Some(JsonValue::Array(list))) => {
                let wanted: Vec<Wanted> = list
                    .iter()
                    .map(|v| Wanted {
                        key: String::new(),
                        keep: None,
                        line: entry_line(v, BEAT_KEYS),
                    })
                    .collect();
                out.extend(list_sub("beats", None, &[], &wanted, indent, nl));
            }
            (None, Some(v)) => out.push(line(&format!(
                "{pad}beats: {}",
                space_braces(to_yaml(&Flow(v)).trim_end())
            ))),
            (None, None) => {}
        }
    }
    if !new.columns.is_empty() {
        let old_list = old.get("columns").and_then(JsonValue::as_array);
        let keys: Vec<Option<String>> = old_list
            .into_iter()
            .flatten()
            .map(|v| v.as_object().and_then(|o| text(o.get("id"))))
            .collect();
        let wanted = new
            .columns
            .iter()
            .map(|c| {
                let at = keys.iter().position(|k| k.as_deref() == Some(&c.id));
                let prev = at.and_then(|i| old_list.map(|l| &l[i]));
                let was = prev.and_then(|v| {
                    let mut m = Map::new();
                    m.insert("columns".into(), JsonValue::Array(vec![v.clone()]));
                    read_columns(&m).pop()
                });
                let same = was.as_ref() == Some(c);
                Wanted {
                    key: c.id.clone(),
                    keep: if same { at } else { None },
                    line: entry_line(&column_value(c, prev), COLUMN_KEYS),
                }
            })
            .collect::<Vec<_>>();
        out.extend(list_sub(
            "columns",
            sub("columns"),
            &keys,
            &wanted,
            indent,
            nl,
        ));
    }
    for s in subs
        .iter()
        .filter(|s| !KNOWN_PLOT_KEYS.contains(&s.key.as_str()))
    {
        notes(&mut out, Some(s));
        out.extend(s.lines.iter().map(|l| line(l)));
    }
    for (k, v) in unknown.iter().filter(|(k, _)| sub(k).is_none()) {
        out.push(line(&format!(
            "{pad}{}: {}",
            to_yaml(k).trim_end(),
            space_braces(to_yaml(&Flow(v)).trim_end())
        )));
    }
    for s in &subs {
        let gone = match s.key.as_str() {
            "structure" => new.structure.is_none(),
            "beats" => false,
            "columns" => new.columns.is_empty(),
            _ => false,
        };
        if gone {
            out.extend(s.notes.iter().map(|n| line(n)));
        }
    }
    out.extend(tail.iter().map(|n| line(n)));
    Some(out)
}

fn list_sub(
    key: &str,
    old: Option<&Sub>,
    old_keys: &[Option<String>],
    wanted: &[Wanted],
    indent: usize,
    nl: &str,
) -> Vec<String> {
    let line = |l: &str| format!("{}{nl}", l.trim_end_matches(['\n', '\r']));
    let mut out: Vec<String> = old
        .into_iter()
        .flat_map(|s| &s.notes)
        .map(|n| line(n))
        .collect();
    let comment = old
        .map(|s| {
            let head = s.lines[0].trim_end_matches(['\n', '\r']);
            trailing_comment(&head[indent + key.len() + 1..]).to_string()
        })
        .unwrap_or_default();
    out.push(format!("{}{key}:{comment}{nl}", " ".repeat(indent)));
    let seq = old.and_then(|s| parse_seq(&s.lines[1..]));
    let item_indent = seq.as_ref().map_or(indent + 2, |s| s.indent);
    out.extend(merge_list(seq.as_ref(), old_keys, wanted, item_indent, nl));
    out
}
