use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, mpsc};
use std::time::Duration;

use dom_smoothie::{Config, Readability, TextMode};
use regex::Regex;
use reqwest::Url;

use super::net::{Fail, Fetch, Want, decode, sniff};
use super::{image_magic, is_pdf, one_line};
use crate::model::ClipFailure;

pub const MAX_ELEMENTS: usize = 100_000;
pub const MIN_TEXT: usize = 140;
pub const MAX_TITLE: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub title: String,
    pub byline: Option<String>,
    pub site: Option<String>,
    pub markdown: String,
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub dest: String,
    pub name: String,
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub enum Clipped {
    Note {
        url: Url,
        article: Article,
        pictures: Vec<Picture>,
    },
    File {
        url: Url,
        stem: String,
        ext: &'static str,
        bytes: Vec<u8>,
    },
    Text {
        url: Url,
        title: String,
        text: String,
    },
}

pub fn last_segment(url: &Url) -> String {
    let seg = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .unwrap_or("");
    percent_decode(seg)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn host(url: &Url) -> String {
    url.host_str().unwrap_or("").to_string()
}

fn cancellable<T: Send + 'static>(
    cancel: &Arc<AtomicBool>,
    f: impl FnOnce() -> Result<T, Fail> + Send + 'static,
) -> Result<T, Fail> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(Fail::new(ClipFailure::Cancelled));
        }
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(r) => return r,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(Fail::with(ClipFailure::Offline, "the fetch stopped"));
            }
        }
    }
}

fn get(
    fetch: &Arc<dyn Fetch>,
    url: &Url,
    want: Want,
    cancel: &Arc<AtomicBool>,
) -> Result<super::net::Response, Fail> {
    let (f, u, c) = (fetch.clone(), url.clone(), cancel.clone());
    cancellable(cancel, move || f.get(&u, want, &c))
}

pub fn clip(
    fetch: &Arc<dyn Fetch>,
    url: &Url,
    images: bool,
    cancel: &Arc<AtomicBool>,
) -> Result<Clipped, Fail> {
    let resp = get(fetch, url, Want::Page, cancel)?;
    let media = resp
        .media
        .clone()
        .or_else(|| sniff(&resp.bytes).map(str::to_string))
        .ok_or_else(|| Fail::with(ClipFailure::Unsupported, "unknown"))?;
    let limits = fetch.limits().clone();
    let file = |ext: &'static str, ok: bool| -> Result<Clipped, Fail> {
        if !ok {
            return Err(Fail::with(ClipFailure::Unsupported, media.clone()));
        }
        let seg = last_segment(&resp.url);
        let stem = match super::stem_of(&seg).trim() {
            "" => "download".to_string(),
            s => s.to_string(),
        };
        Ok(Clipped::File {
            url: resp.url.clone(),
            stem,
            ext,
            bytes: resp.bytes.clone(),
        })
    };
    match media.as_str() {
        "text/html" | "application/xhtml+xml" => {
            if resp.bytes.len() as u64 > limits.html {
                return Err(Fail::new(ClipFailure::TooLarge));
            }
            let html = decode(&resp.bytes, resp.charset.as_deref(), true);
            let article = extract(html, &resp.url)?;
            let mut pictures = Vec::new();
            if images {
                pictures = fetch_pictures(fetch, &resp.url, &article.markdown, &limits, cancel)?;
            }
            Ok(Clipped::Note {
                url: resp.url,
                article,
                pictures,
            })
        }
        "text/plain" => {
            if resp.bytes.len() as u64 > limits.html {
                return Err(Fail::new(ClipFailure::TooLarge));
            }
            let text = decode(&resp.bytes, resp.charset.as_deref(), false);
            let seg = last_segment(&resp.url);
            let title = match one_line(super::stem_of(&seg), MAX_TITLE) {
                t if t.is_empty() => host(&resp.url),
                t => t,
            };
            Ok(Clipped::Text {
                url: resp.url,
                title,
                text,
            })
        }
        "application/pdf" => file("pdf", is_pdf(&resp.bytes)),
        "image/png" => file("png", image_magic(&resp.bytes) == Some("png")),
        "image/jpeg" => file("jpg", image_magic(&resp.bytes) == Some("jpg")),
        "image/gif" => file("gif", image_magic(&resp.bytes) == Some("gif")),
        "image/webp" => file("webp", image_magic(&resp.bytes) == Some("webp")),
        other => Err(Fail::with(ClipFailure::Unsupported, other)),
    }
}

