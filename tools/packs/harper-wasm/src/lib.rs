use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use harper_core::linting::{LintGroup, LintKind, Suggestion};
use harper_core::parsers::MarkdownOptions;
use harper_core::spell::{FstDictionary, MergedDictionary, MutableDictionary};
use harper_core::{Dialect, Document};
use serde::{Deserialize, Serialize};

const MAX_SUGGESTIONS: usize = 5;

#[derive(Deserialize)]
struct ConfigInput {
    #[serde(default)]
    dialect: String,
    #[serde(default)]
    preset: String,
    #[serde(default)]
    custom_words: Vec<String>,
    #[serde(default)]
    ignored_rules: Vec<String>,
}

#[derive(Deserialize)]
struct LintRequest {
    paragraphs: Vec<ParagraphInput>,
}

#[derive(Deserialize)]
struct ParagraphInput {
    offset: usize,
    text: String,
}

#[derive(Serialize)]
struct LintOutput {
    from: usize,
    to: usize,
    kind: &'static str,
    rule: String,
    message: String,
    suggestions: Vec<String>,
}

struct Engine {
    dict: Arc<MergedDictionary>,
    linter: LintGroup,
    fiction_preset: bool,
    ignored_rules: HashSet<String>,
}

impl Engine {
    fn new(cfg: ConfigInput) -> Self {
        let curated = FstDictionary::curated();
        let mut custom = MutableDictionary::new();
        for word in &cfg.custom_words {
            let trimmed = word.trim();
            if !trimmed.is_empty() {
                custom.append_word_str(trimmed, Default::default());
            }
        }
        let mut merged = MergedDictionary::new();
        merged.add_dictionary(curated);
        merged.add_dictionary(Arc::new(custom));
        let dict = Arc::new(merged);

        let dialect = match cfg.dialect.as_str() {
            "british" => Dialect::British,
            "canadian" => Dialect::Canadian,
            "australian" => Dialect::Australian,
            _ => Dialect::American,
        };
        let mut linter = LintGroup::new_curated(dict.clone(), dialect);
        let ignored_rules: HashSet<String> = cfg.ignored_rules.into_iter().collect();
        for rule in &ignored_rules {
            linter.config.set_rule_enabled(rule, false);
        }
        let fiction_preset = cfg.preset != "standard";
        Self {
            dict,
            linter,
            fiction_preset,
            ignored_rules,
        }
    }

    fn lint_paragraphs(&mut self, paragraphs: &[ParagraphInput]) -> Vec<LintOutput> {
        let mut results = Vec::new();
        for para in paragraphs {
            if para.text.trim().is_empty() {
                continue;
            }
            let doc = Document::new_markdown(&para.text, MarkdownOptions::default(), &self.dict);
            let source: Vec<char> = para.text.chars().collect();
            let utf16_map = build_char_to_utf16(&source);
            let organized = self.linter.organized_lints(&doc);

            for (rule, lints) in organized {
                if self.ignored_rules.contains(&rule) {
                    continue;
                }
                for lint in lints {
                    if self.fiction_preset && is_noisy_for_fiction(lint.lint_kind) {
                        continue;
                    }
                    let start = lint.span.start.min(source.len());
                    let end = lint.span.end.min(source.len());
                    if end <= start {
                        continue;
                    }
                    let span_text: String = source[start..end].iter().collect();
                    let suggestions = lint
                        .suggestions
                        .iter()
                        .take(MAX_SUGGESTIONS)
                        .map(|s| format_suggestion(s, &span_text))
                        .collect();
                    results.push(LintOutput {
                        from: para.offset + utf16_map[start],
                        to: para.offset + utf16_map[end],
                        kind: classify_kind(lint.lint_kind),
                        rule: rule.clone(),
                        message: lint.message,
                        suggestions,
                    });
                }
            }
        }
        results.sort_by_key(|l| (l.from, l.to, if l.rule == "SpellCheck" { 1u8 } else { 0u8 }));
        let mut deduped: Vec<LintOutput> = Vec::with_capacity(results.len());
        for item in results {
            if let Some(prev) = deduped.last_mut()
                && prev.from == item.from
                && prev.to == item.to
            {
                for s in item.suggestions {
                    if prev.suggestions.len() < MAX_SUGGESTIONS && !prev.suggestions.contains(&s) {
                        prev.suggestions.push(s);
                    }
                }
                continue;
            }
            deduped.push(item);
        }
        deduped
    }
}

fn build_char_to_utf16(chars: &[char]) -> Vec<usize> {
    let mut map = Vec::with_capacity(chars.len() + 1);
    let mut u16_pos = 0usize;
    for &ch in chars {
        map.push(u16_pos);
        u16_pos += ch.len_utf16();
    }
    map.push(u16_pos);
    map
}

fn is_noisy_for_fiction(kind: LintKind) -> bool {
    matches!(
        kind,
        LintKind::Style
            | LintKind::Enhancement
            | LintKind::Readability
            | LintKind::Formatting
            | LintKind::Regionalism
    )
}

fn classify_kind(kind: LintKind) -> &'static str {
    match kind {
        LintKind::Spelling | LintKind::Typo => "spelling",
        LintKind::Repetition
        | LintKind::Redundancy
        | LintKind::Style
        | LintKind::Enhancement
        | LintKind::Readability => "style",
        _ => "grammar",
    }
}

fn format_suggestion(s: &Suggestion, original: &str) -> String {
    match s {
        Suggestion::ReplaceWith(chars) => chars.iter().collect(),
        Suggestion::InsertAfter(chars) => {
            let mut out = original.to_string();
            for ch in chars {
                out.push(*ch);
            }
            out
        }
        Suggestion::Remove => String::new(),
    }
}

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
    static RESULT_BUF: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    // SAFETY: ptr and len match a previous `alloc` call from the host worker.
    unsafe {
        let _ = Vec::from_raw_parts(ptr, 0, len);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn result_ptr() -> *const u8 {
    RESULT_BUF.with(|b| b.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn result_len() -> usize {
    RESULT_BUF.with(|b| b.borrow().len())
}

#[unsafe(no_mangle)]
pub extern "C" fn configure(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() {
        return 1;
    }
    // SAFETY: host passes valid UTF-8 JSON buffer allocated via `alloc`.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(cfg) = serde_json::from_slice::<ConfigInput>(bytes) else {
        return 2;
    };
    let engine = Engine::new(cfg);
    ENGINE.with(|slot| *slot.borrow_mut() = Some(engine));
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn lint_paragraphs(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() {
        return 1;
    }
    // SAFETY: host passes valid UTF-8 JSON buffer allocated via `alloc`.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    let Ok(req) = serde_json::from_slice::<LintRequest>(bytes) else {
        return 2;
    };
    let lints = ENGINE.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let engine = borrow.get_or_insert_with(|| {
            Engine::new(ConfigInput {
                dialect: String::new(),
                preset: String::new(),
                custom_words: Vec::new(),
                ignored_rules: Vec::new(),
            })
        });
        engine.lint_paragraphs(&req.paragraphs)
    });
    let Ok(out) = serde_json::to_vec(&lints) else {
        return 3;
    };
    RESULT_BUF.with(|buf| *buf.borrow_mut() = out);
    0
}
