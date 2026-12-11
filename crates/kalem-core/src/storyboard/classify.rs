use super::ast::{BlockKind, RoughRef, RoughSide, ScriptLine, ScriptLineKind, SpreadMeta};
use super::mask::Line;

const RESERVED_NON_SPEAKERS: &[&str] = &[
    "NOTE",
    "TODO",
    "FIXME",
    "BG",
    "BGM",
    "CUT",
    "FX",
    "TITLE",
    "END",
    "SCENE",
    "PANEL",
    "PAGE",
    "SPREAD",
    "CLOSE-UP",
    "CLOSEUP",
    "EXT",
    "INT",
    "POV",
    "ANGLE",
    "SHOT",
    "INSERT",
    "ESTABLISHING",
    "WIDE",
    "MEDIUM",
    "PAN",
    "ZOOM",
    "TRACKING",
    "MONTAGE",
    "FLASHBACK",
    "TRANSITION",
    "CATATAN",
    "LATAR",
    "ADEGAN",
    "HALAMAN",
    "背景",
    "場所",
    "時間",
    "場面",
    "シーン",
    "効果音",
    "モノローグ",
    "ナレーション",
    "回想",
    "注",
    "備考",
    "ト書き",
];

pub(super) fn trim_ascii_ws(s: &str) -> &str {
    s.trim_matches([' ', '\t'])
}

fn strip_trailing_atx(s: &str) -> &str {
    let trimmed = s.trim_end_matches([' ', '\t']);
    let without_hashes = trimmed.trim_end_matches('#');
    if without_hashes.len() == trimmed.len() {
        return trimmed;
    }
    if without_hashes.is_empty() {
        return "";
    }
    if without_hashes.ends_with([' ', '\t']) {
        without_hashes.trim_end_matches([' ', '\t'])
    } else {
        trimmed
    }
}

pub(super) fn parse_block_header(line: &str) -> Option<(BlockKind, Option<String>)> {
    let lead = line.bytes().take_while(|&b| b == b' ').count();
    if lead > 3 {
        return None;
    }
    let rest = line[lead..].strip_prefix("##")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = strip_trailing_atx(trim_ascii_ws(rest));
    let (kind, tail) = if let Some(t) = rest.strip_prefix("Page") {
        (BlockKind::Page, t)
    } else if let Some(t) = rest.strip_prefix("Spread") {
        (BlockKind::Spread, t)
    } else {
        let t = rest.strip_prefix("Blank")?;
        (BlockKind::Blank, t)
    };
    if tail.is_empty() {
        return Some((kind, None));
    }
    let label = parse_header_label(tail)?;
    Some((kind, label))
}

fn parse_header_label(tail: &str) -> Option<Option<String>> {
    if let Some(after_dash) = tail
        .strip_prefix(' ')
        .or_else(|| tail.strip_prefix('\t'))
        .and_then(|s| s.trim_start_matches([' ', '\t']).strip_prefix('-'))
        .and_then(|s| s.strip_prefix(' ').or_else(|| s.strip_prefix('\t')))
    {
        let cleaned = trim_ascii_ws(after_dash);
        return Some((!cleaned.is_empty()).then(|| cleaned.to_string()));
    }
    let trimmed = tail.trim_start_matches([' ', '\t']);
    let after_sep = trimmed
        .strip_prefix('—')
        .or_else(|| trimmed.strip_prefix("--"))
        .or_else(|| trimmed.strip_prefix(':'))?;
    let cleaned = trim_ascii_ws(after_sep);
    Some((!cleaned.is_empty()).then(|| cleaned.to_string()))
}

pub(super) fn parse_panel_header(line: &str) -> Option<Option<String>> {
    let lead = line.bytes().take_while(|&b| b == b' ').count();
    if lead > 3 {
        return None;
    }
    let rest = line[lead..].strip_prefix("###")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = strip_trailing_atx(trim_ascii_ws(rest));
    let tail = rest.strip_prefix("Panel")?;
    if tail.is_empty() {
        return Some(None);
    }
    let first = tail.chars().next()?;
    if !matches!(first, ' ' | '\t' | '—' | ':') && !tail.starts_with("--") {
        return None;
    }
    let label = trim_ascii_ws(tail);
    Some((!label.is_empty()).then(|| label.to_string()))
}

pub(super) fn parse_spread_meta_line(line: &str) -> Option<SpreadMeta> {
    let t = trim_ascii_ws(line);
    let inner = t.strip_prefix("<!--")?.strip_suffix("-->")?;
    let rest = trim_ascii_ws(inner).strip_prefix("spread-meta:")?;
    let val: serde_json::Value = serde_json::from_str(trim_ascii_ws(rest)).ok()?;
    let obj = val.as_object()?;
    let lead_label = obj
        .get("lead_label")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let trail_label = obj
        .get("trail_label")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let rough_side = obj
        .get("rough_side")
        .and_then(|v| v.as_str())
        .and_then(|s| match s {
            "leading" => Some(RoughSide::Leading),
            "trailing" => Some(RoughSide::Trailing),
            _ => None,
        });
    Some(SpreadMeta {
        lead_label,
        trail_label,
        rough_side,
    })
}

