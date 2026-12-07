#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tok<'a> {
    Open,
    Close,
    Word(&'a [u8], Option<i32>),
    Sym(u8),
    Text(&'a [u8]),
    Hex(u8),
    Bin(&'a [u8]),
}

pub(super) struct Lexer<'a> {
    pub(super) b: &'a [u8],
    pub(super) i: usize,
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
pub(super) struct Style {
    pub(super) b: bool,
    pub(super) i: bool,
    pub(super) s: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Run {
    Text(String, Style),
    Raw(String),
    Break,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Para {
    pub(super) runs: Vec<Run>,
    pub(super) heading: u8,
    image: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Sink {
    paras: Vec<Para>,
    pub(super) cur: Para,
}

impl Sink {
    pub(super) fn text(&mut self, s: &str, st: Style) {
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

    pub(super) fn raw(&mut self, s: String) {
        self.cur.runs.push(Run::Raw(s));
    }

    pub(super) fn end_para(&mut self) {
        let done = std::mem::take(&mut self.cur);
        self.paras.push(done);
    }

    pub(super) fn image(&mut self, md: String) {
        if !self.cur.runs.is_empty() {
            self.end_para();
        }
        self.paras.push(Para {
            image: Some(md),
            ..Default::default()
        });
    }

    pub(super) fn render(&self, inline: bool) -> String {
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