fn fetch_pictures(
    fetch: &Arc<dyn Fetch>,
    page_url: &Url,
    markdown: &str,
    limits: &super::net::Limits,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<Picture>, Fail> {
    let mut out: Vec<Picture> = Vec::new();
    let mut tried = 0;
    for span in crate::assets::image_spans(markdown) {
        if out.iter().any(|p| p.dest == span.dest) {
            continue;
        }
        if cancel.load(Ordering::SeqCst) {
            return Err(Fail::new(ClipFailure::Cancelled));
        }
        let mut pic = Picture {
            dest: span.dest.clone(),
            name: "image".into(),
            bytes: None,
        };
        let fetchable = span.dest.starts_with("data:image/")
            || Url::parse(&span.dest).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
        if fetchable && tried < limits.pictures {
            tried += 1;
            pic.bytes = match data_image(&span.dest) {
                Some(b) => Some(b).filter(|b| b.len() as u64 <= limits.picture),
                None => {
                    let u = Url::parse(&span.dest).expect("checked above");
                    if !super::net::redirect_allowed(page_url, &u) {
                        None
                    } else {
                        let seg = last_segment(&u);
                        if !seg.is_empty() {
                            pic.name = seg;
                        }
                        match get(fetch, &u, Want::Picture, cancel) {
                            Ok(r) => Some(r.bytes),
                            Err(f) if f.reason == ClipFailure::Cancelled => return Err(f),
                            Err(_) => None,
                        }
                    }
                }
            };
        }
        out.push(pic);
    }
    Ok(out)
}

fn data_image(src: &str) -> Option<Vec<u8>> {
    let rest = src.strip_prefix("data:image/")?;
    let (_, data) = rest.split_once(";base64,")?;
    crate::assets::decode_base64(data).ok()
}

pub fn extract(html: String, url: &Url) -> Result<Article, Fail> {
    let url = url.clone();
    std::thread::Builder::new()
        .name("web-clip-article".into())
        .stack_size(256 * 1024 * 1024)
        .spawn(move || extract_now(&html, &url))
        .map_err(|e| Fail::with(ClipFailure::NoArticle, e.to_string()))?
        .join()
        .unwrap_or_else(|_| {
            Err(Fail::with(
                ClipFailure::NoArticle,
                "the page broke the reader",
            ))
        })
}

static JS_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\[([^\]]*)\]\(\s*(?:javascript|vbscript|data):[^)]*\)").expect("valid")
});
static LINK_DEST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\([^)]*\)").expect("valid"));

pub const MAX_DEPTH: usize = 2_000;

const NO_DEPTH: &[&str] = &[
    "p", "li", "dt", "dd", "option", "optgroup", "tr", "td", "th", "tbody", "thead", "tfoot",
    "colgroup", "rt", "rp", "rb", "rtc", "html", "head", "body", "area", "base", "br", "col",
    "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr", "param", "keygen",
];

fn too_big_to_read(html: &str) -> bool {
    let b = html.as_bytes();
    let (mut tags, mut depth, mut i) = (0usize, 0usize, 0usize);
    while let Some(off) = b[i..].iter().position(|&c| c == b'<') {
        i += off + 1;
        if b[i..].starts_with(b"!--") {
            i = find_from(b, i, b"-->").map_or(b.len(), |e| e + 3);
            continue;
        }
        let end = b.get(i) == Some(&b'/');
        let start = if end { i + 1 } else { i };
        let name_len = b[start..]
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric())
            .count();
        if name_len == 0 || !b[start].is_ascii_alphabetic() {
            continue;
        }
        let name = html[start..start + name_len].to_ascii_lowercase();
        let close = find_from(b, start, b">").unwrap_or(b.len());
        let self_closing = close > 0 && b.get(close - 1) == Some(&b'/');
        i = close.min(b.len());
        if end {
            if !NO_DEPTH.contains(&name.as_str()) {
                depth = depth.saturating_sub(1);
            }
            continue;
        }
        tags += 1;
        if tags > MAX_ELEMENTS {
            return true;
        }
        if matches!(name.as_str(), "script" | "style" | "textarea" | "title") {
            let closing = format!("</{name}");
            let lower_from = i;
            i = find_ci(b, lower_from, closing.as_bytes()).unwrap_or(b.len());
            continue;
        }
        if !self_closing && !NO_DEPTH.contains(&name.as_str()) {
            depth += 1;
            if depth > MAX_DEPTH {
                return true;
            }
        }
    }
    false
}

fn find_from(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| from + p)
}

fn find_ci(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
        .map(|p| from + p)
}