pub(super) fn parse_standalone_image(line: &str, from: usize, to: usize) -> Option<RoughRef> {
    let t = trim_ascii_ws(line);
    let rest = t.strip_prefix("![")?;
    let mut depth = 0usize;
    let mut alt_end = None;
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if i + 1 < bytes.len() => i += 2,
            b'[' => {
                depth += 1;
                i += 1;
            }
            b']' if depth == 0 => {
                alt_end = Some(i);
                break;
            }
            b']' => {
                depth -= 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    let alt_end = alt_end?;
    let alt = &rest[..alt_end];
    let inner = rest[alt_end + 1..].strip_prefix('(')?.strip_suffix(')')?;
    let trimmed = trim_ascii_ws(inner);
    if trimmed.is_empty() {
        return None;
    }
    let path = parse_image_dest(trimmed)?;
    Some(RoughRef {
        alt: alt.to_string(),
        path,
        from,
        to,
    })
}

fn parse_image_dest(trimmed: &str) -> Option<String> {
    if let Some(angled) = trimmed.strip_prefix('<') {
        let close = angled.find('>')?;
        let after_angle = trim_ascii_ws(&angled[close + 1..]);
        if !after_angle.is_empty()
            && !(after_angle.starts_with('"') && after_angle.ends_with('"'))
            && !(after_angle.starts_with('\'') && after_angle.ends_with('\''))
        {
            return None;
        }
        return (!angled[..close].is_empty()).then(|| angled[..close].to_string());
    }
    let mut end = trimmed.len();
    for (idx, ch) in trimmed.char_indices() {
        if ch == ' ' || ch == '\t' {
            let tail = trim_ascii_ws(&trimmed[idx..]);
            if (tail.starts_with('"') && tail.ends_with('"') && tail.len() >= 2)
                || (tail.starts_with('\'') && tail.ends_with('\'') && tail.len() >= 2)
            {
                end = idx;
                break;
            }
            return None;
        }
    }
    (!trimmed[..end].is_empty()).then(|| trimmed[..end].to_string())
}

pub(super) fn is_continuation_indent(line: &str) -> bool {
    let spaces = line.bytes().take_while(|&b| b == b' ').count();
    if !(2..=3).contains(&spaces) {
        return false;
    }
    let rest = &line[spaces..];
    !rest.is_empty() && !rest.starts_with([' ', '\t'])
}

pub(super) fn ends_with_hard_break(line: &str) -> bool {
    let t = line.trim_end_matches([' ', '\t']);
    let slashes = t.bytes().rev().take_while(|&b| b == b'\\').count();
    slashes % 2 == 1
}

fn extract_leading_cues(line: &str) -> (Vec<String>, &str) {
    let mut cues = Vec::new();
    let mut rest = trim_ascii_ws(line);
    while let Some(after_open) = rest.strip_prefix('[') {
        let Some(close) = after_open.find(']') else {
            break;
        };
        let token = &after_open[..close];
        if !(1..=24).contains(&token.len())
            || !token
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        {
            break;
        }
        let after_close = &after_open[close + 1..];
        if !after_close.is_empty() && !after_close.starts_with([' ', '\t']) {
            break;
        }
        cues.push(token.to_string());
        rest = after_close.trim_start_matches([' ', '\t']);
    }
    (cues, rest)
}

fn is_bare_time_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i > 0
        && i < bytes.len()
        && bytes[i] == b':'
        && bytes[i + 1..].first().is_some_and(u8::is_ascii_digit)
}

fn find_unescaped_delimiter(line: &str) -> Option<(usize, &'static str)> {
    let mut chars = line.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '\\' {
            chars.next();
            continue;
        }
        if ch == ':' {
            if line[idx..].starts_with("://") {
                return None;
            }
            return Some((idx, ":"));
        }
        if ch == '：' {
            return Some((idx, "："));
        }
    }
    None
}

fn is_reserved_non_speaker(speaker: &str) -> bool {
    if RESERVED_NON_SPEAKERS.contains(&speaker) {
        return true;
    }
    if speaker.is_ascii() {
        let upper = speaker.to_ascii_uppercase();
        if RESERVED_NON_SPEAKERS.contains(&upper.as_str()) {
            return true;
        }
        if upper.starts_with("INT.") || upper.starts_with("EXT.") {
            return true;
        }
        if let Some((head, tail)) = upper.split_once([' ', '\t']) {
            let tail = tail.trim_matches([' ', '\t']);
            if matches!(head, "PANEL" | "PAGE" | "SPREAD" | "SCENE")
                && !tail.is_empty()
                && tail.bytes().all(|b| b.is_ascii_digit())
            {
                return true;
            }
        }
    }
    false
}

