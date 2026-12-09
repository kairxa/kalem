use serde_json::{Map, Value as JsonValue};

use crate::core::model::{ComicFormat, PageSide, StoryboardDefaults};
use crate::core::project::format::{
    self, ProjectFile, entry_end, top_level_line, trailing_comment,
};
use crate::core::{Error, Result, log};

pub const STORYBOARD_KEY: &str = "storyboard";

pub fn default_first_page_side(format: ComicFormat) -> PageSide {
    match format {
        ComicFormat::Manga => PageSide::Left,
        ComicFormat::Comic | ComicFormat::Webtoon => PageSide::Right,
    }
}

pub fn read(file: &ProjectFile) -> Option<StoryboardDefaults> {
    let raw = file.extra.get(STORYBOARD_KEY)?;
    if raw.is_null() {
        return None;
    }
    let Some(map) = raw.as_object() else {
        log("kalem.yaml: `storyboard:` is not a mapping, ignored");
        return None;
    };
    let format = map
        .get("format")
        .and_then(|v| v.as_str())
        .and_then(parse_format)
        .unwrap_or(ComicFormat::Manga);
    let first_page_side = map
        .get("first_page_side")
        .and_then(|v| v.as_str())
        .and_then(parse_side)
        .unwrap_or_else(|| default_first_page_side(format));
    let page_target = map
        .get("page_target")
        .and_then(|v| v.as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| (1..=500).contains(&n))
        .unwrap_or(16);
    Some(StoryboardDefaults {
        format,
        first_page_side,
        page_target,
    })
}

pub fn validate(defaults: &StoryboardDefaults) -> Result<StoryboardDefaults> {
    if !(1..=500).contains(&defaults.page_target) {
        return Err(Error::Invalid(
            "storyboard page_target must be between 1 and 500".into(),
        ));
    }
    Ok(defaults.clone())
}

pub fn parse_format(s: &str) -> Option<ComicFormat> {
    match s.trim() {
        "manga" => Some(ComicFormat::Manga),
        "comic" => Some(ComicFormat::Comic),
        "webtoon" => Some(ComicFormat::Webtoon),
        _ => None,
    }
}

pub fn format_name(f: ComicFormat) -> &'static str {
    match f {
        ComicFormat::Manga => "manga",
        ComicFormat::Comic => "comic",
        ComicFormat::Webtoon => "webtoon",
    }
}

pub fn parse_side(s: &str) -> Option<PageSide> {
    match s.trim() {
        "left" => Some(PageSide::Left),
        "right" => Some(PageSide::Right),
        _ => None,
    }
}

pub fn side_name(s: PageSide) -> &'static str {
    match s {
        PageSide::Left => "left",
        PageSide::Right => "right",
    }
}

pub fn edit(raw: &[u8], want: &StoryboardDefaults) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(raw).ok()?;
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_string).collect();
    let block_lines = vec![
        format!("{STORYBOARD_KEY}:{nl}"),
        format!("  format: {}{nl}", format_name(want.format)),
        format!("  first_page_side: {}{nl}", side_name(want.first_page_side)),
        format!("  page_target: {}{nl}", want.page_target),
    ];
    match top_level_line(&lines, STORYBOARD_KEY) {
        Some(Err(())) => return None,
        None => {
            if let Some(last) = lines.last_mut()
                && !last.ends_with('\n')
            {
                last.push_str(nl);
            }
            lines.extend(block_lines);
        }
        Some(Ok(i)) => {
            let head = lines[i].trim_end_matches(['\n', '\r']);
            let rest = &head[format!("{STORYBOARD_KEY}:").len()..];
            let comment = trailing_comment(rest);
            let value = &rest[..rest.len() - comment.len()];
            if !value.trim().is_empty() {
                return None;
            }
            let end = entry_end(&lines, i);
            let mut replacement = vec![format!("{STORYBOARD_KEY}:{comment}{nl}")];
            replacement.extend(block_lines.into_iter().skip(1));
            lines.splice(i..end, replacement);
        }
    }
    Some(lines.concat().into_bytes())
}

pub fn reserialise(file: &ProjectFile, want: &StoryboardDefaults) -> Vec<u8> {
    let mut file = file.clone();
    let mut block = file
        .extra
        .get(STORYBOARD_KEY)
        .and_then(JsonValue::as_object)
        .cloned()
        .unwrap_or_default();
    block.insert("format".into(), format_name(want.format).into());
    block.insert(
        "first_page_side".into(),
        side_name(want.first_page_side).into(),
    );
    block.insert("page_target".into(), want.page_target.into());
    file.extra
        .insert(STORYBOARD_KEY.into(), JsonValue::Object(block));
    format::to_yaml(&file).into_bytes()
}

pub fn to_json_value(defaults: &StoryboardDefaults) -> JsonValue {
    let mut block = Map::new();
    block.insert("format".into(), format_name(defaults.format).into());
    block.insert(
        "first_page_side".into(),
        side_name(defaults.first_page_side).into(),
    );
    block.insert("page_target".into(), defaults.page_target.into());
    JsonValue::Object(block)
}
