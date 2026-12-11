use super::ast::Newline;

pub(super) struct Line<'a> {
    pub(super) text: &'a str,
    pub(super) eol: &'a str,
    pub(super) from: usize,
    pub(super) to: usize,
}

pub(super) struct MaskInfo {
    pub(super) masked: Vec<bool>,
    pub(super) protected_spans: Vec<(usize, usize, bool)>,
    pub(super) unterminated_comment: Option<usize>,
}

pub(super) fn split_lines(src: &str, base: usize) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let mut pos = 0;
    for chunk in src.split_inclusive('\n') {
        let (text, eol) = if let Some(s) = chunk.strip_suffix("\r\n") {
            (s, "\r\n")
        } else if let Some(s) = chunk.strip_suffix('\n') {
            (s, "\n")
        } else {
            (chunk, "")
        };
        out.push(Line {
            text,
            eol,
            from: base + pos,
            to: base + pos + chunk.len(),
        });
        pos += chunk.len();
    }
    out
}

pub(super) fn detect_newline(src: &str) -> Newline {
    match src.find('\n') {
        Some(i) if i > 0 && src.as_bytes()[i - 1] == b'\r' => Newline::CrLf,
        _ => Newline::Lf,
    }
}

pub(super) fn build_mask(src: &str, lines: &[Line<'_>], base: usize) -> MaskInfo {
    let len = src.len();
    let mut masked = vec![false; len];
    let mut fenced = vec![false; len];
    let mut protected_spans = Vec::new();
    let mut fence: Option<(u8, usize)> = None;

    for line in lines {
        let lead = line.text.bytes().take_while(|&b| b == b' ').count();
        let rest = &line.text[lead..];
        let run = |c: u8| rest.bytes().take_while(|&b| b == c).count();
        let opener = (lead <= 3)
            .then(|| (*b"`~").into_iter().find(|&c| run(c) >= 3))
            .flatten();
        let rel_from = line.from - base;
        let rel_to = line.to - base;
        match (fence, opener) {
            (None, Some(c)) => {
                fence = Some((c, run(c)));
                for i in rel_from..rel_to {
                    masked[i] = true;
                    fenced[i] = true;
                }
            }
            (Some((c, n)), _) => {
                if lead <= 3
                    && run(c) >= n
                    && rest[run(c)..].bytes().all(|b| b == b' ' || b == b'\t')
                {
                    fence = None;
                }
                for i in rel_from..rel_to {
                    masked[i] = true;
                    fenced[i] = true;
                }
            }
            (None, None) => {}
        }
    }

    let bytes = src.as_bytes();
    let mut i = 0;
    let mut unterminated_comment = None;

    while i < len {
        if fenced[i] {
            i += 1;
            continue;
        }
        if bytes[i] == b'`' {
            i = skip_inline_code(bytes, &fenced, i);
            continue;
        }
        if src[i..].starts_with("<!--") {
            let search_from = i + 4;
            if let Some(rel_end) = src[search_from..].find("-->") {
                let end = search_from + rel_end + 3;
                let is_multiline = src[i..end].contains('\n');
                for slot in &mut masked[i..end] {
                    *slot = true;
                }
                if is_multiline {
                    protected_spans.push((base + i, base + end, false));
                }
                i = end;
            } else {
                unterminated_comment = Some(base + i);
                for slot in &mut masked[i..len] {
                    *slot = true;
                }
                break;
            }
            continue;
        }
        if let Some(end) = match_critic(src, i) {
            for slot in &mut masked[i..end] {
                *slot = true;
            }
            protected_spans.push((base + i, base + end, true));
            i = end;
            continue;
        }
        i += src[i..].chars().next().map_or(1, char::len_utf8);
    }

    MaskInfo {
        masked,
        protected_spans,
        unterminated_comment,
    }
}

fn skip_inline_code(bytes: &[u8], fenced: &[bool], start: usize) -> usize {
    let len = bytes.len();
    let n = bytes[start..].iter().take_while(|&&b| b == b'`').count();
    let mut j = start + n;
    while j < len && !fenced[j] {
        if bytes[j] == b'\n'
            && (bytes.get(j + 1) == Some(&b'\n')
                || (bytes.get(j + 1) == Some(&b'\r') && bytes.get(j + 2) == Some(&b'\n')))
        {
            break;
        }
        if bytes[j] == b'`' {
            let m = bytes[j..].iter().take_while(|&&b| b == b'`').count();
            if m == n {
                return j + m;
            }
            j += m;
        } else {
            j += 1;
        }
    }
    start + n
}

fn match_critic(src: &str, start: usize) -> Option<usize> {
    const FORMS: [(&str, &str); 5] = [
        ("{++", "++}"),
        ("{--", "--}"),
        ("{~~", "~~}"),
        ("{==", "==}"),
        ("{>>", "<<}"),
    ];
    for (open, close) in FORMS {
        if src[start..].starts_with(open) {
            let body_start = start + open.len();
            if let Some(rel_end) = src[body_start..].find(close) {
                if open == "{~~" && !src[body_start..body_start + rel_end].contains("~>") {
                    return None;
                }
                return Some(body_start + rel_end + close.len());
            }
        }
    }
    None
}

pub(super) fn has_git_conflict_markers(lines: &[Line<'_>], masked: &[bool], base: usize) -> bool {
    let mut saw_start = false;
    let mut saw_mid = false;
    for line in lines {
        let rel = line.from - base;
        if rel < masked.len() && masked[rel] {
            continue;
        }
        if line.text.starts_with("<<<<<<<") {
            saw_start = true;
        } else if saw_start && line.text.starts_with("=======") {
            saw_mid = true;
        } else if saw_mid && line.text.starts_with(">>>>>>>") {
            return true;
        }
    }
    false
}
