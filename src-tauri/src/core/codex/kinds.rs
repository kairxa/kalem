use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::core::model::{CodexKind, CodexKindDef, Ink};

pub const CUSTOM_DIR: &str = "codex/custom";
pub const CUSTOM_FOLDER_PREFIX: &str = "codex-custom-";
pub const RESERVED: &[&str] = &[
    "character",
    "characters",
    "place",
    "places",
    "item",
    "items",
    "lore",
    "scene",
    "custom",
    "con",
    "prn",
    "aux",
    "nul",
    "com0",
    "com1",
    "com2",
    "com3",
    "com4",
    "com5",
    "com6",
    "com7",
    "com8",
    "com9",
    "lpt0",
    "lpt1",
    "lpt2",
    "lpt3",
    "lpt4",
    "lpt5",
    "lpt6",
    "lpt7",
    "lpt8",
    "lpt9",
];
pub const MAX_ID: usize = 40;
pub const MAX_NAME: usize = 40;
const BUILTIN_LABELS: &[&str] = &[
    "character",
    "characters",
    "place",
    "places",
    "item",
    "items",
    "lore",
    "tokoh",
    "tempat",
    "benda",
];
pub const DEFAULT_INK: Ink = Ink::Nezumi;

pub fn is_custom_id(s: &str) -> bool {
    let b = s.as_bytes();
    !s.is_empty()
        && b.len() <= MAX_ID
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
        && b[0] != b'-'
        && b[b.len() - 1] != b'-'
        && !RESERVED.contains(&s)
}

pub fn slug_for_name(name: &str, taken: &[String]) -> String {
    let mut out = String::new();
    for c in name.nfkd().filter(|c| !is_combining_mark(*c)) {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut base = out.trim_matches('-').to_string();
    if base.len() > MAX_ID {
        base.truncate(MAX_ID);
        if let Some(cut) = base.rfind('-').filter(|&i| i > 0) {
            base.truncate(cut);
        }
        base = base.trim_end_matches('-').to_string();
    }
    if base.is_empty() {
        base = "kind".into();
    }
    let free = |s: &str| !RESERVED.contains(&s) && !taken.iter().any(|t| t.eq_ignore_ascii_case(s));
    if free(&base) {
        return base;
    }
    (2..)
        .map(|n| {
            let suffix = format!("-{n}");
            let mut stem = base.clone();
            stem.truncate(MAX_ID - suffix.len());
            format!("{}{suffix}", stem.trim_end_matches('-'))
        })
        .find(|s| free(s))
        .expect("an unbounded range always finds a free id")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRefusal {
    Blank,
    Long,
    Taken,
}

impl NameRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            NameRefusal::Blank => "kind_name_blank",
            NameRefusal::Long => "kind_name_long",
            NameRefusal::Taken => "kind_name_taken",
        }
    }
}

pub fn check_name(name: &str, others: &[CodexKindDef]) -> Result<String, NameRefusal> {
    let clean = clean_name(name);
    if clean.is_empty() {
        return Err(NameRefusal::Blank);
    }
    if clean.chars().count() > MAX_NAME {
        return Err(NameRefusal::Long);
    }
    let lower = clean.to_lowercase();
    if BUILTIN_LABELS.contains(&lower.as_str())
        || others.iter().any(|k| k.name.to_lowercase() == lower)
    {
        return Err(NameRefusal::Taken);
    }
    Ok(clean)
}

