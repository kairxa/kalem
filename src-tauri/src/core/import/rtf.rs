use std::collections::HashMap;

use encoding_rs::Encoding;

use crate::core::model::ImportIssueKind;

pub const MAX_DEPTH: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    Bytes { data: Vec<u8>, ext: &'static str },
    Attachment(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub footnote: bool,
    pub rtf: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Converted {
    pub markdown: String,
    pub issues: Vec<(ImportIssueKind, Option<String>)>,
}

pub fn to_markdown(
    rtf: &[u8],
    comments: &HashMap<String, Comment>,
    image: &mut dyn FnMut(Picture) -> Option<String>,
) -> Converted {
    let start = rtf
        .iter()
        .position(|b| !b.is_ascii_whitespace() && *b != 0xEF && *b != 0xBB && *b != 0xBF)
        .unwrap_or(rtf.len());
    if !rtf[start..].starts_with(b"{\\rtf") {
        let text = String::from_utf8_lossy(rtf).replace("\r\n", "\n");
        let mut sink = Sink::default();
        for line in text.split('\n') {
            sink.text(line, Style::default());
            sink.end_para();
        }
        return Converted {
            markdown: finish(&[sink.render(false)], &[]),
            issues: vec![(
                ImportIssueKind::Malformed,
                Some("not an RTF file: read as plain text".into()),
            )],
        };
    }
    let mut r = Reader::new(comments, image);
    r.run(&rtf[start..]);
    let body = r.sinks[0].render(false);
    Converted {
        markdown: finish(&[body], &r.notes),
        issues: r.issues,
    }
}

fn finish(blocks: &[String], notes: &[String]) -> String {
    let mut parts: Vec<String> = blocks.iter().filter(|b| !b.is_empty()).cloned().collect();
    for (i, n) in notes.iter().enumerate() {
        parts.push(format!("[^{}]: {n}", i + 1));
    }
    let mut s = parts.join("\n\n");
    if !s.is_empty() {
        s.push('\n');
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tok<'a> {
    Open,
    Close,
    Word(&'a [u8], Option<i32>),
    Sym(u8),
    Text(&'a [u8]),
    Hex(u8),
    Bin(&'a [u8]),
}

struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Iterator for Lexer<'a> {
    type Item = Tok<'a>;

    fn next(&mut self) -> Option<Tok<'a>> {
        loop {
            let c = *self.b.get(self.i)?;
            match c {
                b'{' => {
                    self.i += 1;
                    return Some(Tok::Open);
                }
                b'}' => {
                    self.i += 1;
                    return Some(Tok::Close);
                }
                b'\r' | b'\n' => self.i += 1,
                b'\\' => return Some(self.control()),
                _ => {
                    let start = self.i;
                    while self
                        .b
                        .get(self.i)
                        .is_some_and(|c| !matches!(c, b'{' | b'}' | b'\\' | b'\r' | b'\n'))
                    {
                        self.i += 1;
                    }
                    return Some(Tok::Text(&self.b[start..self.i]));
                }
            }
        }
    }
}

impl<'a> Lexer<'a> {
    fn control(&mut self) -> Tok<'a> {
        let b = self.b;
        self.i += 1;
        let Some(&c) = b.get(self.i) else {
            return Tok::Sym(b'\\');
        };
        if c.is_ascii_alphabetic() {
            let start = self.i;
            while b.get(self.i).is_some_and(u8::is_ascii_alphabetic) {
                self.i += 1;
            }
            if matches!(&b[start..self.i], b"Scrv" | b"end") && b.get(self.i) == Some(&b'_') {
                while b
                    .get(self.i)
                    .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
                {
                    self.i += 1;
                }
            }
            let name = &b[start..self.i];
            let neg =
                b.get(self.i) == Some(&b'-') && b.get(self.i + 1).is_some_and(u8::is_ascii_digit);
            if neg {
                self.i += 1;
            }
            let digits = self.i;
            while b.get(self.i).is_some_and(u8::is_ascii_digit) {
                self.i += 1;
            }
            let param = (self.i > digits).then(|| {
                let v = std::str::from_utf8(&b[digits..self.i.min(digits + 10)])
                    .ok()
                    .and_then(|s| s.parse::<i64>().ok())
                    .unwrap_or(0);
                let v = if neg { -v } else { v };
                v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
            });
            if b.get(self.i) == Some(&b' ') {
                self.i += 1;
            }
            if name == b"bin" {
                let n = param.unwrap_or(0).max(0) as usize;
                let end = self.i.saturating_add(n).min(b.len());
                let data = &b[self.i..end];
                self.i = end;
                return Tok::Bin(data);
            }
            return Tok::Word(name, param);
        }
        if c == b'\'' {
            let hex = b
                .get(self.i + 1..self.i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            return match hex {
                Some(v) => {
                    self.i += 3;
                    Tok::Hex(v)
                }
                None => {
                    self.i += 1;
                    Tok::Sym(b'\'')
                }
            };
        }
        self.i += 1;
        if c == b'\r' || c == b'\n' {
            return Tok::Word(b"par", None);
        }
        Tok::Sym(c)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    b: bool,
    i: bool,
    s: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Run {
    Text(String, Style),
    Raw(String),
    Break,
}

#[derive(Debug, Clone, Default)]
struct Para {
    runs: Vec<Run>,
    heading: u8,
    image: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct Sink {
    paras: Vec<Para>,
    cur: Para,
}

impl Sink {
    fn text(&mut self, s: &str, st: Style) {
        if s.is_empty() {
            return;
        }
        if let Some(Run::Text(t, last)) = self.cur.runs.last_mut()
            && *last == st
        {
            t.push_str(s);
            return;
        }
        self.cur.runs.push(Run::Text(s.to_string(), st));
    }

    fn raw(&mut self, s: String) {
        self.cur.runs.push(Run::Raw(s));
    }

    fn end_para(&mut self) {
        let done = std::mem::take(&mut self.cur);
        self.paras.push(done);
    }

    fn image(&mut self, md: String) {
        if !self.cur.runs.is_empty() {
            self.end_para();
        }
        self.paras.push(Para {
            image: Some(md),
            ..Default::default()
        });
    }

    fn render(&self, inline: bool) -> String {
        let mut out = Vec::new();
        for p in self.paras.iter().chain(std::iter::once(&self.cur)) {
            if let Some(md) = &p.image {
                out.push(md.clone());
            } else if let Some(s) = render_para(p, inline) {
                out.push(s);
            }
        }
        out.join(if inline { " " } else { "\n\n" })
    }
}

const SCENE_BREAKS: &[&str] = &["#", "*", "* * *", "***", "~"];

fn render_para(p: &Para, inline: bool) -> Option<String> {
    let plain: String = p
        .runs
        .iter()
        .map(|r| match r {
            Run::Text(t, _) => t.as_str(),
            Run::Raw(_) => "\u{1}",
            Run::Break => "\n",
        })
        .collect();
    if plain.trim().is_empty() {
        return None;
    }
    if !inline && SCENE_BREAKS.contains(&plain.trim()) {
        return Some("* * *".into());
    }
    let blank = |r: &Run| match r {
        Run::Break => true,
        Run::Text(t, _) => t.trim().is_empty(),
        Run::Raw(_) => false,
    };
    let first = p.runs.iter().position(|r| !blank(r)).unwrap_or(0);
    let last = p.runs.iter().rposition(|r| !blank(r)).map_or(0, |i| i + 1);
    let runs = p.runs.get(first..last.max(first)).unwrap_or_default();
    let mut s = String::new();
    for r in runs {
        match r {
            Run::Text(t, st) => {
                let t = t.replace(['\t', '\u{b}'], " ");
                let at_start = s.is_empty() || s.ends_with('\n');
                let t = if at_start { t.trim_start() } else { &t };
                let st = if p.heading > 0 && !inline {
                    Style { b: false, ..*st }
                } else {
                    *st
                };
                s.push_str(&wrap(t, st, at_start && !inline));
            }
            Run::Raw(m) => s.push_str(m),
            Run::Break if inline => s.push(' '),
            Run::Break => s.push_str("\\\n"),
        }
    }
    let mut s = s.trim().to_string();
    if s.is_empty() {
        return None;
    }
    if p.heading > 0 && !inline {
        s = format!("{} {s}", "#".repeat(usize::from(p.heading)));
    }
    Some(s)
}

fn wrap(text: &str, st: Style, line_start: bool) -> String {
    let core = text.trim();
    if core.is_empty() {
        return text.to_string();
    }
    let lead = &text[..text.len() - text.trim_start().len()];
    let trail = &text[text.trim_end().len()..];
    let plain = st == Style::default();
    let core = escape(core, line_start && lead.is_empty() && plain);
    let open = match (st.b, st.i) {
        (true, true) => "***",
        (true, false) => "**",
        (false, true) => "*",
        _ => "",
    };
    let strike = if st.s { "~~" } else { "" };
    format!("{lead}{strike}{open}{core}{open}{strike}{trail}")
}

pub fn escape(text: &str, line_start: bool) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 4);
    for (k, &c) in chars.iter().enumerate() {
        let tilde =
            c == '~' && (chars.get(k + 1) == Some(&'~') || k > 0 && chars.get(k - 1) == Some(&'~'));
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '<') || tilde {
            out.push('\\');
        }
        out.push(c);
    }
    if line_start {
        let first = out.chars().next();
        if matches!(first, Some('#' | '>'))
            || matches!(first, Some('-' | '+')) && out[1..].starts_with(' ')
        {
            out.insert(0, '\\');
        } else {
            let digits = out.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 && digits < 10 {
                let rest = &out[digits..];
                if rest.starts_with(". ") || rest.starts_with(") ") || rest == "." || rest == ")" {
                    out.insert(digits, '\\');
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dest {
    Text,
    Skip,
    FieldInst,
    Pict,
    NextGraphic,
    Stylesheet,
    Scrv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owns {
    Nothing,
    Footnote(usize),
    Annotation(usize),
    Field(usize),
    Pict(usize),
    Next(usize),
}

#[derive(Debug, Clone, Copy)]
struct State {
    dest: Dest,
    sink: usize,
    st: Style,
    ul: bool,
    uc: usize,
    heading: u8,
    field: Option<usize>,
    fresh: bool,
    star: bool,
    scrv_on: bool,
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    state: State,
    owns: Owns,
}

struct Field {
    inst: String,
    result: usize,
}

struct PictData {
    hex: Vec<u8>,
    bin: Vec<u8>,
    kind: Option<&'static str>,
}

struct Reader<'c> {
    comments: &'c HashMap<String, Comment>,
    image: &'c mut dyn FnMut(Picture) -> Option<String>,
    sinks: Vec<Sink>,
    stack: Vec<Frame>,
    overflow: usize,
    fields: Vec<Field>,
    picts: Vec<PictData>,
    names: Vec<String>,
    notes: Vec<String>,
    issues: Vec<(ImportIssueKind, Option<String>)>,
    encoding: &'static Encoding,
    bytes: Vec<u8>,
    skip: usize,
    high: Option<u16>,
    styles: HashMap<i32, String>,
    style_num: Option<i32>,
    style_name: String,
    after_attachment: bool,
    malformed: bool,
}

impl<'c> Reader<'c> {
    fn new(
        comments: &'c HashMap<String, Comment>,
        image: &'c mut dyn FnMut(Picture) -> Option<String>,
    ) -> Self {
        let root = State {
            dest: Dest::Text,
            sink: 0,
            st: Style::default(),
            ul: false,
            uc: 1,
            heading: 0,
            field: None,
            fresh: false,
            star: false,
            scrv_on: false,
        };
        Reader {
            comments,
            image,
            sinks: vec![Sink::default()],
            stack: vec![Frame {
                state: root,
                owns: Owns::Nothing,
            }],
            overflow: 0,
            fields: Vec::new(),
            picts: Vec::new(),
            names: Vec::new(),
            notes: Vec::new(),
            issues: Vec::new(),
            encoding: encoding_rs::WINDOWS_1252,
            bytes: Vec::new(),
            skip: 0,
            high: None,
            styles: HashMap::new(),
            style_num: None,
            style_name: String::new(),
            after_attachment: false,
            malformed: false,
        }
    }

    fn st(&mut self) -> &mut State {
        &mut self.stack.last_mut().expect("the root frame stays").state
    }

    fn malformed(&mut self, why: &str) {
        if !self.malformed {
            self.malformed = true;
            self.issues
                .push((ImportIssueKind::Malformed, Some(why.to_string())));
        }
    }

    fn run(&mut self, rtf: &[u8]) {
        let lexer = Lexer { b: rtf, i: 0 };
        let mut closed_root = false;
        for tok in lexer {
            if closed_root {
                if matches!(tok, Tok::Text(t) if t.iter().all(u8::is_ascii_whitespace) || t.iter().all(|b| *b == 0))
                {
                    continue;
                }
                self.malformed("text after the end of the document");
                self.stack.push(Frame {
                    state: self.stack[0].state,
                    owns: Owns::Nothing,
                });
                closed_root = false;
            }
            match tok {
                Tok::Text(t) => {
                    if self.st().dest == Dest::Pict {
                        self.pict_hex(t);
                        continue;
                    }
                    self.st().fresh = false;
                    let t = if self.skip > 0 {
                        let n = self.skip.min(t.len());
                        self.skip -= n;
                        &t[n..]
                    } else {
                        t
                    };
                    self.bytes.extend_from_slice(t);
                }
                Tok::Hex(v) => {
                    if self.skip > 0 {
                        self.skip -= 1;
                        continue;
                    }
                    self.st().fresh = false;
                    self.bytes.push(v);
                }
                Tok::Bin(data) => {
                    self.flush();
                    if let Owns::Pict(k) = self.owner_of(Dest::Pict) {
                        self.picts[k].bin.extend_from_slice(data);
                    }
                }
                Tok::Open => {
                    self.flush();
                    self.skip = 0;
                    if self.stack.len() > MAX_DEPTH {
                        self.overflow += 1;
                        self.malformed("groups nested too deep");
                        continue;
                    }
                    let mut state = self.stack.last().expect("root").state;
                    state.fresh = state.dest != Dest::Skip;
                    state.star = false;
                    self.stack.push(Frame {
                        state,
                        owns: Owns::Nothing,
                    });
                }
                Tok::Close => {
                    self.flush();
                    self.skip = 0;
                    if self.overflow > 0 {
                        self.overflow -= 1;
                        continue;
                    }
                    if self.stack.len() <= 1 {
                        self.malformed("an extra closing brace");
                        continue;
                    }
                    let frame = self.stack.pop().expect("more than the root");
                    self.close(frame);
                    if self.stack.len() == 1 {
                        closed_root = true;
                    }
                }
                Tok::Sym(c) => {
                    self.flush();
                    self.symbol(c);
                }
                Tok::Word(name, param) => {
                    self.flush();
                    let name = String::from_utf8_lossy(name).into_owned();
                    self.word(&name, param);
                }
            }
        }
        self.flush();
        if self.stack.len() > 1 && !closed_root {
            self.malformed("a group isn't closed");
            while self.stack.len() > 1 {
                let frame = self.stack.pop().expect("more than the root");
                self.close(frame);
            }
        }
    }

    fn owner_of(&self, dest: Dest) -> Owns {
        for f in self.stack.iter().rev() {
            match (dest, f.owns) {
                (Dest::Pict, Owns::Pict(_)) => return f.owns,
                (_, Owns::Nothing) => continue,
                _ => return Owns::Nothing,
            }
        }
        Owns::Nothing
    }

    fn flush(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.bytes);
        let (text, _, _) = self.encoding.decode(&bytes);
        let text = text.into_owned();
        self.put(&text);
    }

    fn put(&mut self, text: &str) {
        let mut text = text;
        if self.after_attachment {
            self.after_attachment = false;
            if let Some(rest) = text
                .strip_prefix('¬')
                .or_else(|| text.strip_prefix('\u{fffc}'))
            {
                text = rest;
            }
        }
        if text.is_empty() {
            return;
        }
        let state = *self.st();
        match state.dest {
            Dest::Skip | Dest::Pict => {}
            Dest::FieldInst => {
                if let Some(f) = state.field {
                    self.fields[f].inst.push_str(text);
                }
            }
            Dest::NextGraphic => {
                if let Some(Owns::Next(k)) = self.stack.last().map(|f| f.owns) {
                    self.names[k].push_str(text);
                }
            }
            Dest::Stylesheet => {
                for c in text.chars() {
                    if c == ';' {
                        if let Some(n) = self.style_num.take() {
                            self.styles.insert(n, self.style_name.trim().to_lowercase());
                        }
                        self.style_name.clear();
                    } else {
                        self.style_name.push(c);
                    }
                }
            }
            Dest::Scrv => {
                let text = if state.scrv_on {
                    self.st().scrv_on = false;
                    self.st().dest = Dest::Text;
                    text.strip_prefix('=').unwrap_or(text).to_string()
                } else {
                    return;
                };
                self.sinks[state.sink].text(&text, state.st);
            }
            Dest::Text => {
                let sink = &mut self.sinks[state.sink];
                sink.cur.heading = state.heading;
                sink.text(text, state.st);
            }
        }
    }

    fn symbol(&mut self, c: u8) {
        match c {
            b'*' => {
                let s = self.st();
                if s.fresh {
                    s.star = true;
                }
            }
            b'\\' | b'{' | b'}' => {
                self.st().fresh = false;
                self.put(&(c as char).to_string());
            }
            b'~' => self.put("\u{a0}"),
            b'_' => self.put("-"),
            b'-' => {}
            b'\t' => self.put(" "),
            _ => {}
        }
    }

    fn new_sink(&mut self) -> usize {
        self.sinks.push(Sink::default());
        self.sinks.len() - 1
    }

    fn word(&mut self, name: &str, param: Option<i32>) {
        let fresh = {
            let s = self.st();
            let f = s.fresh;
            s.fresh = false;
            f
        };
        let on = param != Some(0);
        if fresh && self.destination(name, param) {
            return;
        }
        let state = *self.st();
        if state.dest == Dest::Pict {
            let kind = match name {
                "pngblip" => Some("png"),
                "jpegblip" => Some("jpg"),
                "emfblip" | "wmetafile" | "macpict" | "pmmetafile" | "dibitmap" | "wbitmap" => {
                    Some("unsupported")
                }
                _ => None,
            };
            if let (Some(kind), Some(Owns::Pict(k))) = (kind, self.stack.last().map(|f| f.owns)) {
                self.picts[k].kind = Some(kind);
            }
            return;
        }
        if state.dest == Dest::NextGraphic {
            self.st().dest = Dest::Skip;
            return;
        }
        if state.dest == Dest::Stylesheet {
            if matches!(name, "s" | "cs" | "ds" | "ts") {
                self.style_num = param;
            }
            return;
        }
        if state.dest == Dest::Scrv {
            if name == "text" {
                self.st().scrv_on = true;
            }
            return;
        }
        if name.starts_with("end_Scrv") {
            self.st().dest = Dest::Skip;
            return;
        }
        let sink = state.sink;
        match name {
            "par" | "sect" | "page" | "cell" | "row" => {
                if !self.sinks[sink].cur.runs.is_empty() {
                    self.sinks[sink].cur.heading = state.heading;
                }
                self.sinks[sink].end_para();
            }
            "line" => self.sinks[sink].cur.runs.push(Run::Break),
            "tab" | "emspace" | "enspace" | "qmspace" => self.put(" "),
            "emdash" => self.put("\u{2014}"),
            "endash" => self.put("\u{2013}"),
            "lquote" => self.put("\u{2018}"),
            "rquote" => self.put("\u{2019}"),
            "ldblquote" => self.put("\u{201c}"),
            "rdblquote" => self.put("\u{201d}"),
            "bullet" => self.put("\u{2022}"),
            "pard" => self.st().heading = 0,
            "plain" => {
                let s = self.st();
                s.st = Style::default();
                s.ul = false;
            }
            "b" => self.st().st.b = on,
            "i" => {
                let ul = self.st().ul;
                self.st().st.i = on || ul;
            }
            "ul" | "uld" | "uldb" | "ulw" | "ulth" | "uldash" | "ulwave" | "uldashd" => {
                let s = self.st();
                s.ul = on;
                s.st.i = on;
            }
            "ulnone" => {
                let s = self.st();
                s.ul = false;
                s.st.i = false;
            }
            "strike" | "striked" => self.st().st.s = on,
            "outlinelevel" => {
                let level = param.unwrap_or(0).clamp(0, 8) as u8;
                self.st().heading = (level + 1).min(3);
            }
            "s" => {
                if let Some(level) = param.and_then(|n| self.styles.get(&n)).and_then(|n| {
                    n.strip_prefix("heading ")
                        .and_then(|d| d.trim().parse::<u8>().ok())
                }) {
                    self.st().heading = level.clamp(1, 3);
                }
            }
            "uc" => self.st().uc = param.unwrap_or(1).clamp(0, 16) as usize,
            "u" => {
                let n = param.unwrap_or(0);
                let n = if n < 0 { n + 65536 } else { n } as u32;
                self.unicode(n);
                self.skip = state.uc;
            }
            "ansicpg" => self.code_page(param.unwrap_or(1252)),
            "mac" => self.encoding = encoding_rs::MACINTOSH,
            "chftn" => {}
            _ => {}
        }
    }

    fn unicode(&mut self, n: u32) {
        let c = match n {
            0xD800..=0xDBFF => {
                self.high = Some(n as u16);
                return;
            }
            0xDC00..=0xDFFF => match self.high.take() {
                Some(h) => char::decode_utf16([h, n as u16])
                    .next()
                    .and_then(Result::ok)
                    .unwrap_or('\u{fffd}'),
                None => '\u{fffd}',
            },
            _ => char::from_u32(n).unwrap_or('\u{fffd}'),
        };
        self.high = None;
        self.st().fresh = false;
        self.put(&c.to_string());
    }

    fn code_page(&mut self, cp: i32) {
        let label = match cp {
            65001 => "utf-8",
            10000 => "macintosh",
            874 => "windows-874",
            932 => "shift_jis",
            936 => "gbk",
            949 => "euc-kr",
            950 => "big5",
            1250..=1258 => {
                self.encoding = Encoding::for_label(format!("windows-{cp}").as_bytes())
                    .unwrap_or(encoding_rs::WINDOWS_1252);
                return;
            }
            _ => "",
        };
        match Encoding::for_label(label.as_bytes()) {
            Some(e) => self.encoding = e,
            None => {
                self.encoding = encoding_rs::WINDOWS_1252;
                self.issues.push((
                    ImportIssueKind::Encoding,
                    Some(format!("code page {cp}: read as Windows-1252")),
                ));
            }
        }
    }

    fn destination(&mut self, name: &str, _param: Option<i32>) -> bool {
        let star = self.st().star;
        let idx = self.stack.len() - 1;
        let (dest, owns) = match name {
            "fonttbl" | "colortbl" | "info" | "expandedcolortbl" | "listtable"
            | "listoverridetable" | "revtbl" | "rsidtbl" | "generator" | "xmlnstbl" | "header"
            | "headerl" | "headerr" | "headerf" | "footer" | "footerl" | "footerr" | "footerf"
            | "pntext" | "pntxta" | "pntxtb" | "listtext" | "nonshppict" | "themedata"
            | "colorschememapping" | "latentstyles" | "datastore" | "mmathPr" | "pgdsctbl"
            | "fldtype" | "atnid" | "atnauthor" | "atndate" | "atnicn" | "bkmkstart"
            | "bkmkend" | "xe" | "tc" | "objdata" | "filetbl" | "private" => {
                (Dest::Skip, Owns::Nothing)
            }
            "stylesheet" => (Dest::Stylesheet, Owns::Nothing),
            "footnote" | "Scrv_fn" => {
                let sink = self.new_sink();
                let d = if name == "Scrv_fn" {
                    Dest::Scrv
                } else {
                    Dest::Text
                };
                let s = self.st();
                s.sink = sink;
                s.dest = d;
                s.st = Style::default();
                s.heading = 0;
                self.stack[idx].owns = Owns::Footnote(sink);
                return true;
            }
            "annotation" | "Scrv_annot" => {
                let sink = self.new_sink();
                let d = if name == "Scrv_annot" {
                    Dest::Scrv
                } else {
                    Dest::Text
                };
                let s = self.st();
                s.sink = sink;
                s.dest = d;
                s.st = Style::default();
                s.heading = 0;
                self.stack[idx].owns = Owns::Annotation(sink);
                return true;
            }
            "field" => {
                let result = self.new_sink();
                self.fields.push(Field {
                    inst: String::new(),
                    result,
                });
                self.st().field = Some(self.fields.len() - 1);
                self.stack[idx].owns = Owns::Field(self.fields.len() - 1);
                return true;
            }
            "fldinst" => (Dest::FieldInst, Owns::Nothing),
            "fldrslt" => {
                if let Some(f) = self.st().field {
                    let sink = self.fields[f].result;
                    let s = self.st();
                    s.sink = sink;
                    s.dest = Dest::Text;
                }
                return true;
            }
            "pict" => {
                self.picts.push(PictData {
                    hex: Vec::new(),
                    bin: Vec::new(),
                    kind: None,
                });
                self.st().dest = Dest::Pict;
                self.stack[idx].owns = Owns::Pict(self.picts.len() - 1);
                return true;
            }
            "NeXTGraphic" => {
                self.names.push(String::new());
                self.st().dest = Dest::NextGraphic;
                self.stack[idx].owns = Owns::Next(self.names.len() - 1);
                return true;
            }
            "shppict" => return true,
            _ if star => (Dest::Skip, Owns::Nothing),
            _ => return false,
        };
        self.st().dest = dest;
        self.stack[idx].owns = owns;
        true
    }

    fn pict_hex(&mut self, t: &[u8]) {
        if let Owns::Pict(k) = self.owner_of(Dest::Pict) {
            self.picts[k]
                .hex
                .extend(t.iter().filter(|b| b.is_ascii_hexdigit()));
        }
    }

    fn close(&mut self, frame: Frame) {
        let parent = self.stack.last().expect("the root stays").state.sink;
        match frame.owns {
            Owns::Nothing => {}
            Owns::Footnote(sink) => {
                let text = self.sinks[sink].render(true);
                self.notes.push(text.trim().to_string());
                let n = self.notes.len();
                self.sinks[parent].raw(format!("[^{n}]"));
            }
            Owns::Annotation(sink) => {
                let text = self.sinks[sink].render(true);
                let text = text.trim();
                if !text.is_empty() {
                    self.sinks[parent].raw(format!("{{>>{text}<<}}"));
                }
            }
            Owns::Field(f) => self.finish_field(f, parent),
            Owns::Pict(k) => {
                let p = &self.picts[k];
                match p.kind {
                    Some("unsupported") => self.issues.push((
                        ImportIssueKind::ImageUnsupported,
                        Some("a picture in EMF, WMF or PICT format".into()),
                    )),
                    Some(ext @ ("png" | "jpg")) => {
                        let data = if p.bin.is_empty() {
                            p.hex
                                .as_chunks::<2>()
                                .0
                                .iter()
                                .filter_map(|h| {
                                    u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()
                                })
                                .collect()
                        } else {
                            p.bin.clone()
                        };
                        if let Some(md) = (self.image)(Picture::Bytes { data, ext }) {
                            self.sinks[parent].image(md);
                        }
                    }
                    _ => self.issues.push((
                        ImportIssueKind::ImageUnsupported,
                        Some("a picture in an unknown format".into()),
                    )),
                }
            }
            Owns::Next(k) => {
                let name = self.names[k].trim().to_string();
                if !name.is_empty()
                    && let Some(md) = (self.image)(Picture::Attachment(name))
                {
                    self.sinks[parent].image(md);
                }
                self.after_attachment = true;
            }
        }
    }

    fn finish_field(&mut self, f: usize, parent: usize) {
        let inst = self.fields[f].inst.trim().to_string();
        let result = self.sinks[self.fields[f].result].render(true);
        let url = inst
            .strip_prefix("HYPERLINK")
            .map(|rest| {
                let rest = rest.trim();
                match rest.strip_prefix('"') {
                    Some(q) => q.split('"').next().unwrap_or("").to_string(),
                    None => rest.split_whitespace().next().unwrap_or("").to_string(),
                }
            })
            .unwrap_or_default();
        let md = if let Some(id) = url.strip_prefix("scrivcmt://") {
            match self.comments.get(&id.trim().to_uppercase()) {
                Some(c) => {
                    let text = to_markdown(&c.rtf, &HashMap::new(), &mut |_| None)
                        .markdown
                        .split("\n\n")
                        .map(str::trim)
                        .collect::<Vec<_>>()
                        .join(" ");
                    if c.footnote {
                        self.notes.push(text);
                        format!("{result}[^{}]", self.notes.len())
                    } else if result.trim().is_empty() {
                        format!("{{>>{text}<<}}")
                    } else {
                        format!("{{=={result}==}}{{>>{text}<<}}")
                    }
                }
                None => result,
            }
        } else if !url.is_empty() && !result.trim().is_empty() {
            let dest = if url.contains([' ', '(', ')', '<', '>']) {
                format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
            } else {
                url
            };
            format!("[{result}]({dest})")
        } else {
            result
        };
        if !md.is_empty() {
            self.sinks[parent].raw(md);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn md(rtf: &str) -> String {
        let mut no = |_| None;
        to_markdown(rtf.as_bytes(), &HashMap::new(), &mut no).markdown
    }

    fn doc(body: &str) -> String {
        format!(
            "{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl{{\\f0 Times;}}}}{{\\colortbl;\\red0\\green0\\blue0;}}\n{body}}}"
        )
    }

    const CASES: &[(&str, &str)] = &[
        ("Hello world.\\par", "Hello world.\n"),
        ("One.\\par\nTwo.\\par", "One.\n\nTwo.\n"),
        ("Split\nacross\r\n lines.", "Splitacross lines.\n"),
        ("A\\line B\\par", "A\\\nB\n"),
        ("Ends here\\line\\par", "Ends here\n"),
        ("\\line Starts here\\par", "Starts here\n"),
        ("C:\\\\\\par", "C:\\\\\n"),
        ("C:\\\\\\line\\par", "C:\\\\\n"),
        ("{\\b C:\\\\}\\par", "**C:\\\\**\n"),
        ("A\\tab B", "A B\n"),
        ("{\\b bold} text", "**bold** text\n"),
        ("{\\i it} and {\\b\\i both}", "*it* and ***both***\n"),
        ("{\\ul under}", "*under*\n"),
        ("{\\ul a}{\\ulnone b}", "*a*b\n"),
        ("{\\strike gone}", "~~gone~~\n"),
        ("{\\striked1 gone}", "~~gone~~\n"),
        ("\\b bold \\b0 plain", "**bold** plain\n"),
        ("{\\b one }{\\b two}", "**one two**\n"),
        ("{\\b  padded }x", "**padded** x\n"),
        ("\\i a\\plain  b", "*a* b\n"),
        (
            "{\\pard\\outlinelevel0 Title\\par}Body",
            "# Title\n\nBody\n",
        ),
        ("{\\pard\\outlinelevel1 Sub\\par}", "## Sub\n"),
        (
            "{\\pard\\outlinelevel0\\b Bold {\\i title}\\par}",
            "# Bold *title*\n",
        ),
        ("\\uc1\\u233?t\\u233?", "été\n"),
        ("\\uc0\\u8212 x", "—x\n"),
        ("\\uc2\\u233\\'e9\\'e9!", "é!\n"),
        ("\\u-3913?", "\u{f0b7}\n"),
        ("\\uc1\\u55357?\\u56832?", "😀\n"),
        ("caf\\'e9 \\'97", "café —\n"),
        ("{\\*\\unknowndest skipped}kept", "kept\n"),
        ("{\\info{\\title T}}x", "x\n"),
        ("a*b_c`d[e]f<g\\\\h", "a\\*b\\_c\\`d\\[e\\]f\\<g\\\\h\n"),
        ("# not a heading\\par", "\\# not a heading\n"),
        (
            "> quote?\\par 1. item\\par - dash\\par",
            "\\> quote?\n\n1\\. item\n\n\\- dash\n",
        ),
        ("x ~~ y", "x \\~\\~ y\n"),
        ("Before\\par #\\par After", "Before\n\n* * *\n\nAfter\n"),
        (
            "A\\par * * *\\par B\\par ***\\par C\\par ~",
            "A\n\n* * *\n\nB\n\n* * *\n\nC\n\n* * *\n",
        ),
        (
            "Text{\\super\\chftn}{\\footnote\\pard\\plain{\\super\\chftn} A note.} more.",
            "Text[^1] more.\n\n[^1]: A note.\n",
        ),
        (
            "See{\\Scrv_fn \\text=An inline note\\end_Scrv_fn}.",
            "See[^1].\n\n[^1]: An inline note\n",
        ),
        (
            "Hm{\\Scrv_annot \\color={\\R=0.1,\\G=0.2,\\B=0.8}\\text=check this\\end_Scrv_annot} ok",
            "Hm{>>check this<<} ok\n",
        ),
        (
            "x{\\*\\annotation{\\*\\atnid A}{\\*\\atnauthor me} a comment}y",
            "x{>>a comment<<}y\n",
        ),
        (
            "{\\field{\\*\\fldinst{HYPERLINK \"https://example.com/a\"}}{\\fldrslt{the site}}}",
            "[the site](https://example.com/a)\n",
        ),
        ("{\\field{\\*\\fldinst{PAGE}}{\\fldrslt 3}}", "3\n"),
        ("{\\pict\\emfblip 0102}after", "after\n"),
        (
            "{\\*\\skipme{\\pict\\pngblip 0102}{\\footnote x}}after",
            "after\n",
        ),
        ("a\\bin3 xyzb", "ab\n"),
        ("a\\{b\\}c\\~d", "a{b}c\u{a0}d\n"),
    ];

    #[test]
    fn the_case_table() {
        for (body, want) in CASES {
            assert_eq!(md(&doc(body)), *want, "{body:?}");
        }
        assert!(CASES.len() >= 30, "{} cases", CASES.len());
    }

    #[test]
    fn code_pages() {
        let cp = |page: &str, bytes: &str| md(&format!("{{\\rtf1\\ansi{page} {bytes}}}"));
        assert_eq!(cp("\\ansicpg1250", "\\'8a\\'9a"), "Šš\n");
        assert_eq!(cp("\\ansicpg1251", "\\'cf\\'f0\\'e8"), "При\n");
        assert_eq!(cp("\\ansicpg1252", "\\'e9\\'80"), "é€\n");
        assert_eq!(md("{\\rtf1\\mac caf\\'8e}"), "café\n");
        let unknown = {
            let mut no = |_| None;
            to_markdown(
                b"{\\rtf1\\ansi\\ansicpg4242 caf\\'e9}",
                &HashMap::new(),
                &mut no,
            )
        };
        assert_eq!(unknown.markdown, "café\n");
        assert_eq!(unknown.issues[0].0, ImportIssueKind::Encoding);
    }

    #[test]
    fn styles_named_heading() {
        let rtf = "{\\rtf1\\ansi{\\stylesheet{\\s0 Normal;}{\\s1\\b Heading 1;}{\\s2 Heading 2;}}\\pard\\s1 Big\\par\\pard\\s2 Smaller\\par\\pard\\s0 Body\\par}";
        assert_eq!(md(rtf), "# Big\n\n## Smaller\n\nBody\n");
    }

    #[test]
    fn pictures_and_attachments() {
        let mut seen = Vec::new();
        let mut img = |p: Picture| {
            seen.push(p);
            Some("![](x.png)".to_string())
        };
        let rtf = doc(
            "Before {\\pict\\pngblip\\picw10\\pich10 89504e47\n0d0a} after.\\par{{\\NeXTGraphic Pasted Graphic.png \\width100 \\height50 \\appleattachmentpadding0}\\'ac}End",
        );
        let out = to_markdown(rtf.as_bytes(), &HashMap::new(), &mut img);
        assert_eq!(
            out.markdown,
            "Before\n\n![](x.png)\n\nafter.\n\n![](x.png)\n\nEnd\n"
        );
        assert_eq!(
            seen,
            [
                Picture::Bytes {
                    data: vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a],
                    ext: "png"
                },
                Picture::Attachment("Pasted Graphic.png".into())
            ]
        );
        let wmf = to_markdown(
            doc("{\\pict\\wmetafile8 0102}").as_bytes(),
            &HashMap::new(),
            &mut |_| None,
        );
        assert_eq!(wmf.issues[0].0, ImportIssueKind::ImageUnsupported);
    }

    #[test]
    fn linked_comments_and_footnotes() {
        let comments = HashMap::from([
            (
                "C1".to_string(),
                Comment {
                    footnote: false,
                    rtf: b"{\\rtf1\\ansi Is this right?}".to_vec(),
                },
            ),
            (
                "F1".to_string(),
                Comment {
                    footnote: true,
                    rtf: b"{\\rtf1\\ansi A linked note.}".to_vec(),
                },
            ),
        ]);
        let rtf = doc(
            "The {\\field{\\*\\fldinst{HYPERLINK \"scrivcmt://c1\"}}{\\fldrslt old pier}} and {\\field{\\*\\fldinst{HYPERLINK \"scrivcmt://F1\"}}{\\fldrslt bell}}.",
        );
        let out = to_markdown(rtf.as_bytes(), &comments, &mut |_| None);
        assert_eq!(
            out.markdown,
            "The {==old pier==}{>>Is this right?<<} and bell[^1].\n\n[^1]: A linked note.\n"
        );
    }

    #[test]
    fn hostile_input_keeps_the_text() {
        let malformed = |rtf: &[u8]| {
            let out = to_markdown(rtf, &HashMap::new(), &mut |_| None);
            assert!(
                out.issues
                    .iter()
                    .any(|(k, _)| *k == ImportIssueKind::Malformed),
                "{:?}",
                String::from_utf8_lossy(&rtf[..rtf.len().min(40)])
            );
            out.markdown
        };
        assert_eq!(malformed(b"{\\rtf1\\ansi one}} two}"), "one two\n");
        assert_eq!(malformed(b"{\\rtf1\\ansi {\\b open"), "**open**\n");
        let mut deep = b"{\\rtf1\\ansi ".to_vec();
        deep.extend(std::iter::repeat_n(b'{', 100_000));
        deep.extend_from_slice(b"deep");
        deep.extend(std::iter::repeat_n(b'}', 100_000));
        deep.extend_from_slice(b" end}");
        assert_eq!(malformed(&deep), "deep end\n");
        assert_eq!(malformed(b"plain text, no rtf"), "plain text, no rtf\n");
        let out = to_markdown(b"{\\rtf1 \\bin999999999 x}", &HashMap::new(), &mut |_| None);
        assert_eq!(out.markdown, "");
        let out = to_markdown(
            b"{\\rtf1 \\u99999999999999 \\'zz \\uc99999 \\'",
            &HashMap::new(),
            &mut |_| None,
        );
        assert!(String::from_utf8(out.markdown.into_bytes()).is_ok());
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(400))]
        #[test]
        fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..400)) {
            let mut rtf = b"{\\rtf1 ".to_vec();
            rtf.extend_from_slice(&bytes);
            let _ = to_markdown(&rtf, &HashMap::new(), &mut |_| Some("![](x)".into()));
            let _ = to_markdown(&bytes, &HashMap::new(), &mut |_| None);
        }

        #[test]
        fn rtf_like_tokens_never_panic(parts in proptest::collection::vec(proptest::sample::select(vec![
            "{", "}", "\\b ", "\\i0 ", "\\par ", "\\u8212?", "\\'e9", "\\uc2 ", "text ", "\\pict ",
            "\\pngblip ", "89ab", "\\footnote ", "\\field ", "\\*", "\\fldinst ", "\\fldrslt ",
            "\\Scrv_annot ", "\\text=", "\\end_Scrv_annot", "\\bin2 ", "\\line ", "#", "*",
            "\\NeXTGraphic ", "\\stylesheet ", "\\s1 ", "\\outlinelevel2 ", "\\ansicpg1251 ",
        ]), 0..80)) {
            let rtf = format!("{{\\rtf1 {}}}", parts.concat());
            let out = to_markdown(rtf.as_bytes(), &HashMap::new(), &mut |_| Some("![](x)".into()));
            proptest::prop_assert!(std::str::from_utf8(out.markdown.as_bytes()).is_ok());
        }
    }
}
