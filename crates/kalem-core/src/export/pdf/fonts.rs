use std::collections::BTreeSet;

use serde_json::Value as JsonValue;
use typst_kit::fonts::FontStore;

use super::DEFAULT_FONT;

const CJK_FALLBACK_JP: [&str; 15] = [
    "Noto Serif CJK JP",
    "Noto Sans CJK JP",
    "Hiragino Mincho ProN",
    "Hiragino Sans",
    "Yu Mincho",
    "Yu Gothic",
    "IPAexMincho",
    "Meiryo",
    "MS Mincho",
    "Noto Serif CJK SC",
    "Noto Sans CJK SC",
    "PingFang SC",
    "SimSun",
    "Noto Serif CJK KR",
    "Malgun Gothic",
];

const CJK_FALLBACK_SC: [&str; 15] = [
    "Noto Serif CJK SC",
    "Noto Sans CJK SC",
    "PingFang SC",
    "SimSun",
    "Noto Serif CJK JP",
    "Noto Sans CJK JP",
    "Hiragino Mincho ProN",
    "Hiragino Sans",
    "Yu Mincho",
    "Yu Gothic",
    "IPAexMincho",
    "Meiryo",
    "MS Mincho",
    "Noto Serif CJK KR",
    "Malgun Gothic",
];

const CJK_FALLBACK_KR: [&str; 15] = [
    "Noto Serif CJK KR",
    "Noto Sans CJK KR",
    "Malgun Gothic",
    "Noto Serif CJK JP",
    "Noto Sans CJK JP",
    "Hiragino Mincho ProN",
    "Hiragino Sans",
    "Yu Mincho",
    "Yu Gothic",
    "IPAexMincho",
    "Meiryo",
    "MS Mincho",
    "Noto Serif CJK SC",
    "Noto Sans CJK SC",
    "PingFang SC",
];

fn cjk_list_for_lang(lang: &str) -> &'static [&'static str] {
    let lower = lang.to_ascii_lowercase();
    if lower == "zh" || lower.starts_with("zh-") || lower.starts_with("zh_") {
        &CJK_FALLBACK_SC
    } else if lower == "ko" || lower.starts_with("ko-") || lower.starts_with("ko_") {
        &CJK_FALLBACK_KR
    } else {
        &CJK_FALLBACK_JP
    }
}

pub(super) fn prose_font_stack(primary: &str, lang: &str, fonts: &FontStore) -> Vec<String> {
    let mut stack = vec![primary.to_string()];
    if !primary.eq_ignore_ascii_case(DEFAULT_FONT) {
        stack.push(DEFAULT_FONT.to_string());
    }
    for fam in cjk_list_for_lang(lang) {
        if !stack.iter().any(|s| s.eq_ignore_ascii_case(fam))
            && fonts.book().contains_family(&fam.to_lowercase())
        {
            stack.push((*fam).to_string());
        }
    }
    stack
}

pub(super) fn comic_font_stack(fonts: &FontStore) -> Vec<String> {
    prose_font_stack(DEFAULT_FONT, "ja", fonts)
}

pub(super) fn script_of(ch: char) -> Option<&'static str> {
    let cp = ch as u32;
    match cp {
        0x3000..=0x30FF
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF
        | 0xF900..=0xFAFF
        | 0xFF00..=0xFFEF
        | 0x20000..=0x323AF => Some("CJK"),
        0xAC00..=0xD7AF | 0x1100..=0x11FF => Some("Hangul"),
        0x0600..=0x06FF | 0x0750..=0x077F => Some("Arabic"),
        0x0590..=0x05FF => Some("Hebrew"),
        0x0400..=0x04FF => Some("Cyrillic"),
        0x0370..=0x03FF => Some("Greek"),
        0x0E00..=0x0E7F => Some("Thai"),
        0x0900..=0x097F => Some("Devanagari"),
        _ => None,
    }
}

fn active_fonts_cover(fonts: &FontStore, stack: &[String], ch: char) -> bool {
    let cp = ch as u32;
    for fam in stack {
        let lower = fam.to_lowercase();
        if let Some(idx) = fonts.book().select(&lower, Default::default())
            && let Some(font) = fonts.font(idx)
            && font.info().coverage.contains(cp)
        {
            return true;
        }
    }
    let s = ch.to_string();
    if let Some(idx) = fonts.book().select_fallback(None, Default::default(), &s)
        && let Some(font) = fonts.font(idx)
        && font.info().coverage.contains(cp)
    {
        return true;
    }
    false
}

pub(super) fn collect_rendered_strings<'a>(v: &'a JsonValue, out: &mut Vec<&'a str>) {
    match v {
        JsonValue::String(s) => out.push(s.as_str()),
        JsonValue::Array(a) => {
            for item in a {
                collect_rendered_strings(item, out);
            }
        }
        JsonValue::Object(m) => {
            for (k, item) in m {
                if !matches!(
                    k.as_str(),
                    "t" | "id" | "file" | "url" | "rough_file" | "underlay_file" | "kind"
                ) {
                    collect_rendered_strings(item, out);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn detect_missing_scripts(
    fonts: &FontStore,
    stack: &[String],
    texts: &[&str],
) -> Vec<String> {
    let mut missing = BTreeSet::new();
    for text in texts {
        for ch in text.chars() {
            if let Some(script) = script_of(ch)
                && !missing.contains(script)
                && !active_fonts_cover(fonts, stack, ch)
            {
                missing.insert(script);
            }
        }
    }
    missing.into_iter().map(str::to_string).collect()
}