pub fn clean_name(name: &str) -> String {
    name.nfc()
        .map(|c| {
            if c.is_control() || is_format(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_format(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}')
}

pub fn resolve(listed: &[CodexKindDef], dirs: &[String]) -> Vec<CodexKindDef> {
    let mut out: Vec<CodexKindDef> = listed.to_vec();
    let mut adopted: Vec<&String> = dirs
        .iter()
        .filter(|d| is_custom_id(d) && !listed.iter().any(|k| &k.id == *d))
        .collect();
    adopted.sort();
    adopted.dedup();
    out.extend(adopted.into_iter().map(|id| CodexKindDef {
        id: id.clone(),
        name: id.clone(),
        color: DEFAULT_INK,
        listed: false,
    }));
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KindRef {
    Builtin(CodexKind),
    Custom(String),
}

impl KindRef {
    pub fn of(kind: CodexKind, custom: Option<&str>) -> Option<KindRef> {
        match (kind, custom) {
            (CodexKind::Custom, Some(id)) if is_custom_id(id) => {
                Some(KindRef::Custom(id.to_string()))
            }
            (CodexKind::Custom, _) | (_, Some(_)) => None,
            (k, None) => Some(KindRef::Builtin(k)),
        }
    }

    pub fn kind(&self) -> CodexKind {
        match self {
            KindRef::Builtin(k) => *k,
            KindRef::Custom(_) => CodexKind::Custom,
        }
    }

    pub fn custom(&self) -> Option<&str> {
        match self {
            KindRef::Builtin(_) => None,
            KindRef::Custom(id) => Some(id),
        }
    }

    pub fn folder(&self) -> String {
        match self {
            KindRef::Builtin(k) => super::folder(*k).to_string(),
            KindRef::Custom(id) => format!("{CUSTOM_DIR}/{id}"),
        }
    }

    pub fn folder_id(&self) -> String {
        match self {
            KindRef::Builtin(k) => super::folder_id(*k).to_string(),
            KindRef::Custom(id) => format!("{CUSTOM_FOLDER_PREFIX}{id}"),
        }
    }

    pub fn of_path(path: &str) -> Option<KindRef> {
        if let Some(rest) = path
            .strip_prefix(CUSTOM_DIR)
            .and_then(|r| r.strip_prefix('/'))
        {
            let (id, below) = rest.split_once('/')?;
            return (is_custom_id(id) && below.ends_with(".md"))
                .then(|| KindRef::Custom(id.to_string()));
        }
        super::KINDS.into_iter().find_map(|k| {
            path.strip_prefix(super::folder(k))
                .and_then(|rest| rest.strip_prefix('/'))
                .is_some_and(|rest| rest.ends_with(".md"))
                .then_some(KindRef::Builtin(k))
        })
    }

    pub fn of_folder_id(id: &str) -> Option<KindRef> {
        if let Some(slug) = id.strip_prefix(CUSTOM_FOLDER_PREFIX) {
            return is_custom_id(slug).then(|| KindRef::Custom(slug.to_string()));
        }
        super::KINDS
            .into_iter()
            .find(|k| super::folder_id(*k) == id)
            .map(KindRef::Builtin)
    }
}

pub fn rank(kinds: &[CodexKindDef], kind: CodexKind, custom: Option<&str>) -> (u8, usize, String) {
    match kind {
        CodexKind::Custom => {
            let id = custom.unwrap_or_default();
            match kinds.iter().position(|k| k.id == id) {
                Some(i) => (4, i, String::new()),
                None => (5, 0, id.to_string()),
            }
        }
        k => (k as u8, 0, String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: &str, name: &str) -> CodexKindDef {
        CodexKindDef {
            id: id.into(),
            name: name.into(),
            color: Ink::Fuji,
            listed: true,
        }
    }

    #[test]
    fn ids_are_lower_case_ascii_slugs_and_never_reserved() {
        for ok in ["creatures", "a", "magic-1", "x9"] {
            assert!(is_custom_id(ok), "{ok}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "Creatures",
            "my beasts",
            "character",
            "con",
            "custom",
            &"a".repeat(41),
        ] {
            assert!(!is_custom_id(bad), "{bad}");
        }
    }

    #[test]
    fn slugs_from_names() {
        let none: Vec<String> = Vec::new();
        assert_eq!(slug_for_name("Creatures", &none), "creatures");
        assert_eq!(slug_for_name("  Magic & Spells! ", &none), "magic-spells");
        assert_eq!(
            slug_for_name("Créatures Mágicas", &none),
            "creatures-magicas"
        );
        assert_eq!(slug_for_name("妖怪", &none), "kind");
        assert_eq!(slug_for_name("Con", &none), "con-2");
        assert_eq!(slug_for_name("Character!", &none), "character-2");
        assert_eq!(
            slug_for_name("Creatures", &["Creatures".into()]),
            "creatures-2"
        );
        assert_eq!(
            slug_for_name("Creatures", &["creatures".into(), "creatures-2".into()]),
            "creatures-3"
        );
        let long = slug_for_name(&"word ".repeat(20), &none);
        assert!(long.len() <= MAX_ID && is_custom_id(&long), "{long}");
        assert!(!long.ends_with('-'));
        let taken = slug_for_name(&"a".repeat(45), &["a".repeat(40)]);
        assert!(
            taken.len() <= MAX_ID && taken.ends_with("-2") && is_custom_id(&taken),
            "{taken}"
        );
    }

    #[test]
    fn names_are_cleaned_and_checked() {
        let others = [def("factions", "Factions")];
        assert_eq!(
            check_name("  Mythic\tBeasts \n", &others),
            Ok("Mythic Beasts".into())
        );
        assert_eq!(
            check_name("Zero\u{200b}width", &others),
            Ok("Zero width".into())
        );
        assert_eq!(check_name("   ", &others), Err(NameRefusal::Blank));
        assert_eq!(check_name(&"x".repeat(41), &others), Err(NameRefusal::Long));
        assert_eq!(check_name(&"é".repeat(40), &others), Ok("é".repeat(40)));
        for taken in ["factions", "Characters", "LORE", "Tokoh", "benda"] {
            assert_eq!(
                check_name(taken, &others),
                Err(NameRefusal::Taken),
                "{taken}"
            );
        }
        assert_eq!(NameRefusal::Taken.reason(), "kind_name_taken");
    }

    #[test]
    fn listed_kinds_then_adopted_folders_by_id() {
        let listed = [def("factions", "Factions"), def("creatures", "Creatures")];
        let dirs = [
            "zeta".into(),
            "creatures".into(),
            "beasts".into(),
            "My Beasts".into(),
            "character".into(),
            "beasts".into(),
        ];
        let all = resolve(&listed, &dirs);
        let ids: Vec<&str> = all.iter().map(|k| k.id.as_str()).collect();
        assert_eq!(ids, ["factions", "creatures", "beasts", "zeta"]);
        assert_eq!(
            all[2],
            CodexKindDef {
                id: "beasts".into(),
                name: "beasts".into(),
                color: Ink::Nezumi,
                listed: false
            }
        );
        let r = |k, c: Option<&str>| rank(&all, k, c);
        let mut order = [
            r(CodexKind::Custom, Some("zeta")),
            r(CodexKind::Custom, Some("unknown")),
            r(CodexKind::Lore, None),
            r(CodexKind::Custom, Some("factions")),
            r(CodexKind::Character, None),
        ];
        order.sort();
        assert_eq!(order[0], r(CodexKind::Character, None));
        assert_eq!(order[1], r(CodexKind::Lore, None));
        assert_eq!(order[2], r(CodexKind::Custom, Some("factions")));
        assert_eq!(order[3], r(CodexKind::Custom, Some("zeta")));
        assert_eq!(order[4], r(CodexKind::Custom, Some("unknown")));
    }

    #[test]
    fn paths_and_folder_ids_round_trip() {
        let c = KindRef::Custom("creatures".into());
        assert_eq!(c.folder(), "codex/custom/creatures");
        assert_eq!(c.folder_id(), "codex-custom-creatures");
        assert_eq!(
            KindRef::of_path("codex/custom/creatures/Gryphon.md"),
            Some(c.clone())
        );
        assert_eq!(
            KindRef::of_path("codex/custom/creatures/wild/Gryphon.md"),
            Some(c.clone())
        );
        assert_eq!(
            KindRef::of_folder_id("codex-custom-creatures"),
            Some(c.clone())
        );
        assert_eq!(KindRef::of_path("codex/custom/My Beasts/x.md"), None);
        assert_eq!(KindRef::of_path("codex/custom/character/x.md"), None);
        assert_eq!(KindRef::of_path("codex/custom/x.md"), None);
        assert_eq!(KindRef::of_path("codex/custom/creatures/notes.txt"), None);
        assert_eq!(
            KindRef::of_path("codex/lore/Festival.md"),
            Some(KindRef::Builtin(CodexKind::Lore))
        );
        assert_eq!(
            KindRef::of_folder_id("codex-place"),
            Some(KindRef::Builtin(CodexKind::Place))
        );
        assert_eq!(KindRef::of_folder_id("codex-custom-Bad Id"), None);
        assert_eq!(KindRef::of(CodexKind::Custom, Some("creatures")), Some(c));
        assert_eq!(KindRef::of(CodexKind::Custom, None), None);
        assert_eq!(KindRef::of(CodexKind::Place, Some("x")), None);
        assert_eq!(
            KindRef::of(CodexKind::Place, None),
            Some(KindRef::Builtin(CodexKind::Place))
        );
    }
}