fn extract_now(html: &str, url: &Url) -> Result<Article, Fail> {
    let no_article = || Fail::new(ClipFailure::NoArticle);
    if too_big_to_read(html) {
        return Err(Fail::with(
            ClipFailure::NoArticle,
            "too many or too deep elements",
        ));
    }
    let cfg = Config {
        max_elements_to_parse: MAX_ELEMENTS,
        text_mode: TextMode::Markdown,
        ..Default::default()
    };
    let mut r = Readability::new(html, Some(url.as_str()), Some(cfg)).map_err(|_| no_article())?;
    r.doc
        .select("iframe, frame, frameset, object, embed, applet, template, noembed, noframes, meta[http-equiv]")
        .remove();
    for node in r.doc.select("*").nodes() {
        let names: Vec<String> = node
            .attrs()
            .iter()
            .map(|a| a.name.local.to_string())
            .filter(|n| n.to_ascii_lowercase().starts_with("on"))
            .collect();
        if !names.is_empty() {
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            node.remove_attrs(&refs);
        }
        for attr in ["href", "src"] {
            if node.attr(attr).is_some_and(|v| {
                let v = v.trim().to_ascii_lowercase();
                v.starts_with("javascript:") || v.starts_with("vbscript:")
            }) {
                node.remove_attr(attr);
            }
        }
    }
    let a = r.parse().map_err(|_| no_article())?;
    let markdown = tidy_escapes(&JS_LINK.replace_all(&a.text_content, "$1"));
    let markdown = super::clip_body(markdown.trim());
    let text_len = LINK_DEST
        .replace_all(&markdown, "]")
        .chars()
        .filter(|c| !c.is_whitespace() && !"#*_[]!>`\\-|".contains(*c))
        .count();
    if text_len < MIN_TEXT {
        return Err(no_article());
    }
    let title = match one_line(&a.title, MAX_TITLE) {
        t if t.is_empty() => host(url),
        t => t,
    };
    let opt = |s: Option<String>| s.map(|s| one_line(&s, MAX_TITLE)).filter(|s| !s.is_empty());
    Ok(Article {
        title,
        byline: opt(a.byline),
        site: opt(a.site_name),
        markdown,
    })
}

pub fn tidy_escapes(md: &str) -> String {
    let mut out = String::with_capacity(md.len());
    let mut fenced = false;
    for line in md.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced || line.trim_start().starts_with("```") {
            out.push_str(line);
            continue;
        }
        let start = out.len();
        let mut code = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '`' {
                code = !code;
            }
            let next = chars.peek().copied();
            let keep = |next: char, after: Option<char>, before: &str| match next {
                '.' => {
                    let b = before.trim_start();
                    !b.is_empty()
                        && b.chars().all(|d| d.is_ascii_digit())
                        && after.is_none_or(char::is_whitespace)
                }
                '+' | '#' => before.trim().is_empty(),
                '!' => after == Some('['),
                '(' | ')' | '"' => false,
                _ => true,
            };
            if c == '\\'
                && !code
                && let Some(n) = next
            {
                let mut ahead = chars.clone();
                ahead.next();
                if !keep(n, ahead.next(), &out[start..]) {
                    out.push(n);
                    chars.next();
                    continue;
                }
            }
            out.push(c);
        }
    }
    out
}

pub fn rewrite_pictures(markdown: &str, to: &[(String, String)]) -> String {
    let spans = crate::assets::image_spans(markdown);
    let mut out = String::with_capacity(markdown.len());
    let mut pos = 0;
    for s in spans {
        let Some((_, new)) = to.iter().find(|(d, _)| *d == s.dest) else {
            continue;
        };
        let r: Range<usize> = s.start..s.end;
        out.push_str(&markdown[pos..r.start]);
        out.push_str(&format!("![{}]({new})", s.alt));
        pos = r.end;
    }
    out.push_str(&markdown[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needless_escapes_go() {
        let cases = [
            (
                r#"At dusk\. \(Really\!\) \"Yes\" 2\+2\#1"#,
                r#"At dusk. (Really!) "Yes" 2+2#1"#,
            ),
            (r"1986\. was a year", r"1986\. was a year"),
            (r"\# not a heading", r"\# not a heading"),
            (r"\+ not a list", r"\+ not a list"),
            (r"\![not an image]", r"\![not an image]"),
            (r"\*keep\* \{\>\>no\<\<\}", r"\*keep\* \{\>\>no\<\<\}"),
            (r"`a\.b` c\.", r"`a\.b` c."),
        ];
        for (from, want) in cases {
            assert_eq!(
                tidy_escapes(&format!("{from}\n")),
                format!("{want}\n"),
                "{from}"
            );
        }
        assert_eq!(
            tidy_escapes("```\nx\\.y\n```\nz\\.\n"),
            "```\nx\\.y\n```\nz.\n"
        );
    }

    #[test]
    fn deep_or_huge_pages_are_caught_before_parsing() {
        let deep = format!(
            "{}x{}",
            "<div>".repeat(MAX_DEPTH + 1),
            "</div>".repeat(MAX_DEPTH + 1)
        );
        assert!(too_big_to_read(&deep));
        let fine = format!(
            "{}x{}",
            "<div>".repeat(MAX_DEPTH),
            "</div>".repeat(MAX_DEPTH)
        );
        assert!(!too_big_to_read(&fine));
        let flat = "<p>a<li>b<br><img src=x><!-- <div><div> -->".repeat(5_000)
            + "<script>for (;;) { '<div>' }</script><b>x</b>";
        assert!(!too_big_to_read(&flat));
        let many = "<b>x</b>".repeat(MAX_ELEMENTS + 1);
        assert!(too_big_to_read(&many));
    }
}