fn is_valid_speaker(speaker: &str, codex_names: &[String]) -> bool {
    let count = speaker.chars().count();
    if count == 0 || count > 48 || is_reserved_non_speaker(speaker) {
        return false;
    }
    let has_upper = speaker.chars().any(char::is_uppercase);
    let has_lower = speaker.chars().any(char::is_lowercase);
    if has_upper && !has_lower {
        return true;
    }
    let has_alpha = speaker.chars().any(char::is_alphabetic);
    if has_alpha
        && !has_upper
        && !has_lower
        && count <= 8
        && !speaker
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '、' | '。' | '「' | '」' | '（' | '）'))
    {
        return true;
    }
    codex_names.iter().any(|name| {
        let t = name.trim();
        !t.is_empty() && (t == speaker || t.eq_ignore_ascii_case(speaker))
    })
}

fn parse_speaker_and_modifier(prefix: &str) -> Option<(String, Option<String>)> {
    let p = trim_ascii_ws(prefix);
    if p.is_empty() {
        return None;
    }
    if let Some(without_close) = p.strip_suffix(')')
        && let Some(open_idx) = without_close.rfind('(')
    {
        let modifier = trim_ascii_ws(&without_close[open_idx + 1..]);
        let speaker = trim_ascii_ws(&without_close[..open_idx]);
        let mod_len = modifier.chars().count();
        if !speaker.is_empty() && (1..=32).contains(&mod_len) && !modifier.contains('(') {
            return Some((speaker.to_string(), Some(modifier.to_string())));
        }
    }
    Some((p.to_string(), None))
}

pub(super) fn classify_script_line(line: &Line<'_>, codex_names: &[String]) -> ScriptLine {
    let trimmed = trim_ascii_ws(line.text);
    if trimmed.is_empty() {
        return ScriptLine {
            kind: ScriptLineKind::Blank,
            raw: line.text.to_string(),
            eol: line.eol.to_string(),
            from: line.from,
            to: line.to,
            cues: Vec::new(),
            speaker: None,
            modifier: None,
            delimiter: None,
            text: String::new(),
            continuation_raws: Vec::new(),
        };
    }

    let (cues, rest) = extract_leading_cues(trimmed);
    let target = if cues.is_empty() { trimmed } else { rest };
    let blocked_prefix = target.is_empty()
        || target.starts_with(['#', '>', '`', '!'])
        || target.starts_with("- ")
        || target.starts_with("* ")
        || target.starts_with("[^")
        || is_bare_time_prefix(target);

    if !blocked_prefix && let Some((delim_idx, delim)) = find_unescaped_delimiter(target) {
        let prefix = trim_ascii_ws(&target[..delim_idx]);
        let after = target[delim_idx + delim.len()..].trim_start_matches([' ', '\t']);
        if !prefix.is_empty() && !after.is_empty() {
            if prefix.eq_ignore_ascii_case("SFX") {
                return ScriptLine {
                    kind: ScriptLineKind::Sfx,
                    raw: line.text.to_string(),
                    eol: line.eol.to_string(),
                    from: line.from,
                    to: line.to,
                    cues,
                    speaker: None,
                    modifier: None,
                    delimiter: Some(delim.to_string()),
                    text: after.to_string(),
                    continuation_raws: Vec::new(),
                };
            }
            if prefix.eq_ignore_ascii_case("CAPTION") || prefix.eq_ignore_ascii_case("NARRATION") {
                return ScriptLine {
                    kind: ScriptLineKind::Caption,
                    raw: line.text.to_string(),
                    eol: line.eol.to_string(),
                    from: line.from,
                    to: line.to,
                    cues,
                    speaker: None,
                    modifier: None,
                    delimiter: Some(delim.to_string()),
                    text: after.to_string(),
                    continuation_raws: Vec::new(),
                };
            }
            if let Some((speaker, modifier)) = parse_speaker_and_modifier(prefix)
                && is_valid_speaker(&speaker, codex_names)
            {
                return ScriptLine {
                    kind: ScriptLineKind::Dialogue,
                    raw: line.text.to_string(),
                    eol: line.eol.to_string(),
                    from: line.from,
                    to: line.to,
                    cues,
                    speaker: Some(speaker),
                    modifier,
                    delimiter: Some(delim.to_string()),
                    text: after.to_string(),
                    continuation_raws: Vec::new(),
                };
            }
        }
    }

    ScriptLine {
        kind: ScriptLineKind::Beat,
        raw: line.text.to_string(),
        eol: line.eol.to_string(),
        from: line.from,
        to: line.to,
        cues,
        speaker: None,
        modifier: None,
        delimiter: None,
        text: rest.to_string(),
        continuation_raws: Vec::new(),
    }
}
