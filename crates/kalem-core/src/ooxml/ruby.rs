use std::sync::Arc;

use roxmltree::Node;

use crate::Result;

use super::parse::{ParseCtx, bool_prop, is_w, push_warn, rev_meta, w_attr};
use super::{DocxInline, DocxRevKind, DocxRevMeta, DocxWarningKind};

pub(super) struct RubyRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub rev: Option<Arc<DocxRevMeta>>,
}

fn parse_ruby_rpr(node: Node<'_, '_>) -> (bool, bool, bool, bool) {
    let (mut b, mut i, mut s, mut u) = (false, false, false, false);
    if let Some(rpr) = node.children().find(|n| is_w(*n, "rPr")) {
        for p in rpr.children().filter(|n| n.is_element()) {
            if is_w(p, "b") {
                b = bool_prop(p);
            } else if is_w(p, "i") {
                i = bool_prop(p);
            } else if is_w(p, "strike") || is_w(p, "dstrike") {
                s = bool_prop(p);
            } else if is_w(p, "u") {
                u = w_attr(p, "val").is_none_or(|v| v != "none");
            }
        }
    }
    (b, i, s, u)
}

fn same_rev(a: &Option<Arc<DocxRevMeta>>, b: &Option<Arc<DocxRevMeta>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => x.kind == y.kind && x.id == y.id,
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn parse_ruby(
    ruby: Node<'_, '_>,
    ctx: &mut ParseCtx<'_>,
    active_rev: Option<&Arc<DocxRevMeta>>,
    outer_bold: bool,
    outer_italic: bool,
    outer_strike: bool,
    outer_underline: bool,
    outer_code: bool,
    out: &mut Vec<DocxInline>,
) -> Result<()> {
    let mut base_runs = Vec::new();
    let mut rt_runs = Vec::new();
    let inherited = active_rev.map(Arc::clone);
    for part in ruby.children().filter(|n| n.is_element()) {
        if is_w(part, "rubyBase") {
            collect_ruby_runs(
                part,
                inherited.as_ref(),
                outer_bold,
                outer_italic,
                outer_strike,
                outer_underline,
                &mut base_runs,
            );
        } else if is_w(part, "rt") {
            collect_ruby_runs(
                part,
                inherited.as_ref(),
                false,
                false,
                false,
                false,
                &mut rt_runs,
            );
        }
    }
    if base_runs.is_empty() {
        return Ok(());
    }
    let any_underline = base_runs.iter().any(|r| r.underline);
    if any_underline && !outer_underline {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::UnderlineAsItalic,
            None,
        );
    }

    let first_rev = base_runs[0].rev.clone();
    let uniform = base_runs.iter().all(|r| same_rev(&r.rev, &first_rev))
        && rt_runs.iter().all(|r| same_rev(&r.rev, &first_rev));

    if !uniform {
        push_warn(
            ctx.warnings,
            ctx.warned,
            DocxWarningKind::CriticFallback,
            Some("mixed_ruby_revisions".into()),
        );
        for run in base_runs {
            if run.text.is_empty() {
                continue;
            }
            ctx.budget.charge(run.text.len())?;
            out.push(DocxInline::Text {
                text: run.text,
                bold: run.bold,
                italic: run.italic,
                strike: run.strike,
                underline: run.underline,
                code: outer_code,
                rev: run.rev,
            });
        }
        return Ok(());
    }

    let mut base = String::new();
    let mut reading = String::new();
    let (mut b, mut i, mut s, mut u) = (outer_bold, outer_italic, outer_strike, outer_underline);
    for run in base_runs {
        b |= run.bold;
        i |= run.italic;
        s |= run.strike;
        u |= run.underline;
        base.push_str(&run.text);
    }
    for run in rt_runs {
        reading.push_str(&run.text);
    }
    let base_trimmed = base.trim();
    let reading_trimmed = reading.trim();
    if base_trimmed.is_empty() {
        return Ok(());
    }
    ctx.budget.charge(base.len() + reading.len() + 3)?;
    if reading_trimmed.is_empty() {
        out.push(DocxInline::Text {
            text: base,
            bold: b,
            italic: i,
            strike: s,
            underline: u,
            code: outer_code,
            rev: first_rev,
        });
    } else {
        out.push(DocxInline::Ruby {
            base: base_trimmed.to_string(),
            reading: reading_trimmed.to_string(),
            bold: b,
            italic: i,
            strike: s,
            underline: u,
            rev: first_rev,
        });
    }
    Ok(())
}

pub(super) fn collect_ruby_runs(
    container: Node<'_, '_>,
    active_rev: Option<&Arc<DocxRevMeta>>,
    outer_bold: bool,
    outer_italic: bool,
    outer_strike: bool,
    outer_underline: bool,
    out: &mut Vec<RubyRun>,
) {
    for child in container.children().filter(|n| n.is_element()) {
        if is_w(child, "r") {
            let (rb, ri, rs, ru) = parse_ruby_rpr(child);
            let mut text = String::new();
            for gc in child.children().filter(|n| n.is_element()) {
                if (is_w(gc, "t") || is_w(gc, "delText"))
                    && let Some(t) = gc.text()
                {
                    text.push_str(t);
                }
            }
            if !text.is_empty() {
                out.push(RubyRun {
                    text,
                    bold: outer_bold || rb,
                    italic: outer_italic || ri,
                    strike: outer_strike || rs,
                    underline: outer_underline || ru,
                    rev: active_rev.map(Arc::clone),
                });
            }
        } else if is_w(child, "ins") {
            let rev = Arc::new(rev_meta(child, DocxRevKind::Insert, None));
            collect_ruby_runs(
                child,
                Some(&rev),
                outer_bold,
                outer_italic,
                outer_strike,
                outer_underline,
                out,
            );
        } else if is_w(child, "del") {
            let rev = Arc::new(rev_meta(child, DocxRevKind::Delete, None));
            collect_ruby_runs(
                child,
                Some(&rev),
                outer_bold,
                outer_italic,
                outer_strike,
                outer_underline,
                out,
            );
        } else if is_w(child, "moveFrom") {
            let rev = Arc::new(rev_meta(child, DocxRevKind::MoveFrom, None));
            collect_ruby_runs(
                child,
                Some(&rev),
                outer_bold,
                outer_italic,
                outer_strike,
                outer_underline,
                out,
            );
        } else if is_w(child, "moveTo") {
            let rev = Arc::new(rev_meta(child, DocxRevKind::MoveTo, None));
            collect_ruby_runs(
                child,
                Some(&rev),
                outer_bold,
                outer_italic,
                outer_strike,
                outer_underline,
                out,
            );
        }
    }
}

pub(super) fn ruby_plain_accepted(ruby: Node<'_, '_>) -> String {
    let mut base_runs = Vec::new();
    let mut rt_runs = Vec::new();
    for part in ruby.children().filter(|n| n.is_element()) {
        if is_w(part, "rubyBase") {
            collect_ruby_runs(part, None, false, false, false, false, &mut base_runs);
        } else if is_w(part, "rt") {
            collect_ruby_runs(part, None, false, false, false, false, &mut rt_runs);
        }
    }
    let is_deleted = |r: &RubyRun| {
        matches!(
            r.rev.as_ref().map(|m| m.kind),
            Some(DocxRevKind::Delete | DocxRevKind::MoveFrom)
        )
    };
    let mut base = String::new();
    let mut reading = String::new();
    let mut has_mixed = false;
    let first = base_runs
        .first()
        .and_then(|r| r.rev.as_ref().map(|m| m.kind));
    for r in &base_runs {
        if r.rev.as_ref().map(|m| m.kind) != first {
            has_mixed = true;
        }
        if !is_deleted(r) {
            base.push_str(&r.text);
        }
    }
    for r in &rt_runs {
        if r.rev.as_ref().map(|m| m.kind) != first {
            has_mixed = true;
        }
        if !is_deleted(r) {
            reading.push_str(&r.text);
        }
    }
    let bt = base.trim();
    let rt = reading.trim();
    if !has_mixed
        && crate::furigana::is_valid_part(bt, crate::furigana::MAX_BASE_CHARS)
        && crate::furigana::is_valid_part(rt, crate::furigana::MAX_READING_CHARS)
    {
        format!("{{{bt}|{rt}}}")
    } else {
        base
    }
}
